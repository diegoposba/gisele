//! Densité des points d'une couche : chacun s'étale en une tache ronde, et les taches s'ajoutent.
//!
//! Des centaines de milliers de grandes taches demanderaient trop de travail. Les points très
//! proches, au regard du rayon, sont donc réunis en un seul, à leur centre : des listes sont
//! préparées à l'avance, de plus en plus courtes. L'endroit le plus dense de toute la couche, qui
//! prend la couleur la plus forte, est lui aussi cherché à l'avance pour tous les rayons.

use std::ops::Range;
use std::{array, iter};

use crate::camera::FixedArea;
use crate::crs::Placer;
use crate::layer::Position;
use crate::pick::share;
use crate::projection::Projection;

/// Points placés d'un coup.
const BATCH: usize = 4096;
/// Côté des plus petites cases, en puissance de deux d'unités entières : moins de vingt centimètres.
const FINEST: u32 = 4;
/// Cases dans le rayon d'une tache, au moins. La suite en a le double, au plus.
const CELLS: f64 = 3.0;
/// Rayons étudiés entre une taille de case et la suivante.
const STEPS: usize = 2;
/// Une liste n'est gardée que si elle a au plus cette part des points de la précédente.
const WORTH: f64 = 0.7;
/// Points d'un même morceau de liste, que l'on dessine ou non.
const CHUNK: usize = 1024;
/// Rangées de cases étudiées d'un coup.
const ROWS: usize = 32;
/// Des rangées voisines sont confiées à autant de cœurs différents.
const SPREAD: usize = 16;

/// Ce que vaut une tache à cette distance de son centre, au carré, son rayon étant 1. La même
/// formule que dans heat.wgsl.
fn spread(square: f64) -> f64 {
    (1.0 - square).max(0.0).powi(2)
}

/// Un point, ou plusieurs réunis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    /// Voir [`Projection::to_fixed`].
    pub at: [u32; 2],
    /// Part du point qui compte le plus.
    pub weight: f32,
}

/// Points réunis par cases d'une même taille.
#[derive(Debug, Clone, PartialEq)]
pub struct Level {
    /// Côté des cases, en puissance de deux d'unités entières.
    pub cell: u32,
    pub spots: Vec<Spot>,
    /// Morceaux de la liste, avec leur emprise.
    pub chunks: Vec<(Range<u32>, FixedArea)>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Density {
    pub projection: Projection,
    /// Le rayon des taches est en mètres : il change de taille sur la carte avec la latitude.
    pub metric: bool,
    /// Emprise des points. `None` : aucun ne compte.
    pub area: Option<FixedArea>,
    /// Des plus petites cases aux plus grandes.
    pub levels: Vec<Level>,
    /// Densité la plus forte, pour des rayons de plus en plus grands.
    peaks: Vec<f64>,
}

/// Case occupée d'une grille.
#[derive(Debug, Clone, Copy)]
struct Cell {
    row: u32,
    column: u32,
    /// Centre de ses points, depuis le coin de l'emprise.
    at: [f64; 2],
    weight: f64,
}

impl Cell {
    fn place(&self) -> (u32, u32) {
        (self.row, self.column)
    }

