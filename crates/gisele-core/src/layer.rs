//! Données d'une couche vecteur, telles que lues dans le fichier.

use serde::Serialize;

use crate::camera::lon_lat_to_world;

/// Latitude des bords nord et sud du carré Web Mercator.
const MAX_LATITUDE: f64 = 85.051_128_779_806_6;

/// Longitude et latitude, en degrés.
pub type Position = [f64; 2];

/// Géométries d'une couche. Les objets multiples sont séparés en morceaux simples.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct VectorData {
    /// Nombre d'entités du fichier, même sans géométrie.
    pub features: usize,
    pub points: Vec<Position>,
    pub lines: Vec<Vec<Position>>,
    /// Pour chaque polygone : le contour, puis les trous.
    pub polygons: Vec<Vec<Vec<Position>>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum GeometryKind {
    Points,
    Lines,
    Polygons,
    Mixed,
}

impl VectorData {
    /// `None` : la couche n'a rien à montrer.
    pub fn kind(&self) -> Option<GeometryKind> {
        match (
            self.points.is_empty(),
            self.lines.is_empty(),
            self.polygons.is_empty(),
        ) {
            (true, true, true) => None,
            (false, true, true) => Some(GeometryKind::Points),
            (true, false, true) => Some(GeometryKind::Lines),
            (true, true, false) => Some(GeometryKind::Polygons),
            _ => Some(GeometryKind::Mixed),
        }
    }

    pub fn positions(&self) -> impl Iterator<Item = Position> {
        let lines = self.lines.iter().flatten();
        let polygons = self.polygons.iter().flatten().flatten();
        self.points.iter().chain(lines).chain(polygons).copied()
    }

    /// Emprise dans le carré unité Web Mercator.
    pub fn world_bounds(&self) -> Option<WorldBounds> {
        self.positions()
            .map(|p| {
                let w = to_world(p);
                WorldBounds { min: w, max: w }
            })
            .reduce(WorldBounds::union)
    }
}

/// Position dans le carré unité ; les pôles sont ramenés à ses bords.
pub fn to_world([lon, lat]: Position) -> [f64; 2] {
    lon_lat_to_world(lon, lat.clamp(-MAX_LATITUDE, MAX_LATITUDE)).map(|v| v.clamp(0.0, 1.0))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldBounds {
    pub min: [f64; 2],
    pub max: [f64; 2],
}

impl WorldBounds {
    pub fn union(self, other: Self) -> Self {
        Self {
            min: [self.min[0].min(other.min[0]), self.min[1].min(other.min[1])],
            max: [self.max[0].max(other.max[0]), self.max[1].max(other.max[1])],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_and_bounds_describe_the_content() {
        let mut data = VectorData::default();
        assert_eq!(data.kind(), None);
        assert_eq!(data.world_bounds(), None);
        data.points = vec![[0.0, 0.0]];
        assert_eq!(data.kind(), Some(GeometryKind::Points));
        data.lines = vec![vec![[-180.0, 90.0], [90.0, 0.0]]];
        assert_eq!(data.kind(), Some(GeometryKind::Mixed));
        let bounds = data.world_bounds().unwrap();
        assert_eq!(bounds.min[0], 0.0);
        assert!(bounds.min[1].abs() < 1e-9, "le pôle est ramené au bord");
        assert_eq!(bounds.max[0], 0.75);
        assert!((bounds.max[1] - 0.5).abs() < 1e-9);
    }
}
