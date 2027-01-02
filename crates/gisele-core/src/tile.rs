//! Tuiles du découpage web standard (z/x/y, origine en haut à gauche).

use std::collections::HashMap;
use std::sync::Arc;

use crate::layer::WorldBounds;
use crate::projection::{Projection, mercator_to_lon_lat};

/// Côté d'une tuile, en pixels logiques.
pub const TILE_SIZE: f64 = 256.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TileId {
    pub z: u8,
    pub x: u32,
    pub y: u32,
}

impl TileId {
    pub const fn new(z: u8, x: u32, y: u32) -> Self {
        Self { z, x, y }
    }

    /// Tuile du niveau supérieur qui contient celle-ci.
    pub fn parent(self) -> Option<Self> {
        (self.z > 0).then(|| Self::new(self.z - 1, self.x / 2, self.y / 2))
    }

    /// Les quatre tuiles du niveau inférieur.
    pub fn children(self) -> [Self; 4] {
        let (z, x, y) = (self.z + 1, self.x * 2, self.y * 2);
        [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| Self::new(z, x + dx, y + dy))
    }

    /// Place de cette tuile dans une tuile qui la contient : `[x0, y0, x1, y1]` entre 0 et 1.
    pub fn rect_in(self, ancestor: Self) -> [f32; 4] {
        let n = f64::from(1u32 << (self.z - ancestor.z));
        let x = f64::from(self.x) / n - f64::from(ancestor.x);
        let y = f64::from(self.y) / n - f64::from(ancestor.y);
        [x, y, x + 1.0 / n, y + 1.0 / n].map(|v| v as f32)
    }
}

/// Découpage des images d'un service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tiling {
    /// Zooms servis, bornes comprises.
    pub zooms: [u8; 2],
    /// Côté des images, en pixels.
    pub side: u32,
    /// Images faites pour les écrans à forte densité : agrandies, leurs textes seraient trop gros.
    pub dense: bool,
}

impl Default for Tiling {
    fn default() -> Self {
        Self {
            zooms: [0, 19],
            side: TILE_SIZE as u32,
            dense: false,
        }
    }
}

impl Tiling {
    /// Niveaux à ajouter au zoom de la carte pour qu'un pixel d'image vaille un pixel de l'écran.
    /// `scale` : pixels de l'écran par pixel logique.
    pub fn shift(&self, scale: f64) -> f64 {
        let shift = scale.log2() - (f64::from(self.side.max(1)) / TILE_SIZE).log2();
        if self.dense { shift.max(0.0) } else { shift }
    }
}

/// Forme d'une tuile sur la carte. Les tuiles sont faites pour le Web Mercator : dans une autre
/// projection, elles sont découpées en facettes, chacune replacée au bon endroit.
#[derive(Debug, Clone, PartialEq)]
pub struct TileShape {
    /// Nombre de facettes par côté : 1 ou un nombre pair, pour pouvoir couper une tuile en quatre.
    pub cells: usize,
    /// Coins des facettes dans le monde, ligne par ligne depuis le nord-ouest.
    pub points: Vec<[f64; 2]>,
    pub bounds: WorldBounds,
    /// Largeur au milieu de la tuile, comparée à celle qu'elle aurait en Web Mercator.
    pub stretch: f64,
}

impl TileShape {
    pub fn new(projection: Projection, id: TileId) -> Self {
        // Assez de facettes pour que l'écart reste bien inférieur au pixel.
        let cells = match (projection, id.z) {
            (Projection::WebMercator, _) => 1,
            (_, 0..4) => 16,
            (_, 4..7) => 8,
            (_, 7..10) => 4,
            _ => 2,
        };
        // Un même bord donne toujours le même nombre : les tuiles voisines se touchent exactement.
        let n = f64::from(id.z).exp2();
        let along = |start: u32, i: usize| (f64::from(start) + i as f64 / cells as f64) / n;
        let mut points: Vec<[f64; 2]> = (0..=cells)
            .flat_map(|j| (0..=cells).map(move |i| [i, j]))
            .map(|[i, j]| [along(id.x, i), along(id.y, j)])
            .collect();
        if projection != Projection::WebMercator {
            for p in &mut points {
                let (lon, lat) = mercator_to_lon_lat(*p);
                *p = [lon, lat];
            }
            projection.place(&mut points);
        }
        let bounds = points.iter().map(|p| WorldBounds::point(*p));
        let middle = &points[cells / 2 * (cells + 1)..][..=cells];
        let widths = middle
            .windows(2)
            .map(|p| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]));
        Self {
            cells,
            stretch: widths.sum::<f64>() * n,
            bounds: bounds
                .reduce(WorldBounds::union)
                .expect("quatre coins au moins"),
            points,
        }
    }
}

/// Formes déjà calculées, pour la projection en cours.
#[derive(Debug, Default)]
pub struct TileShapes {
    projection: Projection,
    shapes: HashMap<TileId, Arc<TileShape>>,
}

impl TileShapes {
    /// Au-delà, on repart de zéro : les recalculer prend quelques millisecondes.
    const LIMIT: usize = 4000;

    pub fn get(&mut self, projection: Projection, id: TileId) -> Arc<TileShape> {
        if self.projection != projection || self.shapes.len() >= Self::LIMIT {
            self.projection = projection;
            self.shapes.clear();
        }
        let shape = self.shapes.entry(id);
        shape
            .or_insert_with(|| Arc::new(TileShape::new(projection, id)))
            .clone()
    }
}

/// Image d'une tuile, décodée en RVBA 8 bits (sRGB).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TileImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parent_and_children_agree() {
        let tile = TileId::new(5, 16, 11);
        assert!(tile.children().iter().all(|c| c.parent() == Some(tile)));
        assert_eq!(TileId::new(0, 0, 0).parent(), None);
    }

    #[test]
    fn larger_images_are_taken_less_detailed() {
        let plain = Tiling::default();
        assert_eq!((plain.shift(1.0), plain.shift(2.0)), (0.0, 1.0));
        let large = Tiling { side: 512, ..plain };
        assert_eq!((large.shift(1.0), large.shift(2.0)), (-1.0, 0.0));
        let dense = Tiling {
            dense: true,
            ..large
        };
        assert_eq!((dense.shift(1.0), dense.shift(2.0)), (0.0, 0.0));
    }

    #[test]
    fn rect_in_ancestor() {
        let ancestor = TileId::new(3, 4, 2);
        assert_eq!(ancestor.rect_in(ancestor), [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(TileId::new(4, 9, 4).rect_in(ancestor), [0.5, 0.0, 1.0, 0.5]);
        assert_eq!(
            TileId::new(5, 16, 11).rect_in(ancestor),
            [0.0, 0.75, 0.25, 1.0]
        );
    }
}
