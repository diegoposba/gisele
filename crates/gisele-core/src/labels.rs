//! Étiquettes : leur aspect, et les lieux où les poser.

use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use crate::center::Seat;
use crate::crs::Placer;
use crate::layer::{Position, Shape, VectorData};
use crate::pick::share;
use crate::projection::Projection;

/// Bornes des réglages, en pixels logiques. Les mêmes que dans `ui/src/labels.ts`.
const SIZE: RangeInclusive<f32> = 6.0..=72.0;
const HALO: RangeInclusive<f32> = 0.0..=5.0;

/// Entités placées d'un coup.
const BATCH: usize = 4096;

/// Style d'une police : une de ses variantes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Face {
    /// De 100, très fin, à 900, très gras.
    pub weight: u16,
    #[serde(default)]
    pub italic: bool,
    /// De 1, très étroit, à 9, très large.
    #[serde(default = "usual_width")]
    pub width: u16,
}

fn usual_width() -> u16 {
    5
}

/// Où se met le texte par rapport à son point.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    /// Là où il y a de la place : à droite, sinon à gauche, au-dessus ou en dessous.
    #[default]
    Free,
    Right,
    Left,
    Above,
    Below,
    /// Sur le point.
    Over,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LabelStyle {
    /// Nom de la police.
    pub font: String,
    #[serde(flatten)]
    pub face: Face,
    /// Hauteur des lettres.
    pub size: f32,
    pub color: [u8; 3],
    /// Contour des lettres.
    pub halo: [u8; 3],
    #[serde(rename = "haloWidth")]
    pub halo_width: f32,
    /// Pour les points.
    #[serde(default)]
    pub side: Side,
    /// Pour les polygones : seulement si le texte y tient en entier.
    #[serde(default)]
    pub fits: bool,
}

impl LabelStyle {
    /// Le même, avec des réglages dans leurs bornes.
    pub fn settled(mut self) -> Self {
        let within = |value: f32, range: RangeInclusive<f32>| {
            let kept = value.clamp(*range.start(), *range.end());
            if kept.is_nan() { *range.start() } else { kept }
        };
        self.size = within(self.size, SIZE);
        self.halo_width = within(self.halo_width, HALO);
        self.face.weight = self.face.weight.clamp(1, 1000);
        self.face.width = self.face.width.clamp(1, 9);
        self
    }
}

/// Lieu à nommer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    /// Voir [`Projection::to_fixed`].
    pub at: [u32; 2],
    /// Rang de l'entité.
    pub owner: u32,
    /// Côté du carré de même surface, en unités entières. Zéro : c'est un point.
    pub side: f32,
}

/// Lieux à nommer d'une couche, les plus importants d'abord.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Anchors {
    pub projection: Projection,
    pub list: Vec<Anchor>,
}

impl Anchors {
    /// `seats` : place de chaque entité de la couche. `kept` : rangs de celles à montrer, si ce n'est
    /// pas toute la couche. `named` : l'entité a un texte à écrire.
    pub fn new(
        seats: &[Option<Seat>],
        kept: Option<&[u32]>,
        named: impl Fn(u32) -> bool,
        placer: &Placer,
    ) -> Self {
        let seen = |rank: u32| {
            let seat = (*seats.get(rank as usize)?)?;
            named(rank).then_some((rank, seat))
        };
        let seen: Vec<(u32, Seat)> = match kept {
            Some(kept) => kept.iter().copied().filter_map(seen).collect(),
            None => (0..seats.len() as u32).filter_map(seen).collect(),
        };
        let projection = placer.target();
        // Un second lieu, à un côté du premier, donne sa taille sur la carte.
        let places = |(_, Seat { at, side }): &(u32, Seat)| [*at, [at[0] + side, at[1]]];
        let batches: Vec<_> = seen.chunks(BATCH).collect();
        let placed = share(&batches, |batch| {
            let places: Vec<Position> = batch.iter().flat_map(places).collect();
            let placed = placer.place(&places);
            let pairs = placed.as_chunks::<2>().0.iter();
            pairs
                .map(|[at, next]| {
                    let at = at.filter(|at| at.is_visible())?.world;
                    let next = next.map_or(at, |next| next.world);
                    let side = (next[0] - at[0]).hypot(next[1] - at[1]);
                    Some((at, side))
                })
                .collect()
        });
        let unit = projection.fixed_per_world();
        let anchors = seen.iter().zip(placed).filter_map(|((owner, _), placed)| {
            let (at, side) = placed?;
            Some(Anchor {
                at: projection.to_fixed(at),
                owner: *owner,
                side: (side * unit) as f32,
            })
        });
        let mut list: Vec<Anchor> = anchors.collect();
        // Les plus grands polygones d'abord ; les points gardent l'ordre du fichier.
        list.sort_by(|a, b| b.side.total_cmp(&a.side));
        Self { projection, list }
    }
}

