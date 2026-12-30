//! Surface des entités, mesurée sur la Terre et non sur la carte : la projection n'y change rien.

use std::f64::consts::{PI, TAU};
use std::num::NonZero;
use std::thread;

use crate::crs::{Crs, to_degrees};
use crate::layer::{Position, Shape, VectorData};

/// Ellipsoïde WGS 84 : demi-grand axe, en kilomètres, et excentricité.
const AXIS: f64 = 6378.137;
const ECCENTRICITY: f64 = 0.081_819_190_842_621_5;
/// Ce que vaut [`height`] au pôle, avant de la ramener à 1.
const POLE: f64 = 1.995_531_087_502_836_7;
/// Polygones mesurés d'un coup.
const BATCH: usize = 4096;

/// Surface de chaque entité, en kilomètres carrés, sans ses trous. `NaN` si l'une de ses positions
/// n'a pas de sens, zéro si elle n'a pas de polygone.
pub fn areas(data: &VectorData, crs: Crs) -> Vec<f64> {
    let batches: Vec<_> = data.polygons.chunks(BATCH).collect();
    let cores = thread::available_parallelism().map_or(1, NonZero::get);
    let share = batches.len().div_ceil(cores).max(1);
    let measured: Vec<f64> = thread::scope(|scope| {
        let threads: Vec<_> = (batches.chunks(share))
            .map(|batches| {
                scope.spawn(move || {
                    let areas = batches.iter().flat_map(|batch| measure(batch, crs));
                    areas.collect::<Vec<_>>()
                })
            })
            .collect();
        let areas = threads.into_iter().map(|thread| thread.join());
        areas
            .flat_map(|areas| areas.expect("un calcul ne s'arrête pas en route"))
            .collect()
    });
    let mut areas = vec![0.0; data.features];
    for (rank, area) in measured.into_iter().enumerate() {
        if let Some(owner) = data.owner(Shape::Polygons, rank) {
            areas[owner] += area;
        }
    }
    areas
}

fn measure(polygons: &[Vec<Vec<Position>>], crs: Crs) -> Vec<f64> {
    let mut degrees: Vec<Position> = polygons.iter().flatten().flatten().copied().collect();
    to_degrees(crs, &mut degrees);
    let mut left = degrees.as_slice();
    let mut ring = |positions: &Vec<Position>| {
        let (own, next) = left.split_at(positions.len());
        left = next;
        enclosed(own)
    };
    let mut measured = Vec::with_capacity(polygons.len());
    for polygon in polygons {
        let mut rings = polygon.iter().map(&mut ring);
        let outline = rings.next().unwrap_or_default();
        measured.push(outline - rings.sum::<f64>());
    }
    measured
}

/// Surface entourée par un anneau, quel que soit son sens. L'ellipsoïde y est ramené à la sphère de
/// même surface (J. P. Snyder, « Map Projections: A Working Manual », 1987, chapitre 3), où chaque
/// bord suit le plus court chemin. La surface entre un bord et l'équateur y est exacte.
fn enclosed(ring: &[Position]) -> f64 {
    let Some([_, origin]) = ring.first() else {
        return 0.0;
    };
    // Compter depuis l'anneau, et non depuis l'équateur, garde la précision des petites surfaces.
    let origin = height(*origin);
    let (mut sum, mut turn) = (0.0, 0.0);
    let mut from = height(ring[0][1]);
    for (start, end) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        let to = height(end[1]);
        let mut along = (end[0] - start[0]).to_radians();
        // Au 180e méridien, le chemin le plus court.
        along -= (along / TAU).round() * TAU;
        turn += along;
        let straight = along * (from + to) / 2.0;
        sum +=
            along * ((from - origin) + (to - origin)) / 2.0 + (under(along, from, to) - straight);
        from = to;
    }
    let sum = if turn.abs() < PI {
        sum.abs()
    } else {
        // L'anneau fait le tour d'un pôle : la surface va jusqu'à lui.
        TAU - (sum + turn * origin).abs()
    };
    AXIS * AXIS / 2.0 * POLE * sum
}

/// Surface entre l'équateur et le plus court chemin entre deux points, sur une sphère de rayon 1.
/// `from`, `to` : sinus de leurs latitudes.
fn under(along: f64, from: f64, to: f64) -> f64 {
    let half = |sin: f64| sin / (1.0 + (1.0 - sin * sin).max(0.0).sqrt());
    let (from, to) = (half(from), half(to));
    2.0 * ((along / 2.0).tan() * (from + to) / (1.0 + from * to)).atan()
}

