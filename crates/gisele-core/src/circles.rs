//! Cercles dont la taille suit une valeur, un par entité, placés sur la carte.
//!
//! De loin, des milliers de cercles s'empilent au même endroit. Ceux qui sont entièrement sous
//! plusieurs autres ne se voient pas, même si tous sont transparents : des listes préparées à
//! l'avance s'en passent. Ce qui est caché ne dépend que d'une chose : la place que prend le plus
//! grand cercle sur la carte, que l'on ait changé de zoom ou de taille.

use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use crate::camera::FixedArea;
use crate::crs::Placer;
use crate::layer::Position;
use crate::pick::share;
use crate::projection::Projection;

/// Taille d'un symbole : une part de la plus grande si elle est positive, des pixels si elle est
/// négative. Zéro : rien à dessiner.
pub type Share = f32;

/// Centres placés d'un coup.
const BATCH: usize = 4096;
/// Cercles par-dessus un autre à partir desquels il ne se voit plus, sauf s'ils sont très pâles.
pub const HIDING: u8 = 8;
/// Cases dans le diamètre du plus grand cercle, pour chercher ce qui est caché. Un cercle qui
/// dépasse des autres de moins d'une demi-case est compté comme caché.
const CELLS: f64 = 16.0;
/// Côté de la grille, au plus.
const MAX_GRID: f64 = 2048.0;
/// Listes préparées en même temps : chacune prend une dizaine de mégaoctets.
const TOGETHER: usize = 8;
/// Rapport entre les tailles de deux listes successives.
const STEP: f64 = std::f64::consts::SQRT_2;
/// Surface cachée à partir de laquelle une liste en vaut la peine, celle du plus grand cercle étant
/// 1. À sa plus grande taille permise, cela fait une vingtaine de millions de pixels.
const WORTH: f64 = 1000.0;

/// Taille en pixels. `largest` : la plus grande.
pub fn pixels(share: Share, largest: f32) -> f32 {
    if share < 0.0 { -share } else { share * largest }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Circle {
    /// Centre, voir [`Projection::to_fixed`].
    pub at: [u32; 2],
    /// Diamètre.
    pub share: Share,
    /// Rang de l'entité.
    pub owner: u32,
}

/// Du premier dessiné au dernier : les petits passent devant les grands.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Circles {
    pub projection: Projection,
    /// Emprise des centres. `None` : il n'y a aucun cercle.
    pub area: Option<FixedArea>,
    pub list: Vec<Circle>,
    /// Les mêmes sans ceux que [`HIDING`] autres cachent, de la plus longue liste à la plus courte.
    pub thinned: Vec<Thinned>,
}

/// Ce qui se voit quand le plus grand cercle a au moins ce diamètre, en unités entières.
#[derive(Debug, Clone, PartialEq)]
pub struct Thinned {
    pub from: f64,
    pub list: Vec<Circle>,
}

impl Circles {
    /// `centers`, `shares` : ceux de toutes les entités de la couche. `kept` : rangs de celles à
    /// montrer, si ce n'est pas toute la couche.
    pub fn new(
        centers: &[Option<Position>],
        shares: &[Share],
        kept: Option<&[u32]>,
        placer: &Placer,
    ) -> Self {
        let seen = |rank: u32| {
            let share = *shares.get(rank as usize)?;
            let center = (*centers.get(rank as usize)?)?;
            (share.abs() > 0.0).then_some((rank, share, center))
        };
        let seen: Vec<_> = match kept {
            Some(kept) => kept.iter().copied().filter_map(seen).collect(),
            None => (0..shares.len() as u32).filter_map(seen).collect(),
        };
        let places: Vec<Position> = seen.iter().map(|(_, _, center)| *center).collect();
        let projection = placer.target();
        // Projeter est le plus long.
        let batches: Vec<_> = places.chunks(BATCH).collect();
        let placed = seen
            .iter()
            .zip(share(&batches, |batch| placer.place(batch)));
        let circles = placed.filter_map(|((owner, share, _), placed)| {
            let placed = placed.filter(|placed| placed.is_visible())?;
            Some(Circle {
                at: projection.to_fixed(placed.world),
                share: *share,
                owner: *owner,
            })
        });
        let mut list: Vec<Circle> = circles.collect();
        // À taille égale, l'ordre du fichier.
        list.sort_by(|a, b| b.share.total_cmp(&a.share));
        let areas = list.iter().map(|circle| FixedArea::point(circle.at));
        let area = areas.reduce(FixedArea::union);
        Self {
            projection,
            thinned: area.map_or_else(Vec::new, |area| thin(&list, area)),
            area,
            list,
        }
    }
}

