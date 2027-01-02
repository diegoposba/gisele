//! Découpage qu'un service fait de sa carte, dans son propre système de coordonnées. Chaque niveau
//! coupe en quatre les tuiles du précédent, comme celui du web.

use crate::crs::{Crs, from_degrees, to_degrees};
use crate::layer::Position;
use crate::projection::{EARTH_CIRCUMFERENCE, Projection};

/// Mètres d'un degré à l'équateur, tels que les services les comptent.
pub const METERS_PER_DEGREE: f64 = EARTH_CIRCUMFERENCE / 360.0;
/// Au-delà, en mètres, une tuile sort de la région où son système a un sens.
const MAX_SPAN: f64 = 3.5e6;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grid {
    pub crs: Crs,
    /// Coin nord-ouest : vers l'est, puis vers le nord.
    pub corner: [f64; 2],
    /// Largeur et hauteur d'une tuile du niveau 0.
    pub span: [f64; 2],
}

impl Grid {
    /// Celui du web, auquel se comparent les autres.
    pub fn web() -> Option<Self> {
        let half = EARTH_CIRCUMFERENCE / 2.0;
        Some(Self {
            crs: Crs::from_code(Projection::WebMercator.code())?,
            corner: [-half, half],
            span: [EARTH_CIRCUMFERENCE; 2],
        })
    }

    /// Celui dont le niveau 0 est le monde de la carte, dans cette projection.
    pub fn of_map(projection: Projection) -> Option<Self> {
        // Jusqu'au milieu seulement : le monde se répète, et son bord est est aussi son bord ouest.
        let [x0, y0] = projection.coordinates([0.0, 0.0]);
        let [x1, y1] = projection.coordinates([0.5, 0.5]);
        Some(Self {
            crs: Crs::from_code(projection.code())?,
            corner: [x0, y0],
            span: [2.0 * (x1 - x0), 2.0 * (y0 - y1)],
        })
    }

    /// Un carré qui contient une région, donnée en degrés.
    pub fn around(crs: Crs, region: [f64; 4]) -> Option<Self> {
        let unit = Self {
            crs,
            corner: [0.0; 2],
            span: [1.0; 2],
        };
        let [x0, y0, x1, y1] = unit.cover(region)?;
        let side = (x1 - x0).max(y1 - y0);
        (side > 0.0).then_some(Self {
            crs,
            corner: [x0, -y0],
            span: [side; 2],
        })
    }

    /// Tuiles du niveau 0 et leurs parts, vers le système du service.
    fn at(&self, [x, y]: [f64; 2]) -> Position {
        [
            self.corner[0] + x * self.span[0],
            self.corner[1] - y * self.span[1],
        ]
    }

    /// Inverse de [`Self::at`].
    pub fn place(&self, [x, y]: Position) -> [f64; 2] {
        [
            (x - self.corner[0]) / self.span[0],
            (self.corner[1] - y) / self.span[1],
        ]
    }

    fn is_native(&self, projection: Projection) -> bool {
        self.crs.code() == projection.code()
    }

    /// Remplace des places dans ce découpage par des places dans le monde de la carte.
    pub(crate) fn to_world(self, projection: Projection, points: &mut [[f64; 2]]) {
        for p in points.iter_mut() {
            *p = self.at(*p);
        }
        if self.is_native(projection) {
            for p in points {
                *p = projection.locate(*p);
            }
        } else {
            to_degrees(self.crs, points);
            projection.place(points);
        }
    }

    /// Place d'un lieu dans ce découpage, en tuiles du niveau 0. `None` : il n'y en a pas.
    pub fn find(&self, lon: f64, lat: f64) -> Option<[f64; 2]> {
        let mut position = [[lon, lat]];
        from_degrees(self.crs, &mut position);
        let found = self.place(position[0]);
        found.iter().all(|v| v.is_finite()).then_some(found)
    }

    /// Partie de ce découpage qui contient une région : ouest, sud, est, nord, en degrés.
    pub fn cover(&self, [west, south, east, north]: [f64; 4]) -> Option<[f64; 4]> {
        // Ses bords sont courbes dans un autre système : quelques points le long de chacun.
        const STEPS: usize = 16;
        let along = |a: f64, b: f64, i: usize| a + (b - a) * i as f64 / STEPS as f64;
        let inside = (0..=STEPS).flat_map(|i| (0..=STEPS).map(move |j| (i, j)));
        let found = inside.filter_map(|(i, j)| {
            let (lon, lat) = (along(west, east, i), along(south, north, j));
            self.find(lon, lat.clamp(-89.9, 89.9))
        });
        found.fold(None, |all: Option<[f64; 4]>, [x, y]| {
            let [x0, y0, x1, y1] = all.unwrap_or([x, y, x, y]);
            Some([x0.min(x), y0.min(y), x1.max(x), y1.max(y)])
        })
    }

    /// Largeur d'une tuile du niveau 0, en mètres ou presque.
    fn meters(&self) -> f64 {
        let unit = if self.crs.is_geographic() {
            METERS_PER_DEGREE
        } else {
            1.0
        };
        self.span[0].max(self.span[1]) * unit
    }

    /// Niveau du découpage du web dont les tuiles ont à peu près la taille de celles du niveau `z`.
    pub(crate) fn like_web(&self, z: u8) -> u8 {
        let level = (EARTH_CIRCUMFERENCE / self.meters()).log2() + f64::from(z);
        level.round().clamp(0.0, 30.0) as u8
    }

    /// Premier niveau dont toutes les tuiles ont un sens. Une projection faite pour une région ne
    /// vaut rien à l'autre bout de la Terre, où vont les grandes tuiles des premiers niveaux.
    pub(crate) fn first(&self) -> u8 {
        if self.crs.is_geographic() || self.is_native(Projection::WebMercator) {
            return 0;
        }
        (self.meters() / MAX_SPAN).log2().ceil().clamp(0.0, 30.0) as u8
    }

    /// Largeur d'une tuile du niveau 0 à cet endroit de la carte, le monde mesurant 1.
    pub(crate) fn stretch(&self, projection: Projection, world: [f64; 2]) -> Option<f64> {
        let [x, y] = if self.is_native(projection) {
            self.place(projection.coordinates(world))
        } else {
            let (lon, lat) = projection.lon_lat(world)?;
            self.find(lon, lat)?
        };
        // Un écart assez petit pour que l'échelle n'y varie pas.
        let step = 1000.0 / self.meters();
        let mut ends = [[x, y], [x + step, y]];
        self.to_world(projection, &mut ends);
        let [[ax, ay], [bx, by]] = ends;
        let stretch = (bx - ax).hypot(by - ay) / step;
        (stretch.is_finite() && stretch > 0.0).then_some(stretch)
    }

    /// Vrai si cette place a un sens dans son système : aller en degrés puis revenir y ramène.
    pub(crate) fn is_sound(&self, place: [f64; 2]) -> bool {
        let position = self.at(place);
        let mut back = [position];
        to_degrees(self.crs, &mut back);
        from_degrees(self.crs, &mut back);
        let gap = (back[0][0] - position[0]).hypot(back[0][1] - position[1]);
        gap < 1e-4 * self.span[0].max(self.span[1])
    }
}
