//! Entité choisie, d'un clic sur la carte ou dans la table : la retrouver, la montrer sur la
//! carte, lire ses attributs.

use gisele_core::camera::{Camera, Viewport};
use gisele_core::circles::pixels;
use gisele_core::crs::{Crs, Placer};
use gisele_core::layer::VectorData;
use gisele_core::pick::{Sized, Spot};
use gisele_core::seen::Sight;
use gisele_core::style::LayerStyle;
use gisele_io::Field;
use gisele_render::{LayerMesh, Sizes};
use serde::Serialize;

use crate::h3::Cell;
use crate::layers::{LayerInfo, LayerList, LayerState, Layers, guard, prepare};
use crate::legend::Paint;
use crate::map_view::{Focus, MapView, Message};
use crate::size::Own;

/// Couleurs de `design/tokens.css`, `selection` et `selection-contour`, dans les deux thèmes.
const COLOR: [u8; 3] = [0xe9, 0x1e, 0x87];
const OUTLINE: [u8; 3] = [0x91, 0x0e, 0x52];
/// Contour le plus fin, en pixels : il recouvre celui de la couche, et se voit entre ses voisins.
const OUTLINE_WIDTH: f32 = 1.5;
/// Opacité de l'intérieur, au moins, en pour cent : sinon, rien ne montrerait l'entité choisie
/// dans une couche de contours seuls.
const FILL_OPACITY: u8 = 30;
/// Opacité d'un cercle, en pour cent : ce qu'il recouvre se devine encore.
const CIRCLE_OPACITY: u8 = 60;
/// Diamètre d'un cercle et épaisseur d'une ligne, au moins : une entité choisie dans la table se
/// retrouve sur la carte, même si sa valeur est trop petite pour qu'on la voie.
const SMALLEST: [f32; 2] = [8.0, 2.0];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Hit {
    pub layer: u32,
    /// Rang de l'entité dans la couche, ou d'un de ses hexagones.
    pub feature: usize,
    pub hexagon: bool,
}

/// Ce que donne un clic sur la carte.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Picked {
    /// Lieu du clic dans le monde de la carte, à rendre avec l'entité choisie.
    pub place: [f64; 2],
    /// De la mieux placée à celle du dessous.
    pub hits: Vec<Hit>,
    /// Couches dont il faut demander au service ce qu'elles ont là, dans le même ordre.
    pub images: Vec<u32>,
}

/// Aspect de l'entité choisie : celui de sa couche, dans d'autres couleurs.
pub fn highlight(style: &LayerStyle) -> LayerStyle {
    LayerStyle {
        color: COLOR,
        fill_opacity: style.fill_opacity.max(FILL_OPACITY),
        outline: OUTLINE,
        outline_matched: false,
        outline_width: style.outline_width.max(OUTLINE_WIDTH),
        // Le blanc des points à l'ouverture d'une couche.
        ring: LayerStyle::new(COLOR).ring,
        ring_width: style.ring_width.max(OUTLINE_WIDTH),
        ..*style
    }
}

/// La même chose pour une entité qui a sa propre taille, et l'opacité de son cercle. D'un polygone,
/// caché ou non, seul le contour se montre.
pub fn highlight_sized(style: &LayerStyle, sizes: &Sizes, own: Own) -> (LayerStyle, u8) {
    let style = highlight(style);
    let circle = pixels(own.circle, sizes.largest).max(SMALLEST[0]);
    // Le contour d'un cercle est compris dans sa taille.
    let ring_width = style.ring_width.min(circle / 6.0);
    let style = LayerStyle {
        fill_opacity: 0,
        line_width: pixels(own.line, sizes.widest).max(SMALLEST[1]),
        point_size: circle - 2.0 * ring_width,
        ring_width,
        ..style
    };
    (style, CIRCLE_OPACITY)
}