/// Surface d'un cercle, celle du plus grand étant 1.
fn surface(circle: &Circle) -> f64 {
    f64::from(circle.share.max(0.0)).powi(2)
}

fn thin(list: &[Circle], area: FixedArea) -> Vec<Thinned> {
    if list.iter().map(surface).sum::<f64>() < WORTH {
        return Vec::new();
    }
    let extent = [0, 1].map(|k| f64::from(area.max[k] - area.min[k]));
    let side = extent[0].max(extent[1]).max(1.0);
    // De loin, toute la couche tient sous un cercle ; de près, la grille serait trop grande.
    let sizes = (0..).map(|rank| 8.0 * side / STEP.powi(rank));
    let sizes: Vec<f64> = (sizes.take_while(|size| side / size * CELLS < MAX_GRID)).collect();
    let next = AtomicUsize::new(0);
    let cores = thread::available_parallelism().map_or(1, |cores| cores.get() - 1);
    let work = || {
        let mut own = Vec::new();
        // Les plus grandes grilles d'abord : elles sont les plus longues.
        while let Some((rank, size)) =
            (sizes.iter().enumerate()).nth_back(next.fetch_add(1, Ordering::Relaxed))
        {
            own.push((rank, seen(list, area, *size)));
        }
        own
    };
    let mut kept: Vec<(usize, Vec<bool>)> = thread::scope(|scope| {
        let threads: Vec<_> = (0..cores.clamp(1, TOGETHER))
            .map(|_| scope.spawn(work))
            .collect();
        let kept = threads.into_iter().map(|thread| thread.join());
        kept.flat_map(|kept| kept.expect("un calcul ne s'arrête pas en route"))
            .collect()
    });
    kept.sort_by_key(|(rank, _)| *rank);
    let total = list.iter().map(surface).sum::<f64>();
    let lists = sizes.iter().enumerate().rev().map(|(rank, from)| {
        // Ce qui se voit à cette taille, et à la suivante : la réponse vaut entre les deux.
        let (near, far) = (&kept[rank].1, &kept[rank.saturating_sub(1)].1);
        let shown = (0..list.len()).filter(|place| near[*place] || far[*place]);
        Thinned {
            from: *from,
            list: shown.map(|place| list[place]).collect(),
        }
    });
    // De trop près, il n'y a presque rien de caché.
    let useless = |thinned: &Thinned| {
        let left = thinned.list.iter().map(surface).sum::<f64>();
        total - left < WORTH.max(total / 4.0)
    };
    lists.skip_while(useless).collect()
}

/// Nombre de cercles déjà posés sur chaque case d'une grille.
struct Covered {
    counts: Vec<u8>,
    /// Autour du milieu de chaque case, rayon où tout est déjà caché. Il ne peut que grandir : un
    /// cercle qui y tient n'a pas à être examiné.
    full: Vec<u8>,
    width: usize,
    margin: f64,
    cell: f64,
    origin: [u32; 2],
}

impl Covered {
    /// `size` : diamètre du plus grand cercle, en unités entières.
    fn new(area: FixedArea, size: f64) -> Self {
        let cell = size / CELLS;
        // Ce qui dépasse de l'emprise des centres.
        let margin = CELLS / 2.0 + 3.0;
        let [width, height] = [0, 1].map(|k| {
            let extent = f64::from(area.max[k] - area.min[k]) / cell;
            (extent + 2.0 * margin).ceil() as usize + 1
        });
        Self {
            counts: vec![0; width * height],
            full: vec![0; width * height],
            width,
            margin,
            cell,
            origin: area.min,
        }
    }

    /// Centre et rayon d'un cercle, en cases.
    fn disc(&self, circle: &Circle) -> ([f64; 2], f64) {
        let local = |k: usize| f64::from(circle.at[k] - self.origin[k]) / self.cell + self.margin;
        let radius = f64::from(circle.share.max(0.0)) * CELLS / 2.0;
        ([local(0), local(1)], radius)
    }