/// Polygones d'une entité, dans le monde de la carte.
pub fn outline(data: &VectorData, owner: u32, placer: &Placer) -> Vec<Vec<[f64; 2]>> {
    let polygons = data.parts(Shape::Polygons, owner as usize);
    let rings = data.polygons[polygons].iter().flatten();
    rings
        .map(|ring| {
            let placed = placer.place(ring).into_iter().flatten();
            placed.map(|placed| placed.world).collect()
        })
        .collect()
}

/// Vrai si un cadre (gauche, haut, droite, bas) est tout entier dans des polygones, dont voici les
/// anneaux.
pub fn holds(rings: &[Vec<[f64; 2]>], [left, top, right, bottom]: [f64; 4]) -> bool {
    let middle = [(left + right) / 2.0, (top + bottom) / 2.0];
    let mut inside = false;
    for ring in rings {
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            if crosses(*a, *b, [left, top, right, bottom]) {
                return false;
            }
            if (a[1] > middle[1]) != (b[1] > middle[1]) {
                let along = (middle[1] - a[1]) / (b[1] - a[1]);
                inside ^= middle[0] < a[0] + along * (b[0] - a[0]);
            }
        }
    }
    inside
}

/// Vrai si un trait passe dans un cadre.
fn crosses(a: [f64; 2], b: [f64; 2], [left, top, right, bottom]: [f64; 4]) -> bool {
    let (mut from, mut to) = (0.0f64, 1.0f64);
    for (k, low, high) in [(0, left, right), (1, top, bottom)] {
        let along = b[k] - a[k];
        if along == 0.0 {
            if a[k] < low || a[k] > high {
                return false;
            }
            continue;
        }
        let ends = [(low - a[k]) / along, (high - a[k]) / along];
        from = from.max(ends[0].min(ends[1]));
        to = to.min(ends[0].max(ends[1]));
    }
    from <= to
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::center::seats;
    use crate::crs::Crs;

    fn square([x, y]: Position, side: f64) -> Vec<Vec<Position>> {
        vec![vec![
            [x, y],
            [x + side, y],
            [x + side, y + side],
            [x, y + side],
        ]]
    }

    #[test]
    fn the_largest_polygons_are_named_first() {
        let mut data = VectorData::default();
        for (at, side) in [([2.0, 46.0], 0.1), ([3.0, 46.0], 0.4), ([4.0, 46.0], 0.2)] {
            data.polygons.push(square(at, side));
            data.close_feature();
        }
        data.close_feature();
        let placer = Placer::new(Crs::WGS_84, Projection::default());
        let seats = seats(&data, Crs::WGS_84);
        assert_eq!(seats[3], None);
        let owners = |anchors: &Anchors| anchors.list.iter().map(|s| s.owner).collect::<Vec<_>>();
        let anchors = Anchors::new(&seats, None, |_| true, &placer);
        assert_eq!(owners(&anchors), [1, 2, 0]);
        // Son côté sur la carte, d'est en ouest : 0,4 degré de longitude.
        let side = f64::from(anchors.list[0].side) / 32f64.exp2() * 360.0;
        assert!((side - 0.4).abs() < 1e-6, "{side}");
        // Ni une entité filtrée, ni une entité sans texte.
        let kept = Anchors::new(&seats, Some(&[0, 1]), |rank| rank != 1, &placer);
        assert_eq!(owners(&kept), [0]);
    }

    #[test]
    fn a_frame_fits_when_no_edge_goes_through_it() {
        let ring = |[x, y]: Position, side: f64| square([x, y], side).remove(0);
        let field = vec![ring([0.0, 0.0], 100.0)];
        assert!(holds(&field, [10.0, 10.0, 90.0, 30.0]));
        assert!(!holds(&field, [-10.0, 10.0, 90.0, 30.0]));
        assert!(!holds(&field, [110.0, 10.0, 190.0, 30.0]));
        // Un trou, même plus petit que le cadre.
        let holed = vec![ring([0.0, 0.0], 100.0), ring([45.0, 15.0], 4.0)];
        assert!(!holds(&holed, [10.0, 10.0, 90.0, 30.0]));
        assert!(holds(&holed, [10.0, 40.0, 90.0, 60.0]));
    }

    #[test]
    fn settings_stay_within_bounds() {
        let style = LabelStyle {
            font: "Une police".into(),
            face: Face {
                weight: 0,
                italic: false,
                width: 40,
            },
            size: f32::NAN,
            color: [0; 3],
            halo: [255; 3],
            halo_width: 90.0,
            side: Side::Free,
            fits: false,
        };
        let settled = style.settled();
        assert_eq!((settled.size, settled.halo_width), (6.0, 5.0));
        assert_eq!((settled.face.weight, settled.face.width), (1, 9));
    }
}
