//! Entité choisie d'un clic : la retrouver, la montrer sur la carte, lire ses attributs.

use gisele_core::camera::{Camera, Viewport};
use gisele_core::crs::{Crs, Placer};
use gisele_core::pick::Spot;
use gisele_core::style::LayerStyle;
use gisele_io::Field;
use serde::Serialize;

use crate::layers::{LayerList, Layers, guard, prepare};
use crate::map_view::{MapView, Message};

/// Couleurs de `design/tokens.css`, `selection` et `selection-contour`, dans les deux thèmes.
const COLOR: [u8; 3] = [0xe9, 0x1e, 0x87];
const OUTLINE: [u8; 3] = [0x91, 0x0e, 0x52];
/// Opacité de l'intérieur d'un polygone, en pour cent : la couleur de la couche, dessous, ne doit
/// plus se voir, mais le fond de carte encore un peu.
const FILL_OPACITY: u8 = 75;
/// Contour le plus fin, en pixels.
const OUTLINE_WIDTH: f32 = 1.5;
/// Ce qu'un trait et un point gagnent en taille, en pixels.
const LINE_GROWTH: f32 = 1.5;
const POINT_GROWTH: f32 = 5.0;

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

/// Aspect de l'entité choisie, d'après celui de sa couche. Elle est dessinée juste au-dessus.
pub fn highlight(style: &LayerStyle) -> LayerStyle {
    LayerStyle {
        color: COLOR,
        fill_opacity: style.fill_opacity.max(FILL_OPACITY),
        outline: OUTLINE,
        outline_matched: false,
        outline_width: style.outline_width.max(OUTLINE_WIDTH),
        line_width: style.line_width + LINE_GROWTH,
        point_size: style.point_size + POINT_GROWTH,
        ring: OUTLINE,
        ring_width: style.ring_width.max(OUTLINE_WIDTH),
    }
}

impl LayerList {
    /// Entités sous un point de l'écran, dans les couches qui se voient.
    pub fn pick(&self, camera: &Camera, view: Viewport, position: [f64; 2]) -> Picked {
        let spot = Spot::new(camera, view, position);
        let mut hits = Vec::new();
        for (layer, placed) in self.layers.iter().zip(self.placed()).rev() {
            // Une autre projection : la couche est en train d'être replacée.
            let ready = layer.index.projection == camera.projection;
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

impl Layers {
    /// Montre une entité sur la carte, puis lit ses attributs. `place` : voir [`Picked`].
    pub fn select(
        &self,
        view: &MapView,
        hit: Hit,
        place: [f64; 2],
    ) -> Result<Vec<Field>, &'static str> {
        let layers = self.list().layers;
        let layer = layers.into_iter().find(|layer| layer.id == hit.layer);
        let layer = layer.ok_or("content")?;
        let crs = Crs::from_code(layer.crs).ok_or("content")?;
        let shape = layer.data.feature(hit.feature);
        let mesh = prepare(&shape, crs, layer.index.projection)?;
        view.send(Message::Select {
            layer: hit.layer,
            place,
            mesh,
        });
        guard(|| layer.attributes.read(hit.feature))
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
        let mesh = LayerMesh::new(&data, &Placer::new(Crs::WGS_84, map)).unwrap();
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

    /// Sinon, l'aspect d'origine dépasserait autour de l'entité choisie.
    #[test]
    fn the_chosen_feature_covers_its_former_look() {
        let mut bold = LayerStyle::new([0; 3]);
        (bold.fill_opacity, bold.outline_width, bold.ring_width) = (100, 10.0, 6.0);
        for style in [LayerStyle::new([0; 3]), bold] {
            let shown = highlight(&style);
            assert!(shown.fill_opacity >= style.fill_opacity);
            assert!(shown.outline_width >= style.outline_width);
            assert!(shown.line_width > style.line_width);
            assert!(shown.point_size > style.point_size && shown.ring_width >= style.ring_width);
        }
    }
}