    /// Cases dont le milieu est dans un disque, rangée par rangée. Au moins une.
    fn under(&self, [x, y]: [f64; 2], radius: f64) -> impl Iterator<Item = Range<usize>> + use<> {
        // Rangs des cases dont le milieu est entre deux bornes.
        let between = |middle: f64, half: f64| {
            let [start, end] = [middle - half, middle + half].map(|end| (end + 0.5) as usize);
            if start < end {
                start..end
            } else {
                middle as usize..middle as usize + 1
            }
        };
        let width = self.width;
        between(y, radius).map(move |row| {
            let away = row as f64 + 0.5 - y;
            let half = (radius * radius - away * away).max(0.0).sqrt();
            let columns = between(x, half);
            row * width + columns.start..row * width + columns.end
        })
    }

    fn is_full(&self, center: [f64; 2], radius: f64) -> bool {
        self.under(center, radius).all(|cells| {
            let mut counts = self.counts[cells].iter();
            counts.all(|count| *count >= HIDING)
        })
    }

    fn hides(&mut self, circle: &Circle) -> bool {
        let (center, radius) = self.disc(circle);
        let [column, row] = center.map(|at| at as usize);
        let cell = row * self.width + column;
        // Où qu'il soit dans sa case, il tient dans ce disque-là.
        let around = radius + 0.75;
        if f64::from(self.full[cell]) >= around {
            return true;
        }
        let hidden = self.is_full(center, radius);
        // Assez large pour les suivants, qui sont plus grands. Il ne sort pas de la grille.
        let wide = around.ceil().min(self.margin - 1.0);
        if hidden && wide >= around {
            let middle = [column, row].map(|at| at as f64 + 0.5);
            if self.is_full(middle, wide) {
                self.full[cell] = wide as u8;
            }
        }
        hidden
    }

    fn add(&mut self, circle: &Circle) {
        let (center, radius) = self.disc(circle);
        for cells in self.under(center, radius) {
            let counts = self.counts[cells].iter_mut();
            counts.for_each(|count| *count = count.saturating_add(1));
        }
    }
}