impl LayerList {
    /// Entités sous un point de l'écran, dans les couches qui se voient.
    pub fn pick(&self, camera: &Camera, view: Viewport, position: [f64; 2]) -> Picked {
        let spot = Spot::new(camera, view, position);
        let place = camera.screen_to_world(view, position);
        let mut hits = Vec::new();
        let mut images = Vec::new();
        for (layer, placed) in self.layers.iter().zip(self.placed()).rev() {
            if let Some(online) = &placed.images {
                let own = online.on(camera.projection);
                let covers = || camera.place_in(&own.tiling, place).is_some();
                if placed.is_seen() && own.source.info.is_some() && covers() {
                    images.push(layer.id);
                }
                continue;
            }
            // Une couche en train d'être replacée n'est plus là où on la voit.
            let ready =
                layer.state == LayerState::Ready && layer.index.projection == camera.projection;
            let (true, Some(crs)) = (placed.is_seen() && ready, Crs::from_code(layer.crs)) else {
                continue;
            };
            // Une densité ou des hexagones remplacent ses entités : il n'y a rien d'autre à toucher.
            let replaced = match &placed.paint {
                Paint::Heat(heat) => !heat.shown,
                Paint::Hexagons(cells) => !cells.shown,
                _ => false,
            };
            let hexagon = matches!(placed.paint, Paint::Hexagons(_))
                .then(|| {
                    let place = camera.projection.lon_lat(place)?;
                    layer.hexagon_at(place.into())
                })
                .flatten()
                .map(|feature| Hit {
                    layer: layer.id,
                    feature,
                    hexagon: true,
                });
            if replaced {
                hits.extend(hexagon);
                continue;
            }
            let placer = Placer::new(crs, camera.projection);
            let sized = match &placed.paint {
                Paint::Sized(_, sizes) => Some(Sized {
                    circles: &sizes.circles,
                    largest: sizes.largest,
                    widths: &sizes.widths,
                    widest: sizes.widest,
                    polygons: layer.shows_ground(),
                }),
                _ => None,
            };
            let (index, style) = (&layer.index, &placed.style);
            let found = index.pick(&layer.data, &placer, &spot, style, sized.as_ref());
            let hit = |feature| Hit {
                layer: layer.id,
                feature,
                hexagon: false,
            };
            // Ses entités sont dessinées par-dessus ses hexagones.
            hits.extend(found.into_iter().map(hit).chain(hexagon));
        }
        Picked {
            place,
            hits,
            images,
        }
    }
}

/// Entité prête à être montrée.
struct Shown {
    layer: LayerInfo,
    crs: Crs,
    shape: VectorData,
    mesh: LayerMesh,
    /// Si les entités de sa couche ont chacune leur taille.
    own: Option<Own>,
}

