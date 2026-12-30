//! Entités regroupées par hexagone. H3 découpe toute la Terre en hexagones, de seize tailles fixes :
//! deux cartes faites avec la même taille se comparent case par case.
//!
//! H3 travaille en longitude et latitude. Les hexagones forment ensuite une couche ordinaire, que la
//! carte place dans sa projection.

use std::num::NonZero;
use std::ops::RangeInclusive;
use std::thread;

use h3o::{CellIndex, LatLng, Resolution};
use serde::{Deserialize, Serialize};

use crate::center::centers;
use crate::crs::{Crs, to_degrees};
use crate::layer::{Position, VectorData};

/// De la plus grande à la plus petite : 2 200 kilomètres, puis moins d'un mètre.
pub const SIZES: RangeInclusive<u8> = 0..=15;
/// Hexagones que la taille proposée fait tenir dans l'étendue des entités, au plus.
const PROPOSED: f64 = 2500.0;
/// Entités regardées pour proposer une taille : un échantillon suffit.
const SAMPLE: usize = 10_000;
/// Surface de la Terre, en kilomètres carrés.
const EARTH: f64 = 510_065_621.7;

/// Façon de résumer les nombres des entités d'un hexagone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Statistic {
    #[default]
    Sum,
    Mean,
    Min,
    Max,
}

/// Un hexagone qui contient des entités.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hexagon {
    cell: CellIndex,
    /// Ses entités.
    pub count: u32,
    /// Celles qui ont un nombre.
    pub valued: u32,
    sum: f64,
    min: f64,
    max: f64,
}

impl Hexagon {
    fn new(cell: CellIndex) -> Self {
        Self {
            cell,
            count: 0,
            valued: 0,
            sum: 0.0,
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
        }
    }

    fn add(&mut self, value: f64) {
        self.count += 1;
        if !value.is_nan() {
            self.valued += 1;
            self.sum += value;
            self.min = self.min.min(value);
            self.max = self.max.max(value);
        }
    }

    /// Son identifiant H3, comme l'écrivent les autres logiciels.
    pub fn code(&self) -> String {
        self.cell.to_string()
    }

    /// `NaN` : aucune de ses entités n'a de nombre.
    pub fn summary(&self, by: Statistic) -> f64 {
        if self.valued == 0 {
            return f64::NAN;
        }
        match by {
            Statistic::Sum => self.sum,
            Statistic::Mean => self.sum / f64::from(self.valued),
            Statistic::Min => self.min,
            Statistic::Max => self.max,
        }
    }
}

fn resolution(size: u8) -> Resolution {
    Resolution::try_from(size.min(*SIZES.end())).expect("une des seize tailles")
}

/// Distance entre deux côtés opposés d'un hexagone, en mètres. C'est une moyenne : d'un bout à
/// l'autre de la Terre, leur surface peut aller du simple au double.
pub fn width(size: u8) -> f64 {
    let cells = 2.0 + 120.0 * 7f64.powi(size.into());
    (EARTH / cells * 2.0 / 3f64.sqrt()).sqrt() * 1000.0
}

/// Taille dont la largeur est la plus proche de celle-ci, en mètres.
pub fn nearest(width: f64) -> u8 {
    let far = |size: &u8| (self::width(*size) / width).ln().abs();
    let nearest = SIZES.min_by(|a, b| far(a).total_cmp(&far(b)));
    nearest.unwrap_or_default()
}

/// Place de chaque entité, en longitude et latitude : son point, ou le centre d'un polygone. `NaN`
/// si elle n'en a pas.
pub fn places(data: &VectorData, crs: Crs) -> Vec<Position> {
    let mut places: Vec<Position> = (centers(data, crs).into_iter())
        .map(|center| center.unwrap_or([f64::NAN; 2]))
        .collect();
    let share = share(places.len());
    thread::scope(|scope| {
        for places in places.chunks_mut(share) {
            scope.spawn(move || to_degrees(crs, places));
        }
    });
    places
}

/// Ce que chaque cœur prend d'une liste de cette longueur.
fn share(length: usize) -> usize {
    let cores = thread::available_parallelism().map_or(1, NonZero::get);
    length.div_ceil(cores).max(1024)
}