    fn join(&mut self, other: &Self) {
        let weight = self.weight + other.weight;
        let part = other.weight / weight;
        self.at = [0, 1].map(|k| self.at[k] + (other.at[k] - self.at[k]) * part);
        self.weight = weight;
    }
}

/// Une seule case à chaque endroit. Celles d'un même endroit se suivent.
fn joined(cells: impl IntoIterator<Item = Cell>) -> Vec<Cell> {
    let mut joined: Vec<Cell> = Vec::new();
    for cell in cells {
        match joined.last_mut() {
            Some(last) if last.place() == cell.place() => last.join(&cell),
            _ => joined.push(cell),
        }
    }
    joined
}

/// Les mêmes points, dans des cases deux fois plus grandes.
fn halved(cells: &[Cell]) -> Vec<Cell> {
    let rows = cells.chunk_by(|a, b| a.row / 2 == b.row / 2);
    joined(rows.flat_map(|rows| {
        // Chaque rangée est déjà dans l'ordre : il suffit de suivre les deux ensemble.
        let (upper, lower) = rows.split_at(rows.partition_point(|cell| cell.row % 2 == 0));
        let (mut upper, mut lower) = (upper.iter().peekable(), lower.iter().peekable());
        iter::from_fn(move || {
            let first = match (upper.peek(), lower.peek()) {
                (Some(a), Some(b)) => a.column / 2 <= b.column / 2,
                (a, _) => a.is_some(),
            };
            let cell = if first { upper.next() } else { lower.next() }?;
            Some(Cell {
                row: cell.row / 2,
                column: cell.column / 2,
                ..*cell
            })
        })
    }))
}

/// Densité la plus forte aux centres des cases occupées. `size` : leur côté, voir [`Level::cell`].
/// `reach` : plus petit rayon étudié, en unités entières, selon la distance au nord de l'emprise.
fn densest(cells: &[Cell], size: u32, reach: impl Fn(f64) -> [f64; 2] + Sync) -> [f64; STEPS] {
    // Tous les rayons ensemble : trouver les voisins est le plus long.
    let growths: [f64; STEPS] = array::from_fn(growth);
    let rows: Vec<&[Cell]> = cells.chunk_by(|a, b| a.row == b.row).collect();
    let mut batches: Vec<_> = (0..rows.len()).step_by(ROWS).collect();
    // Une ville demande plus de travail que la campagne : aucun cœur ne doit l'avoir entière.
    batches.sort_by_key(|first| first / ROWS % SPREAD);
    let most = |first: &usize| {
        let mut most = [0.0; STEPS];
        for own in &rows[*first..rows.len().min(first + ROWS)] {
            let row = own[0].row;
            // Dans une même rangée, la latitude ne change pas assez pour que le rayon change.
            let [wide, high] = reach(own[0].at[1]);
            let [far, tall] = [wide, high].map(|reach| reach * growths[STEPS - 1]);
            let around = (tall / f64::from(size).exp2()).ceil() as u32;
            let start = rows.partition_point(|other| other[0].row < row.saturating_sub(around));
            let near = rows[start..].iter().copied();
            let near = near.take_while(|other| other[0].row <= row.saturating_add(around));
            let mut near: Vec<&[Cell]> = near.collect();
            for cell in *own {
                let [x, y] = cell.at;
                let mut sums = [0.0; STEPS];
                for row in &mut near {
                    let west = row.iter().take_while(|other| other.at[0] < x - far);
                    *row = &row[west.count()..];
                    for other in row.iter().take_while(|other| other.at[0] <= x + far) {
                        let across = (other.at[0] - x) / wide;
                        let along = (other.at[1] - y) / high;
                        let square = across * across + along * along;
                        for (sum, growth) in sums.iter_mut().zip(growths) {
                            *sum += other.weight * spread(square / (growth * growth));
                        }
                    }
                }
                most = strongest(most, sums);
            }
        }
        vec![most]
    };
    share(&batches, most)
        .into_iter()
        .fold([0.0; STEPS], strongest)
}

fn strongest(a: [f64; STEPS], b: [f64; STEPS]) -> [f64; STEPS] {
    array::from_fn(|step| a[step].max(b[step]))
}

/// Rang d'une case sur une courbe qui garde proches les cases voisines.
fn curve(column: u32, row: u32) -> u64 {
    let spaced = |value: u32| {
        let mut bits = u64::from(value);
        for (shift, mask) in [
            (16, 0x0000_ffff_0000_ffff),
            (8, 0x00ff_00ff_00ff_00ff),
            (4, 0x0f0f_0f0f_0f0f_0f0f),
            (2, 0x3333_3333_3333_3333),
            (1, 0x5555_5555_5555_5555),
        ] {
            bits = (bits | bits << shift) & mask;
        }
        bits
    };
    spaced(column) | spaced(row) << 1
}

impl Level {
    fn new(cell: u32, cells: &[Cell], origin: [u32; 2]) -> Self {
        let mut order: Vec<(u64, Spot)> = cells
            .iter()
            .map(|cell| {
                let at = [0, 1].map(|k| origin[k].saturating_add(cell.at[k].round() as u32));
                let weight = cell.weight as f32;
                (curve(cell.column, cell.row), Spot { at, weight })
            })
            .collect();
        order.sort_unstable_by_key(|(place, _)| *place);
        let spots: Vec<Spot> = order.into_iter().map(|(_, spot)| spot).collect();
        let chunks = spots.chunks(CHUNK).enumerate().filter_map(|(rank, chunk)| {
            let areas = chunk.iter().map(|spot| FixedArea::point(spot.at));
            let start = (rank * CHUNK) as u32;
            Some((
                start..start + chunk.len() as u32,
                areas.reduce(FixedArea::union)?,
            ))
        });
        Self {
            cell,
            chunks: chunks.collect(),
            spots,
        }
    }
}

impl Density {
    /// `points` : ce que compte chacun. Ceux qui ne comptent pour rien, ou pour moins que rien,
    /// sont ignorés.
    pub fn new(points: &[(Position, f64)], metric: bool, placer: &Placer) -> Self {
        let projection = placer.target();
        let batches: Vec<_> = points.chunks(BATCH).collect();
        let placed: Vec<([u32; 2], f64)> = share(&batches, |batch| {
            let (places, weights): (Vec<Position>, Vec<f64>) = (batch.iter().copied())
                .filter(|(_, weight)| *weight > 0.0 && weight.is_finite())
                .unzip();
            let placed = placer.place(&places).into_iter().zip(weights);
            placed
                .filter_map(|(placed, weight)| {
                    let placed = placed.filter(|placed| placed.is_visible())?;
                    Some((projection.to_fixed(placed.world), weight))
                })
                .collect()
        });
        let mut density = Self {
            projection,
            metric,
            ..Default::default()
        };
        let areas = placed.iter().map(|(at, _)| FixedArea::point(*at));
        let Some(area) = areas.reduce(FixedArea::union) else {
            return density;
        };
        density.area = Some(area);
        // Des valeurs immenses ou minuscules ne tiendraient pas sur la carte graphique.
        let most = placed.iter().map(|(_, weight)| *weight).fold(0.0, f64::max);
        let mut cells: Vec<Cell> = placed
            .into_iter()
            .map(|(at, weight)| {
                let from = [0, 1].map(|k| at[k] - area.min[k]);
                Cell {
                    row: from[1] >> FINEST,
                    column: from[0] >> FINEST,
                    at: from.map(f64::from),
                    weight: weight / most,
                }
            })
            .collect();
        cells.sort_unstable_by_key(Cell::place);
        cells = joined(cells);
        for size in FINEST.. {
            let kept = density.levels.last().map(|level| level.spots.len());
            if kept.is_none_or(|kept| cells.len() as f64 <= kept as f64 * WORTH) {
                density.levels.push(Level::new(size, &cells, area.min));
            }
            let radius = CELLS * f64::from(size).exp2();
            density.peaks.extend(densest(&cells, size, |south| {
                let stretch = density.stretch(f64::from(area.min[1]) + south);
                stretch.map(|stretch| stretch * radius)
            }));
            if cells.len() == 1 {
                break;
            }
            cells = halved(&cells);
        }
        density
    }