impl Layers {
    fn shown(&self, layer: u32, feature: usize) -> Result<Shown, &'static str> {
        let layer = self.layer(layer).ok_or("content")?;
        let crs = Crs::from_code(layer.crs).ok_or("content")?;
        let own = layer.own_size(feature);
        let shape = layer.data.feature(feature);
        let shape = match own {
            Some((_, center)) => shape.with_center(center),
            None => shape,
        };
        let mesh = prepare(&shape, None, crs, layer.index.projection)?;
        Ok(Shown {
            layer,
            crs,
            shape,
            mesh,
            own: own.map(|(own, _)| own),
        })
    }

    /// Montre une entité sur la carte, puis lit ses attributs. `place` : voir [`Picked`].
    pub fn select(
        &self,
        view: &MapView,
        id: u32,
        feature: usize,
        place: [f64; 2],
    ) -> Result<Vec<Field>, &'static str> {
        let Shown {
            layer, mesh, own, ..
        } = self.shown(id, feature)?;
        view.send(Message::Select {
            layer: id,
            hexagon: false,
            place: Some(place),
            mesh,
            own,
            focus: None,
        });
        guard(|| layer.attributes.read(feature))
    }

    /// Accroche la fiche d'une couche d'images au lieu du clic. Elle n'a rien à montrer sur la carte.
    pub fn select_place(&self, view: &MapView, id: u32, place: [f64; 2]) {
        view.send(Message::Select {
            layer: id,
            hexagon: false,
            place: Some(place),
            mesh: LayerMesh::default(),
            own: None,
            focus: None,
        });
    }

    /// Montre un hexagone d'une couche, et dit ce qu'il contient.
    pub fn select_hexagon(
        &self,
        view: &MapView,
        id: u32,
        rank: usize,
        place: [f64; 2],
    ) -> Result<Cell, &'static str> {
        let layer = self.layer(id).ok_or("content")?;
        let (shape, cell) = layer.hexagon(rank).ok_or("content")?;
        view.send(Message::Select {
            layer: id,
            hexagon: true,
            place: Some(place),
            mesh: prepare(&shape, None, Crs::WGS_84, layer.index.projection)?,
            own: None,
            focus: None,
        });
        Ok(cell)
    }

    /// Montre une entité choisie dans la table. Si elle ne se voit pas dans `area`, la carte glisse
    /// pour l'y amener. `zoom` : la cadrer dans tous les cas.
    pub fn select_row(
        &self,
        view: &MapView,
        id: u32,
        feature: usize,
        area: [f64; 4],
        zoom: bool,
    ) -> Result<(), &'static str> {
        let shown = self.shown(id, feature)?;
        let (camera, viewport) = view.camera().ok_or("content")?;
        let hidden = || {
            let placer = Placer::new(shown.crs, camera.projection);
            let sight = Sight::new(&camera, viewport, &[area]);
            let seen = shown.mesh.index.seen(&shown.shape, &placer, &sight);
            seen.is_empty()
        };
        let focus = (zoom || hidden()).then_some(Focus { area, zoom });
        view.send(Message::Select {
            layer: id,
            hexagon: false,
            place: None,
            mesh: shown.mesh,
            own: shown.own,
            focus,
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use gisele_core::layer::VectorData;
    use gisele_core::projection::Projection;
    use gisele_render::LayerMesh;

    use super::*;
    use crate::choropleth::Measure;
    use crate::filters::Columns;
    use crate::filters::tests::holding;
    use crate::joins::tests::settle;
    use crate::layers::tests::list;
    use crate::legend::Look;

    #[test]
    fn a_click_finds_what_is_seen_from_top_to_bottom() {
        let mut data = VectorData::default();
        for lon in [3.0, 5.0] {
            data.points.push([lon, 47.0]);
            data.close_feature();
        }
        let map = Projection::WebMercator;
        let mesh = LayerMesh::new(&data, None, &Placer::new(Crs::WGS_84, map)).unwrap();
        let mut layers = list(&["bas", "milieu", "haut"]);
        let data = Arc::new(data);
        for layer in &mut layers.layers {
            layer.crs = 4326;
            layer.data = data.clone();
            layer.index = mesh.index.clone();
        }
        let view = Viewport {
            width: 1280.0,
            height: 800.0,
            scale: 1.0,
        };
        let camera = Camera::new(map);
        let place = map.to_world(5.0, 47.0);
        let position = camera.world_to_screen(view, place).unwrap();
        let pick = |layers: &LayerList, camera: &Camera| {
            let hits = layers.pick(camera, view, position).hits;
            hits.iter()
                .map(|h| (h.layer, h.feature))
                .collect::<Vec<_>>()
        };
        assert_eq!(pick(&layers, &camera), [(2, 1), (1, 1), (0, 1)]);
        layers.set_visible(1, false);
        layers.set_opacity(2, 0);
        assert_eq!(pick(&layers, &camera), [(0, 1)]);
        let picked = layers.pick(&camera, view, [5.0, 5.0]);
        assert!(picked.hits.is_empty());

        // Pendant un changement de projection, les couches ne sont pas encore en place.
        let camera = Camera {
            projection: Projection::Wgs84,
            ..camera
        };
        assert!(pick(&layers, &camera).is_empty());
    }

    /// La couche est cachée sous ses cercles : seuls eux se cliquent, chacun à sa taille.
    #[test]
    fn a_click_finds_circles_by_their_size() {
        let squares = [(2.0, 1), (5.0, 100)].map(|(west, value)| {
            let east = west + 2.0;
            format!(
                r#"{{"type":"Feature","properties":{{"pop":{value}}},"geometry":{{"type":"Polygon","coordinates":[[[{west},46],[{east},46],[{east},48],[{west},48],[{west},46]]]}}}}"#
            )
        });
        let mut layers = holding(&squares);
        layers.layers.truncate(1);
        let map = Projection::WebMercator;
        let layer = &mut layers.layers[0];
        layer.crs = 4326;
        let placer = Placer::new(Crs::WGS_84, map);
        let mesh = LayerMesh::new(&layer.data, None, &placer).unwrap();
        layer.index = mesh.index.clone();
        let columns = Columns::default();
        let measure = Measure {
            field: "pop".into(),
            divisor: None,
        };
        let (size, sizing) = columns.sized(layer, measure).unwrap();
        (layer.look, layer.size) = (Look::Size, Some(size));
        layer.sized_by(&Arc::new(sizing));
        settle(&columns, &mut layers, &mut Vec::new());

        let view = Viewport {
            width: 1280.0,
            height: 800.0,
            scale: 1.0,
        };
        let camera = Camera::new(map);
        // Le milieu d'un carré, à l'écran, n'est pas tout à fait celui de ses coordonnées.
        let center = |feature| layers.layers[0].own_size(feature).unwrap().1.unwrap();
        let pick = |feature: usize, dx: f64| {
            let [lon, lat] = center(feature);
            let place = camera.world_to_screen(view, map.to_world(lon, lat));
            let [x, y] = place.unwrap();
            let hits = layers.pick(&camera, view, [x + dx, y]).hits;
            hits.iter().map(|hit| hit.feature).collect::<Vec<_>>()
        };
        // Le plus grand fait 60 pixels, l'autre dix fois moins.
        assert_eq!(pick(1, 29.0), [1]);
        assert_eq!(pick(0, 2.0), [0]);
        assert_eq!(pick(0, 9.0), [0; 0], "le polygone ne se voit pas");

        // L'entité choisie garde la taille de son cercle, contour compris.
        let Paint::Sized(_, sizes) = layers.layers[0].paint() else {
            panic!("chaque entité a sa taille");
        };
        let (own, _) = layers.layers[0].own_size(1).unwrap();
        let placed = &layers.placed()[0];
        let (style, opacity) = highlight_sized(&placed.style, &sizes, own);
        assert!((style.point_size + 2.0 * style.ring_width - 60.0).abs() < 1e-3);
        assert!(style.fill_opacity == 0 && style.outline_width > 0.0 && opacity < 100);
        // Trop petite pour se voir, elle se retrouve quand même.
        let tiny = Own {
            circle: 1e-6,
            line: 0.0,
        };
        let (style, _) = highlight_sized(&placed.style, &sizes, tiny);
        assert!((style.point_size + 2.0 * style.ring_width - 8.0).abs() < 1e-3);
    }

    /// L'interface lit ces champs par leur nom : ce test fige le contrat.
    #[test]
    fn a_click_matches_what_the_interface_reads() {
        let picked = Picked {
            place: [0.5, 0.25],
            hits: vec![Hit {
                layer: 3,
                feature: 42,
                hexagon: false,
            }],
            images: Vec::new(),
        };
        let expected =
            r#"{"place":[0.5,0.25],"hits":[{"layer":3,"feature":42,"hexagon":false}],"images":[]}"#;
        assert_eq!(serde_json::to_string(&picked).unwrap(), expected);
    }

    /// Trait et point recouvrent l'original ; l'intérieur garde sa transparence.
    #[test]
    fn the_chosen_feature_keeps_the_shape_of_its_layer() {
        let style = LayerStyle::new([0; 3]);
        let shown = highlight(&style);
        assert_eq!(shown.fill_opacity, style.fill_opacity);
        assert_eq!(shown.line_width, style.line_width);
        assert_eq!(
            (shown.point_size, shown.ring_width, shown.ring),
            (style.point_size, style.ring_width, style.ring)
        );
        assert_ne!(shown.color, style.color);
        let hollow = LayerStyle {
            fill_opacity: 0,
            outline_width: 0.0,
            ..style
        };
        let shown = highlight(&hollow);
        assert!(shown.fill_opacity > 0 && shown.outline_width > 0.0);
    }
}
