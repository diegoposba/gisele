//! Données d'une couche vecteur, telles que lues dans le fichier.

use std::ops::Range;

use serde::{Deserialize, Serialize};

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
    pub owners: Owners,
}

/// Rang de l'entité dont vient chaque point, ligne et polygone, par ordre croissant.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Owners {
    points: Vec<u32>,
    lines: Vec<u32>,
    polygons: Vec<u32>,
}

impl Owners {
    fn of(&self, shape: Shape) -> &[u32] {
        match shape {
            Shape::Points => &self.points,
            Shape::Lines => &self.lines,
            Shape::Polygons => &self.polygons,
        }
    }
}

/// Type d'une géométrie simple.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Polygons,
    Lines,
    Points,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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

    /// Termine une entité : les géométries ajoutées depuis la précédente sont les siennes.
    pub fn close_feature(&mut self) {
        let rank = self.features as u32;
        self.features += 1;
        self.owners.points.resize(self.points.len(), rank);
        self.owners.lines.resize(self.lines.len(), rank);
        self.owners.polygons.resize(self.polygons.len(), rank);
    }

    /// Rang de l'entité dont vient une géométrie.
    pub fn owner(&self, shape: Shape, rank: usize) -> Option<usize> {
        let owner = self.owners.of(shape).get(rank)?;
        Some(*owner as usize)
    }

    /// Rangs des géométries d'une entité.
    pub fn parts(&self, shape: Shape, rank: usize) -> Range<usize> {
        let owners = self.owners.of(shape);
        let start = owners.partition_point(|owner| (*owner as usize) < rank);
        start..owners.partition_point(|owner| *owner as usize <= rank)
    }

    /// Géométries d'une seule entité.
    pub fn feature(&self, rank: usize) -> Self {
        let mut feature = Self {
            points: self.points[self.parts(Shape::Points, rank)].to_vec(),
            lines: self.lines[self.parts(Shape::Lines, rank)].to_vec(),
            polygons: self.polygons[self.parts(Shape::Polygons, rank)].to_vec(),
            ..Self::default()
        };
        feature.close_feature();
        feature
    }

    /// Une seule entité, dont un cercle au centre remplace les points.
    pub fn with_center(mut self, center: Option<Position>) -> Self {
        self.points = center.into_iter().collect();
        self.owners.points = vec![0; self.points.len()];
        self
    }

    /// Ajoute la suite d'une couche lue en plusieurs parts.
    pub fn append(&mut self, mut next: Self) {
        let first = self.features as u32;
        let shifted = |owners: Vec<u32>| owners.into_iter().map(move |owner| first + owner);
        self.owners.points.extend(shifted(next.owners.points));
        self.owners.lines.extend(shifted(next.owners.lines));
        (self.owners.polygons).extend(shifted(next.owners.polygons));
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
    #[test]
    fn each_geometry_knows_its_feature() {
        let mut data = VectorData::default();
        data.points.push([0.0, 0.0]);
        data.close_feature();
        data.close_feature(); // sans géométrie
        let mut next = VectorData::default();
        next.points.extend([[1.0, 1.0], [2.0, 2.0]]);
        next.lines.push(vec![[1.0, 1.0], [2.0, 2.0]]);
        next.close_feature();
        data.append(next);
        assert_eq!(data.features, 3);
        let owners = [0, 1, 2, 3].map(|rank| data.owner(Shape::Points, rank));
        assert_eq!(owners, [Some(0), Some(2), Some(2), None]);
        assert_eq!(data.feature(0).points, [[0.0, 0.0]]);
        assert_eq!(data.feature(1).kind(), None);
        let last = data.feature(2);
        assert_eq!((last.points.len(), last.lines.len()), (2, 1));
        assert_eq!(data.feature(3).kind(), None);
    }
}