/// Hexagone d'un endroit. `None` : il n'est nulle part sur la Terre.
fn cell([lon, lat]: Position, resolution: Resolution) -> Option<CellIndex> {
    let place = LatLng::new(lat, lon).ok()?;
    (lat.abs() <= 90.0).then(|| place.to_cell(resolution))
}

/// Regroupe des entités. `kept` : rangs de celles qui comptent, si ce n'est pas toutes. `values` :
/// un nombre par entité, `NaN` si elle n'en a pas. Les hexagones viennent par ordre d'identifiant ;
/// aucun n'est vide.
pub fn gather(
    places: &[Position],
    values: Option<&[f64]>,
    kept: Option<&[u32]>,
    size: u8,
) -> Vec<Hexagon> {
    let resolution = resolution(size);
    let one = |rank: usize| {
        let value = values.and_then(|values| values.get(rank));
        let cell = cell(*places.get(rank)?, resolution)?;
        Some((cell, value.copied().unwrap_or(f64::NAN)))
    };
    let count = kept.map_or(places.len(), <[u32]>::len);
    let rank = |at: usize| kept.map_or(at, |kept| kept[at] as usize);
    let share = share(count);
    let mut found: Vec<(CellIndex, f64)> = thread::scope(|scope| {
        let threads: Vec<_> = (0..count.div_ceil(share))
            .map(|part| {
                let ranks = part * share..count.min((part + 1) * share);
                scope.spawn(move || ranks.map(rank).filter_map(one).collect::<Vec<_>>())
            })
            .collect();
        let found = threads.into_iter().map(|thread| thread.join());
        found
            .flat_map(|found| found.expect("un calcul ne s'arrête pas en route"))
            .collect()
    });
    // L'ordre des entités reste celui de la couche : les sommes ne changent pas d'un calcul à l'autre.
    found.sort_by_key(|(cell, _)| *cell);
    let mut hexagons: Vec<Hexagon> = Vec::new();
    for (cell, value) in found {
        if hexagons.last().is_none_or(|last| last.cell != cell) {
            hexagons.push(Hexagon::new(cell));
        }
        if let Some(last) = hexagons.last_mut() {
            last.add(value);
        }
    }
    hexagons
}

/// Rang de l'hexagone où se trouve un endroit, parmi ceux de [`gather`].
pub fn find(hexagons: &[Hexagon], place: Position) -> Option<usize> {
    let cell = cell(place, hexagons.first()?.cell.resolution())?;
    hexagons.binary_search_by_key(&cell, |hex| hex.cell).ok()
}

/// Taille qui convient à des entités : assez d'hexagones pour voir où elles se concentrent, mais pas
/// un pour chacune. Quelques entités très loin des autres n'y changent rien.
pub fn proposed(places: &[Position]) -> u8 {
    let step = places.len().div_ceil(SAMPLE).max(1);
    let seen = places.iter().step_by(step);
    let seen: Vec<_> = seen.filter(|place| place[0].is_finite()).collect();
    if seen.is_empty() {
        return *SIZES.start();
    }
    let extent = |axis: usize| {
        let mut list: Vec<f64> = seen.iter().map(|place| place[axis]).collect();
        list.sort_unstable_by(f64::total_cmp);
        let aside = list.len() / 100;
        [list[aside], list[list.len() - 1 - aside]]
    };
    let ([west, east], [south, north]) = (extent(0), extent(1));
    // Un degré de latitude, en kilomètres.
    let degree = 111.2;
    let shrink = south.midpoint(north).to_radians().cos();
    let area = (east - west) * shrink * degree * (north - south) * degree;
    let wanted = (seen.len() * step) as f64;
    let ideal = (area / wanted.clamp(1.0, PROPOSED)).max(1e-9);
    let far = |size: &u8| {
        let area = EARTH / (2.0 + 120.0 * 7f64.powi((*size).into()));
        (area / ideal).ln().abs()
    };
    let closest = SIZES.min_by(|a, b| far(a).total_cmp(&far(b)));
    closest.unwrap_or_default()
}

