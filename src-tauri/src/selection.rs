//! Entité choisie d'un clic : la retrouver, la montrer sur la carte, lire ses attributs.

use gisele_core::camera::{Camera, Viewport};
use gisele_core::crs::{Crs, Placer};
use gisele_core::pick::Spot;
use gisele_core::style::LayerStyle;
use gisele_io::Field;
use serde::Serialize;

use crate::layers::{LayerList, Layers, guard, prepare};
use crate::map_view::{MapView, Message};

/// Couleurs de `design/tokens.css`, `selection` et `lisere`, en thème clair puis sombre.
const LIGHT: [[u8; 3]; 2] = [[0x4a, 0x67, 0x43], [0xfc, 0xfa, 0xf1]];
const DARK: [[u8; 3]; 2] = [[0xa6, 0xd3, 0x97], [0x1d, 0x14, 0x0d]];
/// Épaisseur du trait et du liseré, des deux côtés ensemble, en pixels.
const WIDTH: f32 = 3.5;
const EDGE: f32 = 4.5;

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

/// Aspect de l'entité choisie, d'après celui de sa couche : son liseré, puis son trait.
/// `dark` : la carte est sombre, et non seulement l'interface.
pub fn highlight(style: &LayerStyle, dark: bool) -> [LayerStyle; 2] {
    let [color, edge] = if dark { DARK } else { LIGHT };
    let outline_width = style.outline_width.max(WIDTH);
    let line_width = style.line_width + WIDTH / 2.0;
    // L'intérieur d'un polygone ou d'un point garde sa couleur : elle peut avoir un sens.
    let line = LayerStyle {
        fill_opacity: 0,
        outline: color,
        outline_width,
        line_width,
        ring: color,
        ring_width: WIDTH,
        ..*style
    };
    let edge = LayerStyle {
        color: edge,
        outline: edge,
        outline_width: outline_width + EDGE,
        line_width: line_width + EDGE,
        ring: edge,
        ring_width: WIDTH + EDGE / 2.0,
        ..line
    };
    [edge, line]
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

    #[test]
    fn the_edge_goes_past_the_line_everywhere() {
        for style in [LayerStyle::new([0; 3]), {
            let mut style = LayerStyle::new([0; 3]);
            (style.outline_width, style.line_width) = (10.0, 20.0);
            style
        }] {
            let [edge, line] = highlight(&style, false);
            assert!(edge.outline_width > line.outline_width);
            assert!(edge.line_width > line.line_width && line.line_width > style.line_width);
            assert!(edge.ring_width > line.ring_width);
        }
    }
}