/// Pour chaque cercle, vrai s'il se voit quand le plus grand a ce diamètre, en unités entières.
fn seen(list: &[Circle], area: FixedArea, size: f64) -> Vec<bool> {
    let mut covered = Covered::new(area, size);
    let mut kept = vec![true; list.len()];
    // De celui du dessus à celui du dessous.
    for (circle, kept) in list.iter().zip(&mut kept).rev() {
        if circle.share <= 0.0 {
            continue;
        }
        *kept = !covered.hides(circle);
        if *kept {
            covered.add(circle);
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crs::Crs;

    fn owners(circles: &Circles) -> Vec<u32> {
        circles.list.iter().map(|circle| circle.owner).collect()
    }

    #[test]
    fn small_circles_come_last() {
        let placer = Placer::new(Crs::WGS_84, Projection::WebMercator);
        let mut centers = vec![Some([2.0, 46.0]); 6];
        let shares = [0.2, 1.0, 0.0, -6.0, 0.2, f32::NAN];
        let circles = Circles::new(&centers, &shares, None, &placer);
        // Rien pour zéro ; une taille en pixels est au-dessus de tout.
        assert_eq!(owners(&circles), [1, 0, 4, 3]);
        assert_eq!(circles.projection, Projection::WebMercator);
        // Un filtre en retire, sans rien changer aux autres.
        let kept = Circles::new(&centers, &shares, Some(&[0, 3]), &placer);
        assert_eq!(kept.list, [circles.list[1], circles.list[3]]);
        // Sans centre, ou hors de la carte : pas de cercle.
        centers[1] = None;
        centers[0] = Some([2.0, 89.9]);
        let circles = Circles::new(&centers, &shares, None, &placer);
        assert_eq!(owners(&circles), [4, 3]);
        assert_eq!(Circles::new(&[], &[], None, &placer).area, None);
    }

    /// Vrai si le disque est sous au moins quelques autres partout, à une case près.
    fn is_covered(circle: &Circle, above: &[Circle], size: f64) -> bool {
        let near = size / CELLS * 0.75;
        let radius = |circle: &Circle| f64::from(circle.share) * size / 2.0;
        let (center, reach) = (circle.at.map(f64::from), radius(circle) - near);
        (0..200).all(|rank| {
            let (turn, part) = (f64::from(rank) * 2.4, f64::from(rank % 10 + 1) / 10.0);
            let x = center[0] + turn.cos() * part * reach.max(0.0);
            let y = center[1] + turn.sin() * part * reach.max(0.0);
            let covers = |other: &&Circle| {
                let [east, south] = other.at.map(f64::from);
                (x - east).hypot(y - south) <= radius(other) + near
            };
            above.iter().filter(covers).count() >= 5
        })
    }

    #[test]
    fn only_hidden_circles_are_left_out() {
        const MANY: u32 = 20_000;
        let mut state = 7u64;
        let mut random = || {
            state = (state.wrapping_mul(6_364_136_223_846_793_005)).wrapping_add(1);
            (state >> 33) as f64 / f64::from(1u32 << 31)
        };
        let places = (0..MANY).map(|_| Some([2.0 + random(), 46.0 + random() * random()]));
        let centers: Vec<_> = places.collect();
        let mut shares: Vec<f32> = (0..MANY).map(|_| 0.3 + 0.7 * random() as f32).collect();
        shares[10] = -6.0;
        let placer = Placer::new(Crs::WGS_84, Projection::WebMercator);
        let circles = Circles::new(&centers, &shares, None, &placer);
        let lengths: Vec<usize> = circles.thinned.iter().map(|t| t.list.len()).collect();
        assert!(lengths.len() > 5, "{lengths:?}");
        // De loin, il n'en reste presque rien.
        let last = lengths[lengths.len() - 1];
        assert!(
            lengths[0] < circles.list.len() && last < 4000,
            "{lengths:?}"
        );
        for thinned in &circles.thinned {
            // L'ordre reste le même, et une taille fixe se voit toujours.
            assert!(thinned.list.is_sorted_by(|a, b| a.share >= b.share));
            assert_eq!(thinned.list.last().unwrap().owner, 10);
            let mut kept = vec![false; MANY as usize];
            (thinned.list.iter()).for_each(|circle| kept[circle.owner as usize] = true);
            let gone = circles
                .list
                .iter()
                .filter(|circle| !kept[circle.owner as usize]);
            // Tous ceux qui manquent sont cachés, jusqu'à la liste suivante.
            for circle in gone.step_by(997) {
                let above = thinned.list.iter().copied();
                let above = above.filter(|other| other.share > 0.0 && other.share <= circle.share);
                let above: Vec<Circle> = above.collect();
                for size in [1.0, 1.2, STEP] {
                    let hidden = is_covered(circle, &above, size * thinned.from);
                    assert!(hidden, "{circle:?}, {size} fois {}", thinned.from);
                }
            }
        }
    }

    #[test]
    fn a_large_circle_shows_around_a_crowd_of_small_ones() {
        // À moins d'un centième de degré du sien.
        let around = (0..5000).map(|rank| {
            let (turn, away) = (f64::from(rank) * 2.4, f64::from(rank % 50) / 5000.0);
            Some([2.0 + away * turn.cos(), 46.0 + away * turn.sin()])
        });
        let centers: Vec<_> = around.chain([Some([2.0, 46.0])]).collect();
        let mut shares = vec![0.5; 5000];
        shares.push(1.0);
        let placer = Placer::new(Crs::WGS_84, Projection::WebMercator);
        let circles = Circles::new(&centers, &shares, None, &placer);
        // De loin, aucun ne va jusqu'à son bord.
        let far = 4.2 * 32f64.exp2() / 36_000.0;
        let lists = circles.thinned.iter().filter(|thinned| thinned.from > far);
        assert!(lists.clone().count() > 2);
        for thinned in lists {
            assert_eq!(thinned.list[0].owner, 5000, "{}", thinned.from);
        }
    }

    #[test]
    fn ordinary_values_keep_every_circle() {
        let centers = vec![Some([2.0, 46.0]); 5000];
        let shares: Vec<f32> = (1..=5000).map(|rank| 1.0 / rank as f32).collect();
        let placer = Placer::new(Crs::WGS_84, Projection::WebMercator);
        assert_eq!(Circles::new(&centers, &shares, None, &placer).thinned, []);
    }

    #[test]
    fn a_share_is_a_part_of_the_largest_or_a_size() {
        assert_eq!(pixels(0.5, 60.0), 30.0);
        assert_eq!(pixels(-6.0, 60.0), 6.0);
    }
}