/// Contours des hexagones, en longitude et latitude : une entité chacun, dans le même ordre.
pub fn shape(hexagons: &[Hexagon]) -> VectorData {
    let outlines = |part: &[Hexagon]| -> Vec<_> {
        let outlines = part.iter().map(|hexagon| outline(hexagon.cell));
        outlines.collect()
    };
    let parts: Vec<_> = thread::scope(|scope| {
        let parts = hexagons.chunks(share(hexagons.len()));
        let parts: Vec<_> = (parts.map(|part| scope.spawn(move || outlines(part)))).collect();
        let parts = parts.into_iter().map(|part| part.join());
        parts.collect::<Result<_, _>>()
    })
    .unwrap_or_else(|stopped| std::panic::resume_unwind(stopped));
    let mut shape = VectorData::default();
    for rings in parts.into_iter().flatten() {
        shape
            .polygons
            .extend(rings.into_iter().map(|ring| vec![ring]));
        shape.close_feature();
    }
    shape
}

/// Contour d'un hexagone. Deux morceaux s'il est à cheval sur le 180e méridien, où la carte
/// s'arrête.
fn outline(cell: CellIndex) -> Vec<Vec<Position>> {
    let boundary = cell.boundary();
    let corners = boundary.iter().map(|corner| [corner.lng(), corner.lat()]);
    let mut corners: Vec<Position> = corners.collect();
    let pole = [90.0, -90.0].into_iter();
    let mut pole = pole.filter(|lat| self::cell([0.0, *lat], cell.resolution()) == Some(cell));
    if let Some(pole) = pole.next() {
        // Il fait le tour de la Terre : le bord de la carte le ferme.
        corners.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let ([first, .., last], edge) = (&corners[..], 180.0) else {
            return Vec::new();
        };
        let beyond = first[0] + 360.0 - last[0];
        let lat = last[1] + (first[1] - last[1]) * (edge - last[0]) / beyond;
        corners.insert(0, [-edge, lat]);
        corners.extend([[edge, lat], [edge, pole], [-edge, pole]]);
        return vec![closed(corners)];
    }
    let center = LatLng::from(cell).lng();
    for corner in &mut corners {
        corner[0] += 360.0 * ((center - corner[0]) / 360.0).round();
    }
    let side = if center < 0.0 { 360.0 } else { -360.0 };
    let shifted = corners.iter().map(|[lon, lat]| [lon + side, *lat]);
    let other = trimmed(&shifted.collect::<Vec<_>>());
    let pieces = [trimmed(&corners), other].into_iter();
    pieces.filter(|ring| ring.len() > 2).map(closed).collect()
}

fn closed(mut ring: Vec<Position>) -> Vec<Position> {
    ring.extend(ring.first().copied());
    ring
}

/// Ce qui reste d'un contour entre les deux bords de la carte.
fn trimmed(ring: &[Position]) -> Vec<Position> {
    let mut left = ring.to_vec();
    for edge in [-180.0, 180.0] {
        let inside = |corner: Position| (edge - corner[0]) * edge >= 0.0;
        let all = std::mem::take(&mut left);
        for (rank, &corner) in all.iter().enumerate() {
            let before = all[(rank + all.len() - 1) % all.len()];
            if inside(corner) != inside(before) {
                let part = (edge - before[0]) / (corner[0] - before[0]);
                left.push([edge, before[1] + part * (corner[1] - before[1])]);
            }
            if inside(corner) {
                left.push(corner);
            }
        }
    }
    left
}

#[cfg(test)]
mod tests {
    use super::*;

    const PARIS: Position = [2.3522, 48.8566];

    fn all(places: &[Position], values: &[f64], size: u8) -> Vec<Hexagon> {
        gather(places, Some(values), None, size)
    }

    #[test]
    fn a_width_gives_the_nearest_size() {
        for size in SIZES {
            assert_eq!(nearest(width(size)), size);
            assert_eq!(nearest(width(size) * 1.5), size);
        }
        assert_eq!((nearest(1e9), nearest(1e-3)), (0, 15));
    }

    /// Exemples de la documentation de H3 : ils ne doivent changer avec aucune version de la bibliothèque.
    #[test]
    fn places_fall_in_the_hexagons_of_the_standard() {
        let known = [
            ([40.0, 45.0], 2, "822d57fffffffff"),
            ([-74.044_444, 40.689_167], 10, "8a2a1072b59ffff"),
        ];
        for (place, size, code) in known {
            assert_eq!(all(&[place], &[1.0], size)[0].code(), code);
        }
        // Largeur moyenne : 2,4 kilomètres pour la septième, 5,16 kilomètres carrés d'après H3.
        assert!((width(7) - 2441.0).abs() < 1.0, "{}", width(7));
        assert!((width(0) / width(1) - 7f64.sqrt()).abs() < 0.03);
    }

