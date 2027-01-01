//! Étiquettes : leur aspect, et les lieux où les poser.

use std::cmp::Reverse;
use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use crate::camera::MAX_ZOOM;
use crate::center::Seat;
use crate::crs::Placer;
use crate::layer::{Position, Shape, VectorData};
use crate::pick::share;
use crate::projection::Projection;
use crate::strands::{Measure, Strands};

/// Bornes des réglages, en pixels logiques. Les mêmes que dans `ui/src/labels.ts`.
const SIZE: RangeInclusive<f32> = 6.0..=72.0;
const HALO: RangeInclusive<f32> = 0.0..=5.0;
const ZOOM: RangeInclusive<f32> = 0.0..=MAX_ZOOM as f32;
/// L'interface écrit le zoom avec une décimale : à un demi-dixième près, c'est le même.
const ZOOM_STEP: f64 = 0.05;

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
    /// Pour les lignes : dessus, au-dessus ou en dessous.
    #[serde(rename = "lineSide", default = "on_the_line")]
    pub line_side: Side,
    /// Le texte suit la courbe de la ligne, au lieu de rester droit.
    #[serde(default = "yes")]
    pub curved: bool,
    /// Il se répète le long de la ligne.
    #[serde(default)]
    pub repeated: bool,
    /// Zooms auxquels le texte se montre, bornes comprises.
    #[serde(default = "every_zoom")]
    pub zooms: [f32; 2],
}

fn on_the_line() -> Side {
    Side::Over
}

fn yes() -> bool {
    true
}

fn every_zoom() -> [f32; 2] {
    [*ZOOM.start(), *ZOOM.end()]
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
        if !matches!(self.line_side, Side::Above | Side::Below) {
            self.line_side = Side::Over;
        }
        let [from, to] = self.zooms.map(|zoom| within(zoom, ZOOM));
        self.zooms = [from, to.max(from)];
        self
    }

    /// Vrai si le texte se montre à ce zoom.
    pub fn shows_at(&self, zoom: f64) -> bool {
        let [from, to] = self.zooms.map(f64::from);
        (from - ZOOM_STEP..=to + ZOOM_STEP).contains(&zoom)
    }
}

/// Lieu à nommer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    /// Voir [`Projection::to_fixed`].
    pub at: [u32; 2],
    /// Rang de l'entité.
    pub owner: u32,
    /// Côté du carré de même surface, ou longueur de la ligne, en unités entières. Zéro : c'est un
    /// point.
    pub size: f32,
    /// Rang de la ligne dans [`Anchors::strands`].
    pub strand: Option<u32>,
}

/// Lieux à nommer d'une couche, les plus importants d'abord.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Anchors {
    pub projection: Projection,
    pub list: Vec<Anchor>,
    pub strands: Strands,
}

/// Entités à nommer.
pub struct Choice<'a> {
    /// Rangs de celles à montrer, si ce n'est pas toute la couche.
    pub kept: Option<&'a [u32]>,
    /// Rang du texte d'une entité, le même pour deux textes pareils. `None` : elle n'en a pas.
    pub text: &'a dyn Fn(u32) -> Option<u32>,
    /// Son importance : les plus petits nombres passent d'abord.
    pub order: &'a dyn Fn(u32) -> u32,
}

impl Choice<'_> {
    /// Toute la couche, sans ordre particulier, chaque entité avec son propre texte.
    pub const ALL: Choice<'static> = Choice {
        kept: None,
        text: &|owner| Some(owner),
        order: &|_| 0,
    };
}

impl Anchors {
    /// `seats` : place de chaque entité de la couche. Une entité sans place est peut-être une ligne.
    pub fn new(
        data: &VectorData,
        seats: &[Option<Seat>],
        choice: &Choice,
        placer: &Placer,
    ) -> Self {
        let Choice { kept, text, order } = *choice;
        let seen = |rank: u32| {
            let seat = (*seats.get(rank as usize)?)?;
            text(rank).map(|_| (rank, seat))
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
                size: (side * unit) as f32,
                strand: None,
            })
        });
        let mut list: Vec<Anchor> = anchors.collect();
        let (strands, lines) = lines(data, seats, choice, placer);
        list.extend(lines);
        // Les plus grands polygones et les plus longues lignes d'abord ; les points gardent l'ordre
        // du fichier.
        list.sort_by_cached_key(|anchor| (order(anchor.owner), Reverse(anchor.size.to_bits())));
        Self {
            projection,
            list,
            strands,
        }
    }
}

