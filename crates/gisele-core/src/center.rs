//! Endroit où poser le cercle d'une entité : un seul par entité, même en plusieurs morceaux.
//!
//! Le calcul se fait dans le système de la couche : le cercle ne bouge pas quand la carte change de
//! projection.

use std::num::NonZero;
use std::thread;

use crate::crs::Crs;
use crate::layer::{Position, Shape, VectorData};

/// Entités placées d'un coup.
const BATCH: usize = 4096;

/// Place d'une entité.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seat {
    pub at: Position,
    /// Côté du carré qui a la surface de son plus grand polygone, trous compris. Zéro : c'est un point.
    pub side: f64,
}

/// Centre de chaque entité : à l'intérieur de son plus grand polygone, ou sur le point le plus
/// proche du milieu des siens. `None` si elle n'a ni l'un ni l'autre.
pub fn centers(data: &VectorData, crs: Crs) -> Vec<Option<Position>> {
    let seats = seats(data, crs).into_iter();
    seats.map(|seat| seat.map(|seat| seat.at)).collect()
}

/// Les mêmes, avec la taille de chaque entité.
pub fn seats(data: &VectorData, crs: Crs) -> Vec<Option<Seat>> {
    let degrees = crs.is_geographic();
    let ranks: Vec<usize> = (0..data.features).collect();
    let batches: Vec<_> = ranks.chunks(BATCH).collect();
    let cores = thread::available_parallelism().map_or(1, NonZero::get);
    let share = batches.len().div_ceil(cores).max(1);
    thread::scope(|scope| {
        let threads: Vec<_> = (batches.chunks(share))
            .map(|batches| {
                scope.spawn(move || {
                    let ranks = batches.iter().copied().flatten();
                    ranks.map(|rank| seat(data, degrees, *rank)).collect()
                })
            })
            .collect();
        let seats = threads.into_iter().map(|thread| thread.join());
        seats
            .flat_map(|seats: thread::Result<Vec<_>>| {
                seats.expect("un calcul ne s'arrête pas en route")
            })
            .collect()
    })
}

fn seat(data: &VectorData, degrees: bool, rank: usize) -> Option<Seat> {
    let polygons = &data.polygons[data.parts(Shape::Polygons, rank)];
    let largest = match polygons {
        // Le cas courant : rien à comparer.
        [only] => Some(only),
        _ => {
            let sized = polygons
                .iter()
                .map(|polygon| (size(polygon, degrees), polygon));
            let largest = sized.max_by(|a, b| a.0.total_cmp(&b.0));
            largest.map(|(_, polygon)| polygon)
        }
    };
    let inside = largest.and_then(|polygon| {
        let side = (moments(polygon.first()?).0.abs() / 2.0).sqrt();
        inside(polygon).map(|at| Seat { at, side })
    });
    inside.or_else(|| {
        let at = middle(&data.points[data.parts(Shape::Points, rank)])?;
        Some(Seat { at, side: 0.0 })
    })
}

/// De quoi comparer la surface de deux polygones. En degrés, ceux du nord paraissent trop grands.
fn size(polygon: &[Vec<Position>], degrees: bool) -> f64 {
    let mut rings = polygon.iter().map(|ring| moments(ring).0.abs());
    let area = rings.next().unwrap_or_default() - rings.sum::<f64>();
    let latitude = polygon
        .iter()
        .flatten()
        .next()
        .map_or(0.0, |place| place[1]);
    if degrees {
        area * latitude.to_radians().cos()
    } else {
        area
    }
}

/// Deux fois la surface d'un anneau, signée, et son centre multiplié par trois fois ce nombre, vu
/// de son premier sommet : compter depuis lui garde la précision.
fn moments(ring: &[Position]) -> (f64, [f64; 2]) {
    let Some(origin) = ring.first() else {
        return Default::default();
    };
    let local = |place: &Position| [place[0] - origin[0], place[1] - origin[1]];
    let ends = ring.iter().zip(ring.iter().cycle().skip(1));
    ends.fold((0.0, [0.0; 2]), |(area, sum), (from, to)| {
        let (from, to) = (local(from), local(to));
        let cross = from[0] * to[1] - to[0] * from[1];
        (
            area + cross,
            [0, 1].map(|k| sum[k] + (from[k] + to[k]) * cross),
        )
    })
}

/// Centre de gravité d'un polygone s'il est à l'intérieur, sinon un point qui l'est, à la même
/// hauteur : au milieu du plus large passage.
fn inside(polygon: &[Vec<Position>]) -> Option<Position> {
    let origin = *polygon.first()?.first()?;
    let (mut area, mut sum) = (0.0, [0.0; 2]);
    for (rank, ring) in polygon.iter().enumerate() {
        let Some(first) = ring.first() else { continue };
        let (own, own_sum) = moments(ring);
        // Un trou se retire, quel que soit son sens.
        let sign = if rank == 0 {
            own.signum()
        } else {
            -own.signum()
        };
        area += sign * own;
        for k in 0..2 {
            sum[k] += sign * (own_sum[k] + 3.0 * own * (first[k] - origin[k]));
        }
    }
    let center = [0, 1].map(|k| origin[k] + sum[k] / (3.0 * area));
    if !center.iter().all(|value| value.is_finite()) {
        // Un polygone écrasé, sans surface.
        return middle(&polygon[0]);
    }
    let mut crossings = Vec::new();
    for ring in polygon {
        for (from, to) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            if (from[1] > center[1]) != (to[1] > center[1]) {
                let along = (center[1] - from[1]) / (to[1] - from[1]);
                crossings.push(from[0] + along * (to[0] - from[0]));
            }
        }
    }
    crossings.sort_by(f64::total_cmp);
    let passages = crossings.as_chunks::<2>().0;
    if passages
        .iter()
        .any(|[west, east]| (*west..=*east).contains(&center[0]))
    {
        return Some(center);
    }
    let widest = (passages.iter()).max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0])));
    // Sans passage, le polygone est trop mince pour que cela se voie.
    Some(widest.map_or(center, |[west, east]| [(west + east) / 2.0, center[1]]))
}