    /// Agrandissement d'une tache à cette distance du nord de la carte, d'ouest en est puis du
    /// nord au sud. La même formule que dans heat.wgsl.
    fn stretch(&self, south: f64) -> [f64; 2] {
        if self.metric {
            self.projection.stretch_at(south)
        } else {
            [1.0; 2]
        }
    }

    /// Rayon de la plus grande tache de cette emprise. `radius` : là où elles sont les plus petites.
    pub fn widest(&self, radius: f64, area: FixedArea) -> f64 {
        let ends = [area.min, area.max].map(|[_, south]| self.stretch(f64::from(south)));
        radius * ends.as_flattened().iter().copied().fold(1.0, f64::max)
    }

    /// Densité la plus forte de toute la couche, avec des taches de ce rayon, en unités entières.
    pub fn peak(&self, wanted: f64) -> f64 {
        let Some(last) = self.peaks.len().checked_sub(1) else {
            return 0.0;
        };
        let smallest = CELLS * f64::from(FINEST).exp2();
        let place = (wanted / smallest).log2() * STEPS as f64;
        let place = place.clamp(0.0, last as f64);
        let (before, after) = (place.floor() as usize, place.ceil() as usize);
        // Entre deux rayons, elle suit une puissance du rayon.
        let [before, after] = [before, after].map(|rank| self.peaks[rank].ln());
        (before + (after - before) * place.fract()).exp()
    }

