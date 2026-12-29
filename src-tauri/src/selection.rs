//! Entité choisie, d'un clic sur la carte ou dans la table : la retrouver, la montrer sur la
//! carte, lire ses attributs.

use gisele_core::camera::{Camera, Viewport};
use gisele_core::crs::{Crs, Placer};
use gisele_core::layer::VectorData;
use gisele_core::pick::Spot;
use gisele_core::seen::Sight;
use gisele_core::style::LayerStyle;
use gisele_io::Field;
use gisele_render::LayerMesh;
use serde::Serialize;

use crate::layers::{LayerInfo, LayerList, LayerState, Layers, guard, prepare};
use crate::map_view::{Focus, MapView, Message};

/// Couleurs de `design/tokens.css`, `selection` et `selection-contour`, dans les deux thèmes.
const COLOR: [u8; 3] = [0xe9, 0x1e, 0x87];
const OUTLINE: [u8; 3] = [0x91, 0x0e, 0x52];
/// Contour le plus fin, en pixels : il recouvre celui de la couche, et se voit entre ses voisins.
const OUTLINE_WIDTH: f32 = 1.5;
/// Opacité de l'intérieur, au moins, en pour cent : sinon, rien ne montrerait l'entité choisie
/// dans une couche de contours seuls.
const FILL_OPACITY: u8 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Hit {
    pub layer: u32,
    /// Rang de l'entité dans la couche.
    pub feature: usize,
}

/// Ce que donne un clic sur la carte.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Picked {
    /// Lieu du clic dans le monde de la carte, à rendre avec l'entité choisie.
    pub place: [f64; 2],
    /// De la mieux placée à celle du dessous.
    pub hits: Vec<Hit>,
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

impl LayerList {
    /// Entités sous un point de l'écran, dans les couches qui se voient.
    pub fn pick(&self, camera: &Camera, view: Viewport, position: [f64; 2]) -> Picked {
        let spot = Spot::new(camera, view, position);
        let mut hits = Vec::new();
        for (layer, placed) in self.layers.iter().zip(self.placed()).rev() {
            // Une couche en train d'être replacée n'est plus là où on la voit.
            let ready =
                layer.state == LayerState::Ready && layer.index.projection == camera.projection;
            let (true, Some(crs)) = (placed.is_seen() && ready, Crs::from_code(layer.crs)) else {
                continue;
            };
            let placer = Placer::new(crs, camera.projection);
            let found = (layer.index).pick(&layer.data, &placer, &spot, &layer.style);
            let hit = |feature| Hit {
                layer: layer.id,
                feature,
            };
            hits.extend(found.into_iter().map(hit));
        }
        Picked {
            place: camera.screen_to_world(view, position),
            hits,
        }
    }
}

/// Entité prête à être montrée.
struct Shown {
    layer: LayerInfo,
    crs: Crs,
    shape: VectorData,
    mesh: LayerMesh,
}

impl Layers {
    fn shown(&self, hit: Hit) -> Result<Shown, &'static str> {
        let layer = self.layer(hit.layer).ok_or("content")?;
        let crs = Crs::from_code(layer.crs).ok_or("content")?;
        let shape = layer.data.feature(hit.feature);
        let mesh = prepare(&shape, None, crs, layer.index.projection)?;
        Ok(Shown {
            layer,
            crs,
            shape,
            mesh,
        })
    }

    /// Montre une entité sur la carte, puis lit ses attributs. `place` : voir [`Picked`].
    pub fn select(
        &self,
        view: &MapView,
        hit: Hit,
        place: [f64; 2],
    ) -> Result<Vec<Field>, &'static str> {
        let Shown { layer, mesh, .. } = self.shown(hit)?;
        view.send(Message::Select {
            layer: hit.layer,
            place: Some(place),
            mesh,
            focus: None,
        });
        guard(|| layer.attributes.read(hit.feature))
    }

    /// Montre une entité choisie dans la table. Si elle ne se voit pas dans `area`, la carte glisse
    /// pour l'y amener. `zoom` : la cadrer dans tous les cas.
    pub fn select_row(
        &self,
        view: &MapView,
        hit: Hit,
        area: [f64; 4],
        zoom: bool,
    ) -> Result<(), &'static str> {
        let shown = self.shown(hit)?;
        let (camera, viewport) = view.camera().ok_or("content")?;
        let hidden = || {
            let placer = Placer::new(shown.crs, camera.projection);
            let sight = Sight::new(&camera, viewport, &[area]);
            let seen = shown.mesh.index.seen(&shown.shape, &placer, &sight);
            seen.is_empty()
        };
        let focus = (zoom || hidden()).then_some(Focus { area, zoom });
        view.send(Message::Select {
            layer: hit.layer,
            place: None,
            mesh: shown.mesh,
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
    use crate::layers::tests::list;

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

    /// L'interface lit ces champs par leur nom : ce test fige le contrat.
    #[test]
    fn a_click_matches_what_the_interface_reads() {
        let picked = Picked {
            place: [0.5, 0.25],
            hits: vec![Hit {
                layer: 3,
                feature: 42,
            }],
        };
        let expected = r#"{"place":[0.5,0.25],"hits":[{"layer":3,"feature":42}]}"#;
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
