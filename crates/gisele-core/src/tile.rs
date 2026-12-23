//! Tuiles du découpage web standard (z/x/y, origine en haut à gauche).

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