    #[test]
    fn each_feature_counts_once_with_its_number() {
        let near = [PARIS[0] + 1e-4, PARIS[1]];
        let places = [PARIS, [-1.55, 47.2], near, PARIS, [f64::NAN; 2]];
        let hexagons = all(&places, &[4.0, 7.0, -1.0, f64::NAN, 100.0], 6);
        assert_eq!(hexagons.len(), 2, "sans place, une entité ne compte pas");
        let paris = &hexagons[find(&hexagons, PARIS).unwrap()];
        assert_eq!((paris.count, paris.valued), (3, 2));
        let read = [
            Statistic::Sum,
            Statistic::Mean,
            Statistic::Min,
            Statistic::Max,
        ];
        assert_eq!(read.map(|by| paris.summary(by)), [3.0, 1.5, -1.0, 4.0]);
        assert_eq!(find(&hexagons, [100.0, 0.0]), None);
        assert_eq!(find(&[], PARIS), None);

        // Il ne reste que ce que garde un filtre.
        let kept = gather(&places, None, Some(&[2, 4]), 6);
        assert_eq!((kept.len(), kept[0].count, kept[0].valued), (1, 1, 0));
        assert!(kept[0].summary(Statistic::Sum).is_nan());
    }

    /// Le travail est partagé entre les cœurs : rien ne se perd entre deux parts.
    #[test]
    fn a_long_list_gives_the_same_counts() {
        let places: Vec<Position> = (0..50_000)
            .map(|rank| [f64::from(rank % 360) - 180.0, f64::from(rank % 170) - 85.0])
            .collect();
        let hexagons = gather(&places, None, None, 2);
        let total: u32 = hexagons.iter().map(|hexagon| hexagon.count).sum();
        assert_eq!(total, 50_000);
        assert!(hexagons.is_sorted_by(|a, b| a.cell < b.cell));
    }

    /// Surface d'un contour, en degrés carrés.
    fn area(ring: &[Position]) -> f64 {
        let pairs = ring.windows(2);
        let doubled: f64 = pairs.map(|p| p[0][0] * p[1][1] - p[1][0] * p[0][1]).sum();
        doubled.abs() / 2.0
    }

    /// Ensemble, ils couvrent toute la carte, sans trou ni recouvrement, pôles compris.
    #[test]
    fn every_hexagon_of_the_world_fits_on_the_map() {
        for size in 0..3 {
            let places: Vec<_> = CellIndex::base_cells()
                .flat_map(|base| base.children(resolution(size)))
                .map(LatLng::from)
                .map(|center| [center.lng(), center.lat()])
                .collect();
            let hexagons = gather(&places, None, None, size);
            let shape = shape(&hexagons);
            assert_eq!(shape.features, hexagons.len());
            let rings = || shape.polygons.iter().map(|polygon| &polygon[0]);
            assert!(rings().flatten().all(|[lon, _]| lon.abs() <= 180.0));
            assert!(rings().all(|ring| ring.first() == ring.last()));
            let covered: f64 = rings().map(|ring| area(ring)).sum();
            assert!((covered / (360.0 * 180.0) - 1.0).abs() < 1e-6, "{covered}");
        }
    }

    #[test]
    fn the_proposed_size_follows_the_extent_and_the_number() {
        let spread = |count: usize, side: f64| -> Vec<Position> {
            let across = (count as f64).sqrt().ceil() as usize;
            let at = |rank: usize| rank as f64 / across as f64 * side;
            (0..count)
                .map(|rank| [2.0 + at(rank % across), 46.0 + at(rank / across)])
                .collect()
        };
        // Un département, puis un pays : quelques dizaines d'hexagones de large.
        assert_eq!(proposed(&spread(40_000, 1.3)), 7);
        assert_eq!(proposed(&spread(40_000, 9.0)), 5);
        // Peu d'entités : des hexagones plus grands, pour qu'il y ait de quoi compter.
        assert_eq!(proposed(&spread(100, 9.0)), 3);
        // Une seule, très loin, ne change rien.
        let mut places = spread(40_000, 1.3);
        places.push([-60.0, -30.0]);
        assert_eq!(proposed(&places), 7);
        // Sans étendue, ou sans aucune place.
        assert!(SIZES.contains(&proposed(&[PARIS])));
        assert_eq!(proposed(&[]), 0);
    }
}