    /// Liste la plus courte qui suffit pour des taches de ce rayon, en unités entières.
    pub fn level(&self, radius: f64) -> Option<&Level> {
        let size = (radius / CELLS).log2();
        let fits = |level: &&Level| f64::from(level.cell) <= size;
        (self.levels.iter().rev().find(fits)).or(self.levels.first())
    }
}

/// Rayon étudié à cette étape, le plus petit pour cette taille de case étant 1.
fn growth(step: usize) -> f64 {
    (step as f64 / STEPS as f64).exp2()
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use super::*;
    use crate::crs::Crs;

    fn density(points: &[(Position, f64)], metric: bool) -> Density {
        let placer = Placer::new(Crs::WGS_84, Projection::WebMercator);
        Density::new(points, metric, &placer)
    }

    /// Points tirés au sort, serrés autour de quelques villes.
    fn towns(count: usize) -> Vec<(Position, f64)> {
        let mut seed = 1u64;
        let mut next = move || {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as f64 / (1u64 << 31) as f64
        };
        let point = |rank: usize| {
            let town = [
                2.0 + (rank % 7) as f64 * 0.1,
                46.0 + (rank % 3) as f64 * 0.1,
            ];
            let (turn, far) = (next() * TAU, next().powi(2) * 0.05);
            let at = [town[0] + turn.cos() * far, town[1] + turn.sin() * far];
            (at, 1.0 + (rank % 5) as f64)
        };
        (0..count).map(point).collect()
    }

    fn total(level: &Level) -> f64 {
        level.spots.iter().map(|spot| f64::from(spot.weight)).sum()
    }

    #[test]
    fn lists_get_shorter_and_lose_nothing() {
        let density = density(&towns(3000), false);
        let levels = &density.levels;
        assert_eq!(levels[0].cell, FINEST);
        assert!(levels[0].spots.len() > 2900 && levels.last().unwrap().spots.len() < 5);
        for pair in levels.windows(2) {
            assert!(pair[1].spots.len() as f64 <= pair[0].spots.len() as f64 * WORTH);
            assert!((total(&pair[1]) / total(&pair[0]) - 1.0).abs() < 1e-4);
        }
        // Les morceaux se suivent, et contiennent bien leurs points.
        for level in levels {
            let mut next = 0;
            for (range, area) in &level.chunks {
                assert_eq!(range.start, next);
                next = range.end;
                let own = &level.spots[range.start as usize..range.end as usize];
                assert!(
                    own.iter()
                        .all(|spot| area.overlaps(FixedArea::point(spot.at)))
                );
            }
            assert_eq!(next as usize, level.spots.len());
        }
        // Un petit rayon demande les plus petites cases, un très grand les plus grandes.
        assert_eq!(density.level(1.0), levels.first());
        assert_eq!(density.level(1e10), levels.last());
        for radius in [1e3, 1e5, 1e6] {
            let level = density.level(radius).unwrap();
            assert!(f64::from(level.cell).exp2() * CELLS <= radius);
        }
    }

    /// Le calcul le plus simple : chaque point contre tous les autres.
    fn slow_peak(density: &Density, radius: f64) -> f64 {
        let spots = &density.levels[0].spots;
        let at = |spot: &Spot| spot.at.map(f64::from);
        let around = |own: &Spot| {
            let ([x, y], [wide, high]) = (at(own), density.stretch(at(own)[1]));
            let parts = spots.iter().map(|other| {
                let [across, along] = [at(other)[0] - x, at(other)[1] - y];
                let square = (across / wide).powi(2) + (along / high).powi(2);
                f64::from(other.weight) * spread(square / radius / radius)
            });
            parts.sum::<f64>()
        };
        spots.iter().map(around).fold(0.0, f64::max)
    }

    #[test]
    fn the_peak_is_the_densest_place_of_the_layer() {
        for metric in [false, true] {
            let density = density(&towns(1500), metric);
            for radius in [90.0, 2e3, 1.3e4, 9e4, 7e5, 5e6] {
                let (found, expected) = (density.peak(radius), slow_peak(&density, radius));
                assert!(
                    (found / expected - 1.0).abs() < 0.05,
                    "rayon {radius} : {found} au lieu de {expected}"
                );
            }
        }
    }

    #[test]
    fn a_radius_in_meters_grows_away_from_the_equator() {
        let two = |lat: f64| [([10.0, lat], 1.0), ([10.0, lat + 0.001], 1.0)];
        let meter = Projection::WebMercator.fixed_per_meter();
        // Deux points à 111 mètres l'un de l'autre, vus avec un rayon de 150 mètres.
        let expected = 1.0 + spread((111.2f64 / 150.0).powi(2));
        for lat in [0.0, 45.0, 70.0] {
            let found = density(&two(lat), true).peak(150.0 * meter);
            assert!((found - expected).abs() < 0.03, "{lat}° : {found}");
        }
        assert!(density(&two(70.0), false).peak(150.0 * meter) < 1.01);
        // Un degré garde la même hauteur partout en EPSG:4326, mais pas la même largeur.
        let [wide, high] = Projection::Wgs84.stretch_at(32f64.exp2() / 3.0);
        assert!((wide - 2.0).abs() < 1e-9 && high == 1.0);
        let meter = Projection::Lambert93.fixed_per_meter();
        let [a, b] = [700_000.0, 701_000.0].map(|x| {
            Projection::Lambert93.to_fixed(crate::projection::lambert_to_world([x, 6.6e6]))
        });
        assert!((f64::from(b[0] - a[0]) / meter - 1000.0).abs() < 0.1);
    }

    #[test]
    fn what_does_not_count_is_left_out() {
        let at = [2.0, 46.0];
        let odd = [0.0, -3.0, f64::NAN, f64::INFINITY].map(|weight| (at, weight));
        assert_eq!(density(&odd, false).area, None);
        assert_eq!(density(&[], false).peak(100.0), 0.0);
        assert_eq!(density(&[], false).level(100.0), None);
        // Hors de la carte.
        assert_eq!(density(&[([2.0, 89.9], 1.0)], false).area, None);
        // Un point seul : c'est lui, le plus dense, quel que soit le rayon.
        let alone = density(&[(at, 1e300), (at, -1.0)], false);
        assert_eq!([1.0, 1e4, 1e12].map(|radius| alone.peak(radius)), [1.0; 3]);
        // Au même endroit, ils s'ajoutent.
        let both = density(&[(at, 1e300), (at, 5e299)], false);
        assert_eq!(both.levels[0].spots[0].weight, 1.5);
    }
}