/// Celle des positions qui est la plus proche de leur milieu.
fn middle(places: &[Position]) -> Option<Position> {
    if let [only] = places {
        return Some(*only);
    }
    let sum = places
        .iter()
        .fold([0.0; 2], |sum, place| [0, 1].map(|k| sum[k] + place[k]));
    let mean = sum.map(|sum| sum / places.len() as f64);
    let gap = |place: &Position| (place[0] - mean[0]).hypot(place[1] - mean[1]);
    let near = places.iter().min_by(|a, b| gap(a).total_cmp(&gap(b)));
    near.copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(polygons: Vec<Vec<Vec<Position>>>, points: Vec<Position>) -> VectorData {
        let mut data = VectorData {
            polygons,
            points,
            ..Default::default()
        };
        data.close_feature();
        data
    }

    fn square([x, y]: Position, side: f64) -> Vec<Position> {
        vec![
            [x, y],
            [x + side, y],
            [x + side, y + side],
            [x, y + side],
            [x, y],
        ]
    }

    fn only(data: &VectorData, crs: Crs) -> Position {
        let centers = centers(data, crs);
        assert_eq!(centers.len(), 1);
        centers[0].unwrap()
    }

    fn assert_close(a: Position, b: Position) {
        let close = (0..2).all(|k| (a[k] - b[k]).abs() < 1e-6);
        assert!(close, "{a:?} et non {b:?}");
    }

    const LAMBERT: Crs = Crs::LAMBERT_93;

    #[test]
    fn a_circle_sits_at_the_center_of_its_polygon() {
        let place = [652_000.0, 6_862_000.0];
        let mut ring = square(place, 10.0);
        assert_close(
            only(&layer(vec![vec![ring.clone()]], Vec::new()), LAMBERT),
            [652_005.0, 6_862_005.0],
        );
        // Dans l'autre sens, ou sans répéter le premier sommet, c'est le même.
        ring.reverse();
        ring.pop();
        assert_close(
            only(&layer(vec![vec![ring]], Vec::new()), LAMBERT),
            [652_005.0, 6_862_005.0],
        );
        // Un trou repousse le centre.
        let holed = vec![square([0.0, 0.0], 10.0), square([5.0, 2.5], 5.0)];
        assert_close(
            only(&layer(vec![holed], Vec::new()), LAMBERT),
            [(500.0 - 25.0 * 7.5) / 75.0, 5.0],
        );
    }

    #[test]
    fn it_stays_inside_a_crescent() {
        // Un U : son centre de gravité est dans le vide.
        let crescent = vec![
            [0.0, 0.0],
            [10.0, 0.0],
            [10.0, 10.0],
            [8.0, 10.0],
            [8.0, 1.0],
            [1.0, 1.0],
            [1.0, 10.0],
            [0.0, 10.0],
        ];
        let [x, y] = only(&layer(vec![vec![crescent]], Vec::new()), LAMBERT);
        // Dans la branche la plus large.
        assert_eq!(x, 9.0);
        assert!((1.0..10.0).contains(&y));
        // Un anneau : jamais dans son trou.
        let ring = vec![square([0.0, 0.0], 10.0), square([1.0, 1.0], 8.0)];
        let [x, _] = only(&layer(vec![ring], Vec::new()), LAMBERT);
        assert!(!(1.0..9.0).contains(&x));
    }

    #[test]
    fn a_feature_in_pieces_has_a_single_circle() {
        let pieces = vec![
            vec![square([0.0, 0.0], 2.0)],
            vec![square([50.0, 0.0], 4.0)],
            vec![square([90.0, 0.0], 3.0)],
        ];
        let data = layer(pieces, vec![[7.0, 7.0]]);
        assert_close(only(&data, LAMBERT), [52.0, 2.0]);
        // En degrés, le plus grand au sol n'est pas le plus large sur le papier.
        let north = vec![
            vec![square([10.0, 78.0], 1.2)],
            vec![square([10.0, 45.0], 1.0)],
        ];
        assert_close(only(&layer(north, Vec::new()), Crs::WGS_84), [10.5, 45.5]);
        // Plusieurs points : celui du milieu.
        let points = layer(Vec::new(), vec![[0.0, 0.0], [4.0, 0.0], [5.0, 0.0]]);
        assert_eq!(only(&points, LAMBERT), [4.0, 0.0]);
    }

    #[test]
    fn poor_shapes_never_stop_it() {
        let flat = vec![vec![[1.0, 1.0], [3.0, 1.0], [1.0, 1.0]]];
        let [x, y] = only(&layer(vec![flat], Vec::new()), LAMBERT);
        assert!((1.0..=3.0).contains(&x) && y == 1.0);
        assert_eq!(centers(&layer(Vec::new(), Vec::new()), LAMBERT), [None]);
        assert_eq!(
            centers(&layer(vec![Vec::new()], Vec::new()), LAMBERT),
            [None]
        );
        assert_eq!(centers(&VectorData::default(), LAMBERT), []);
        // Une position insensée ne vaut pas mieux ici qu'ailleurs, mais n'arrête rien.
        let wrong = vec![vec![[f64::NAN, 1.0], [3.0, 1.0], [1.0, 5.0]]];
        assert_eq!(centers(&layer(vec![wrong], Vec::new()), LAMBERT).len(), 1);
    }
}