/// Sinus de la latitude, sur la sphère de même surface.
fn height(degrees: f64) -> f64 {
    let e = ECCENTRICITY;
    let sin = degrees.to_radians().sin();
    (1.0 - e * e) * (sin / (1.0 - (e * sin).powi(2)) + (e * sin).atanh() / e) / POLE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(polygons: Vec<Vec<Vec<Position>>>) -> VectorData {
        let mut data = VectorData {
            polygons,
            ..VectorData::default()
        };
        data.close_feature();
        data
    }

    fn area(ring: &[Position], code: u16) -> f64 {
        let data = layer(vec![vec![ring.to_vec()]]);
        areas(&data, Crs::from_code(code).unwrap())[0]
    }

    fn close(own: f64, expected: f64, share: f64) {
        let gap = (own - expected).abs() / expected;
        assert!(gap < share, "{own} au lieu de {expected}");
    }

    #[test]
    fn the_whole_earth_and_its_parts() {
        assert!((height(90.0) - 1.0).abs() < 1e-12, "{}", height(90.0));
        let half = [[-180.0, 0.0], [-60.0, 0.0], [60.0, 0.0], [180.0, 0.0]];
        // Surface de l'ellipsoïde WGS 84 : 510 065 621,724 km².
        close(area(&half, 4326), 510_065_621.724 / 2.0, 1e-9);
        let north = [[-120.0, 60.0], [0.0, 60.0], [120.0, 60.0]];
        let south = [[-120.0, -60.0], [120.0, -60.0], [0.0, -60.0]];
        close(area(&north, 4326), area(&south, 4326), 1e-12);
    }

    /// Un carré de dix kilomètres près du méridien central, où le Lambert 93 ne déforme que de
    /// 1 pour 1000 au plus.
    #[test]
    fn a_square_in_lambert() {
        let (x, y) = (700_000.0, 6_600_000.0);
        let square = [
            [x, y],
            [x + 1e4, y],
            [x + 1e4, y + 1e4],
            [x, y + 1e4],
            [x, y],
        ];
        close(area(&square, 2154), 100.0, 3e-3);
        let small = [[x, y], [x + 10.0, y], [x + 10.0, y + 10.0], [x, y + 10.0]];
        close(area(&small, 2154), area(&square, 2154) / 1e6, 1e-4);
    }

    /// Surfaces mesurées par QGIS 3.40 sur l'ellipsoïde.
    #[test]
    fn agrees_with_qgis() {
        let square = [[7e5, 6.6e6], [7.1e5, 6.6e6], [7.1e5, 6.61e6], [7e5, 6.61e6]];
        close(area(&square, 2154), 100.190_044_879, 1e-6);
        let europe = [[3.95e6, 2.32e6], [3.98e6, 2.321e6], [3.97e6, 2.35e6]];
        close(area(&europe, 3035), 439.996_065_812, 1e-6);
        close(
            area(&[[2.0, 45.0], [2.2, 45.1], [2.1, 45.3]], 4326),
            218.799_467_194,
            1e-4,
        );
    }

    #[test]
    fn holes_and_parts() {
        let square = |x: f64, size: f64| {
            vec![
                [x, 45.0],
                [x + size, 45.0],
                [x + size, 45.0 + size],
                [x, 45.0 + size],
            ]
        };
        let whole = areas(&layer(vec![vec![square(2.0, 1.0)]]), Crs::WGS_84)[0];
        let hole = areas(&layer(vec![vec![square(2.0, 0.5)]]), Crs::WGS_84)[0];
        let parts = vec![
            vec![square(2.0, 1.0), square(2.0, 0.5)],
            vec![square(8.0, 0.5)],
        ];
        close(areas(&layer(parts), Crs::WGS_84)[0], whole, 1e-9);
        assert!(hole > 0.0);
        assert_eq!(areas(&layer(Vec::new()), Crs::WGS_84), [0.0]);
    }

    #[test]
    fn across_the_antimeridian() {
        let here = [[-1.0, 10.0], [1.0, 10.0], [1.0, 12.0], [-1.0, 12.0]];
        let there = [[179.0, 10.0], [-179.0, 10.0], [-179.0, 12.0], [179.0, 12.0]];
        close(area(&there, 4326), area(&here, 4326), 1e-9);
    }
}