/// Lignes des entités qui n'ont pas d'autre place.
fn lines(
    data: &VectorData,
    seats: &[Option<Seat>],
    Choice { kept, text, order }: &Choice,
    placer: &Placer,
) -> (Strands, Vec<Anchor>) {
    let owner = |line: usize| data.owner(Shape::Lines, line).map(|owner| owner as u32);
    let own = |line: usize| {
        let owner = owner(line)?;
        let seated = seats.get(owner as usize).is_some_and(Option::is_some);
        text(owner)
            .filter(|_| !seated)
            .map(|text| (line as u32, text))
    };
    let named: Vec<(u32, u32)> = match kept {
        Some(kept) => {
            let lines = kept
                .iter()
                .map(|owner| data.parts(Shape::Lines, *owner as usize));
            lines.flatten().filter_map(own).collect()
        }
        None => (0..data.lines.len()).filter_map(own).collect(),
    };
    let (strands, measures) = Strands::new(data, &named, placer);
    let anchors = (0..)
        .zip(measures)
        .filter_map(|(rank, Measure { middle, length })| {
            let owners = strands.lines(rank).filter_map(|line| owner(line as usize));
            Some(Anchor {
                at: middle,
                // La plus importante de celles qu'elle réunit.
                owner: owners.min_by_key(|owner| (order(*owner), *owner))?,
                size: length as f32,
                strand: Some(rank),
            })
        });
    let anchors = anchors.collect();
    (strands, anchors)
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
        let anchors = Anchors::new(&data, &seats, &Choice::ALL, &placer);
        assert_eq!(owners(&anchors), [1, 2, 0]);
        // Son côté sur la carte, d'est en ouest : 0,4 degré de longitude.
        let side = f64::from(anchors.list[0].size) / 32f64.exp2() * 360.0;
        assert!((side - 0.4).abs() < 1e-6, "{side}");
        // Ni une entité filtrée, ni une entité sans texte.
        let choice = Choice {
            kept: Some(&[0, 1]),
            text: &|rank| (rank != 1).then_some(rank),
            ..Choice::ALL
        };
        let kept = Anchors::new(&data, &seats, &choice, &placer);
        assert_eq!(owners(&kept), [0]);
        // Un ordre choisi passe avant la taille.
        let choice = Choice {
            order: &|rank| u32::from(rank == 1),
            ..Choice::ALL
        };
        let ordered = Anchors::new(&data, &seats, &choice, &placer);
        assert_eq!(owners(&ordered), [2, 0, 1]);
    }

    #[test]
    fn a_line_is_named_once_for_all_its_pieces() {
        let mut data = VectorData::default();
        for [from, to] in [[0.0, 1.0], [5.0, 9.0], [1.0, 3.0]] {
            data.lines.push(vec![[from, 46.0], [to, 46.0]]);
            data.close_feature();
        }
        let placer = Placer::new(Crs::WGS_84, Projection::default());
        let seats = seats(&data, Crs::WGS_84);
        let same = Choice {
            text: &|_| Some(0),
            order: &|rank| 3 - rank,
            ..Choice::ALL
        };
        let found = |choice: &Choice| {
            let anchors = Anchors::new(&data, &seats, choice, &placer);
            let list = anchors.list.iter();
            let list = list.map(|a| (a.owner, a.strand.unwrap()));
            list.map(|(owner, strand)| (owner, anchors.strands.lines(strand).count()))
                .collect::<Vec<_>>()
        };
        // La plus longue d'abord.
        assert_eq!(found(&Choice::ALL), [(1, 1), (2, 1), (0, 1)]);
        assert_eq!(found(&same), [(2, 2), (1, 1)]);
        let kept = Choice {
            kept: Some(&[0, 1]),
            ..same
        };
        assert_eq!(found(&kept), [(1, 1), (0, 1)]);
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
            line_side: Side::Left,
            curved: true,
            repeated: false,
            zooms: [12.0, 3.0],
        };
        let settled = style.settled();
        assert_eq!((settled.line_side, settled.zooms), (Side::Over, [12.0; 2]));
        assert!(settled.shows_at(12.04) && !settled.shows_at(11.9) && !settled.shows_at(12.1));
        assert_eq!((settled.size, settled.halo_width), (6.0, 5.0));
        assert_eq!((settled.face.weight, settled.face.width), (1, 9));
    }
}
