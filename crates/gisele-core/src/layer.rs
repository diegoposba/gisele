//! Données d'une couche vecteur, telles que lues dans le fichier.

use serde::Serialize;

/// Position dans le système de la couche : est puis nord, ou longitude puis latitude.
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

    /// Ajoute la suite d'une couche lue en plusieurs parts.
    pub fn append(&mut self, mut next: Self) {
        self.features += next.features;
        self.points.append(&mut next.points);
        self.lines.append(&mut next.lines);
        self.polygons.append(&mut next.polygons);
    }

    pub fn positions(&self) -> impl Iterator<Item = Position> {
        let lines = self.lines.iter().flatten();
        let polygons = self.polygons.iter().flatten().flatten();
        self.points.iter().chain(lines).chain(polygons).copied()
    }
}

/// Emprise dans le monde de la carte.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldBounds {
    pub min: [f64; 2],
    pub max: [f64; 2],
}

impl WorldBounds {
    pub fn point(world: [f64; 2]) -> Self {
        Self {
            min: world,
            max: world,
        }
    }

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
    fn kind_describes_the_content() {
        let mut data = VectorData::default();
        assert_eq!(data.kind(), None);
        data.points = vec![[0.0, 0.0]];
        assert_eq!(data.kind(), Some(GeometryKind::Points));
        data.lines = vec![vec![[-180.0, 90.0], [90.0, 0.0]]];
        assert_eq!(data.kind(), Some(GeometryKind::Mixed));
        assert_eq!(data.positions().count(), 3);
    }
}
