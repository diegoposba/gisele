//! Projections de la carte : du lieu, en degrés, au « monde », un carré de côté 1.
//!
//! La caméra ne connaît que ce carré, origine en haut à gauche. Changer de projection revient à
//! y placer les lieux autrement.

use std::f64::consts::PI;
use std::sync::LazyLock;

use crate::crs::{Crs, from_degrees, to_degrees};
use crate::layer::{Position, WorldBounds};
use crate::tile::TileId;

/// Circonférence de la Terre à l'équateur, en mètres (WGS 84).
pub const EARTH_CIRCUMFERENCE: f64 = 40_075_016.685_578_5;
/// Latitude des bords nord et sud du carré Web Mercator.
const MAX_LATITUDE: f64 = 85.051_128_779_806_6;
/// Limite sud de la carte en Lambert 93, celle d'une rangée de tuiles : l'Antarctique y prendrait
/// plus de place que tout le reste.
const LAMBERT_SOUTH: f64 = -66.513_260_443_111_86;
/// Origine du Lambert 93, en mètres : au centre du monde.
const LAMBERT_ORIGIN: [f64; 2] = [700_000.0, 6_600_000.0];
/// Côté du monde en Lambert 93, en mètres : la circonférence de la Terre à 46,5° de latitude.
/// Un même niveau de zoom donne ainsi la même échelle qu'en Web Mercator en France.
const LAMBERT_SIZE: f64 = EARTH_CIRCUMFERENCE * 0.688_354_575_693_754;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Projection {
    /// EPSG:3857, celle des tuiles OpenStreetMap.
    #[default]
    WebMercator,
    /// EPSG:4326 : un degré a la même taille partout.
    Wgs84,
    /// EPSG:2154. La Terre s'y déploie en éventail autour du pôle Nord, agrandie loin de la France.
    Lambert93,
}

/// Longitude et latitude (degrés, WGS 84) vers le carré unité Web Mercator.
pub fn lon_lat_to_mercator(lon: f64, lat: f64) -> [f64; 2] {
    let y = (PI / 4.0 + lat.to_radians() / 2.0).tan().ln();
    [lon / 360.0 + 0.5, 0.5 - y / (2.0 * PI)]
}

/// Inverse de [`lon_lat_to_mercator`].
pub fn mercator_to_lon_lat([x, y]: [f64; 2]) -> (f64, f64) {
    let lat = 2.0 * ((0.5 - y) * 2.0 * PI).exp().atan() - PI / 2.0;
    ((x - 0.5) * 360.0, lat.to_degrees())
}

impl Projection {
    pub fn code(self) -> u16 {
        match self {
            Self::WebMercator => 3857,
            Self::Wgs84 => 4326,
            Self::Lambert93 => 2154,
        }
    }

    pub fn from_code(code: u16) -> Option<Self> {
        [Self::WebMercator, Self::Wgs84, Self::Lambert93]
            .into_iter()
            .find(|p| p.code() == code)
    }

    /// Partie de la Terre représentée, en degrés : ouest, sud, est, nord.
    pub(crate) fn domain(self) -> [f64; 4] {
        match self {
            Self::WebMercator => [-180.0, -MAX_LATITUDE, 180.0, MAX_LATITUDE],
            Self::Wgs84 => [-180.0, -90.0, 180.0, 90.0],
            Self::Lambert93 => [-180.0, LAMBERT_SOUTH, 180.0, MAX_LATITUDE],
        }
    }

    pub fn contains(self, lon: f64, lat: f64) -> bool {
        let [west, south, east, north] = self.domain();
        (west..=east).contains(&lon) && (south..=north).contains(&lat)
    }

    /// Le monde se répète d'est en ouest.
    pub fn repeats(self) -> bool {
        self != Self::Lambert93
    }

    /// Tuiles les moins détaillées, qui couvrent à elles toutes la partie représentée.
    pub(crate) fn roots(self) -> &'static [TileId] {
        const WORLD: [TileId; 1] = [TileId::new(0, 0, 0)];
        // Sans la rangée de l'Antarctique.
        static FAN: LazyLock<Vec<TileId>> =
            LazyLock::new(|| (0..12).map(|i| TileId::new(2, i % 4, i / 4)).collect());
        if self.repeats() { &WORLD } else { &FAN }
    }

    /// Remplace des longitudes et latitudes par leur place dans le monde.
    pub fn place(self, positions: &mut [Position]) {
        match self {
            Self::WebMercator => {
                for p in positions {
                    *p = lon_lat_to_mercator(p[0], p[1]).map(|v| v.clamp(0.0, 1.0));
                }
            }
            Self::Wgs84 => {
                for p in positions {
                    *p = [p[0] / 360.0 + 0.5, 0.5 - p[1] / 360.0];
                }
            }
            Self::Lambert93 => {
                from_degrees(Crs::LAMBERT_93, positions);
                for p in positions {
                    *p = lambert_to_world(*p);
                }
            }
        }
    }

    pub fn to_world(self, lon: f64, lat: f64) -> [f64; 2] {
        let mut position = [[lon, lat]];
        self.place(&mut position);
        position[0]
    }

    /// Longitude et latitude de cet endroit du monde. `None` : hors de la partie représentée.
    pub fn lon_lat(self, [x, y]: [f64; 2]) -> Option<(f64, f64)> {
        let (lon, lat) = match self {
            Self::WebMercator => mercator_to_lon_lat([x.rem_euclid(1.0), y]),
            Self::Wgs84 => ((x.rem_euclid(1.0) - 0.5) * 360.0, (0.5 - y) * 360.0),
            Self::Lambert93 => {
                let mut position = [world_to_lambert([x, y])];
                to_degrees(Crs::LAMBERT_93, &mut position);
                (position[0][0], position[0][1])
            }
        };
        self.contains(lon, lat).then_some((lon, lat))
    }

    /// Coordonnées de cet endroit du monde dans le système de la carte : en mètres, ou en degrés
    /// (longitude, latitude) pour le WGS 84.
    pub fn coordinates(self, [x, y]: [f64; 2]) -> Position {
        let size = match self {
            Self::WebMercator => EARTH_CIRCUMFERENCE,
            Self::Wgs84 => 360.0,
            Self::Lambert93 => return world_to_lambert([x, y]),
        };
        [(x.rem_euclid(1.0) - 0.5) * size, (0.5 - y) * size]
    }

    /// Inverse de [`Self::coordinates`].
    pub fn locate(self, [x, y]: Position) -> [f64; 2] {
        let size = match self {
            Self::WebMercator => EARTH_CIRCUMFERENCE,
            Self::Wgs84 => 360.0,
            Self::Lambert93 => return lambert_to_world([x, y]),
        };
        [0.5 + x / size, 0.5 - y / size]
    }

    /// Limites du monde représenté.
    pub(crate) fn extent(self) -> WorldBounds {
        static LAMBERT: LazyLock<WorldBounds> = LazyLock::new(|| {
            // Un éventail de plus d'un demi-tour, dont le pôle Nord est la pointe.
            let place = |lon, lat| Projection::Lambert93.to_world(lon, lat);
            let [x, y] = place(3.0, 90.0);
            let radius = place(3.0, LAMBERT_SOUTH)[1] - y;
            let ends = [-180.0, 180.0].map(|lon| place(lon, LAMBERT_SOUTH)[1]);
            WorldBounds {
                min: [x - radius, ends[0].min(ends[1])],
                max: [x + radius, y + radius],
            }
        });
        let height = |min, max| WorldBounds {
            min: [0.0, min],
            max: [1.0, max],
        };
        match self {
            Self::WebMercator => height(0.0, 1.0),
            Self::Wgs84 => height(0.25, 0.75),
            Self::Lambert93 => *LAMBERT,
        }
    }

    /// Mètres au sol, d'ouest en est, pour un côté entier du monde, à cet endroit.
    pub fn ground_size(self, world: [f64; 2]) -> f64 {
        /// Écart en longitude, assez petit pour que l'échelle ne varie pas.
        const STEP: f64 = 0.01;
        let lon_lat = self.lon_lat(world);
        match (self, lon_lat) {
            (Self::Lambert93, Some((lon, lat))) => {
                let lon = lon.min(180.0 - STEP);
                let ([ax, ay], [bx, by]) =
                    (self.to_world(lon, lat), self.to_world(lon + STEP, lat));
                let ground = EARTH_CIRCUMFERENCE * lat.to_radians().cos() * STEP / 360.0;
                ground / (bx - ax).hypot(by - ay)
            }
            (Self::Lambert93, None) => LAMBERT_SIZE,
            (_, Some((_, lat))) => EARTH_CIRCUMFERENCE * lat.to_radians().cos(),
            (_, None) => EARTH_CIRCUMFERENCE,
        }
    }

    /// Unités entières, voir [`Self::to_fixed`], que fait un mètre au sol là où il en fait le moins.
    pub fn fixed_per_meter(self) -> f64 {
        let side = match self {
            Self::Lambert93 => LAMBERT_SIZE * self.fixed_size(),
            _ => EARTH_CIRCUMFERENCE,
        };
        32f64.exp2() / side
    }

    /// Ailleurs, combien de fois plus : d'ouest en est, puis du nord au sud. `south` : distance au
    /// nord de la carte, en unités entières. La même formule que dans heat.wgsl.
    pub(crate) fn stretch_at(self, south: f64) -> [f64; 2] {
        let south = south / 32f64.exp2();
        match self {
            Self::WebMercator => [(PI * (1.0 - 2.0 * south)).cosh(); 2],
            Self::Wgs84 => {
                let across = (PI * (1.0 - 2.0 * south)).cos();
                [1.0 / across.max(0.01), 1.0]
            }
            // Fait pour garder les distances en France.
            Self::Lambert93 => [1.0; 2],
        }
    }

    /// Agrandissement des tuiles à cet endroit : 1 si elles gardent leur taille d'origine.
    pub(crate) fn stretch(self, world: [f64; 2]) -> f64 {
        match (self, self.lon_lat(world)) {
            (Self::Lambert93, Some((_, lat))) => {
                EARTH_CIRCUMFERENCE * lat.to_radians().cos() / self.ground_size(world)
            }
            _ => 1.0,
        }
    }

    /// Carré qui contient toute la carte : son coin nord-ouest et son côté.
    fn frame(self) -> ([f64; 2], f64) {
        if self.repeats() {
            return ([0.0, 0.0], 1.0);
        }
        let WorldBounds { min, max } = self.extent();
        (min, (max[0] - min[0]).max(max[1] - min[1]))
    }

    /// Côté du carré couvert par [`Self::to_fixed`], le monde mesurant 1.
    pub(crate) fn fixed_size(self) -> f64 {
        self.frame().1
    }

    /// Position en entiers de 32 bits. La précision est de deux centimètres au pire, partout sur
    /// Terre, et la carte graphique soustrait des entiers sans erreur d'arrondi.
    pub fn to_fixed(self, world: [f64; 2]) -> [u32; 2] {
        let (origin, side) = self.frame();
        // La conversion s'arrête d'elle-même à la plus grande valeur.
        [0, 1].map(|k| ((world[k] - origin[k]) / side * 32f64.exp2()).round() as u32)
    }

    /// Unités entières, voir [`Self::to_fixed`], dans un monde.
    pub fn fixed_per_world(self) -> f64 {
        32f64.exp2() / self.frame().1
    }

    /// Inverse de [`Self::to_fixed`].
    pub fn fixed_to_world(self, fixed: [u32; 2]) -> [f64; 2] {
        let (origin, side) = self.frame();
        [0, 1].map(|k| origin[k] + f64::from(fixed[k]) / 32f64.exp2() * side)
    }
}

pub(crate) fn lambert_to_world([x, y]: Position) -> [f64; 2] {
    [
        0.5 + (x - LAMBERT_ORIGIN[0]) / LAMBERT_SIZE,
        0.5 - (y - LAMBERT_ORIGIN[1]) / LAMBERT_SIZE,
    ]
}

fn world_to_lambert([x, y]: [f64; 2]) -> Position {
    [
        LAMBERT_ORIGIN[0] + (x - 0.5) * LAMBERT_SIZE,
        LAMBERT_ORIGIN[1] - (y - 0.5) * LAMBERT_SIZE,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    pub const ALL: [Projection; 3] = [
        Projection::WebMercator,
        Projection::Wgs84,
        Projection::Lambert93,
    ];

    fn close(a: f64, b: f64, tolerance: f64) -> bool {
        (a - b).abs() < tolerance
    }

    #[test]
    fn places_go_to_the_map_and_back() {
        for projection in ALL {
            assert_eq!(Projection::from_code(projection.code()), Some(projection));
            for (lon, lat) in [
                (5.4, 43.9),
                (-4.5, 48.4),
                (9.45, 42.7),
                (-61.0, 16.0),
                (55.5, -21.1),
                (166.4, -22.3),
                (-68.3, -54.8),
                (-179.5, 66.0),
                (179.5, 66.0),
            ] {
                let world = projection.to_world(lon, lat);
                let (x, y) = projection.lon_lat(world).unwrap();
                assert!(close(x, lon, 1e-9) && close(y, lat, 1e-9), "{projection:?}");
            }
        }
        assert_eq!(Projection::from_code(27572), None);
    }

    #[test]
    fn known_places() {
        assert_eq!(lon_lat_to_mercator(0.0, 0.0), [0.5, 0.5]);
        // Paris est dans la tuile 10/518/352.
        let [x, y] = lon_lat_to_mercator(2.3522, 48.8566).map(|v| (v * 1024.0).floor());
        assert_eq!((x, y), (518.0, 352.0));
        assert_eq!(Projection::Wgs84.to_world(-180.0, 90.0), [0.0, 0.25]);
        // Par définition du Lambert 93.
        let origin = Projection::Lambert93.to_world(3.0, 46.5);
        assert!(close(origin[0], 0.5, 1e-12) && close(origin[1], 0.5, 1e-12));
        // La tour Eiffel, calculée avec PROJ 9 (Lambert 93) et la formule d'EPSG (3857).
        for (projection, expected) in [
            (Projection::Lambert93, [648_237.301_5, 6_862_271.681_6]),
            (Projection::WebMercator, [255_422.571_7, 6_250_868.901_5]),
            (Projection::Wgs84, [2.2945, 48.8584]),
        ] {
            let world = projection.to_world(2.2945, 48.8584);
            let [x, y] = projection.coordinates(world);
            assert!(
                close(x, expected[0], 1e-3) && close(y, expected[1], 1e-3),
                "{projection:?} : {x} {y}"
            );
            let back = projection.locate([x, y]);
            assert!(close(back[0], world[0], 1e-12) && close(back[1], world[1], 1e-12));
        }
    }

    #[test]
    fn nothing_exists_outside_of_the_map() {
        assert_eq!(Projection::WebMercator.lon_lat([0.5, -0.01]), None);
        assert_eq!(Projection::Wgs84.lon_lat([0.5, 0.24]), None);
        // En Lambert 93, il manque l'Antarctique, et l'éventail reste ouvert au nord.
        assert!(!Projection::Lambert93.contains(0.0, -80.0));
        let [x, y] = Projection::Lambert93.to_world(3.0, 90.0);
        assert_eq!(Projection::Lambert93.lon_lat([x, y - 0.5]), None);
        for x in -40..80 {
            for y in -40..80 {
                let world = [x, y].map(|v| f64::from(v) / 40.0);
                if let Some((lon, lat)) = Projection::Lambert93.lon_lat(world) {
                    let [x, y] = Projection::Lambert93.to_world(lon, lat);
                    assert!(close(x, world[0], 1e-9) && close(y, world[1], 1e-9));
                }
            }
        }
    }

    #[test]
    fn the_extent_surrounds_the_map() {
        for projection in ALL {
            let extent = projection.extent();
            let [west, south, east, north] = projection.domain();
            for i in 0..=20 {
                for j in 0..=20 {
                    let lon = west + (east - west) * f64::from(i) / 20.0;
                    let lat = south + (north - south) * f64::from(j) / 20.0;
                    let world = projection.to_world(lon, lat);
                    for (k, value) in world.iter().enumerate() {
                        let (min, max) = (extent.min[k] - 1e-6, extent.max[k] + 1e-6);
                        assert!((min..max).contains(value), "{projection:?} {lon} {lat}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_scale_is_the_same_in_france() {
        let size = |p: Projection, lat| p.ground_size(p.to_world(3.0, lat));
        // Un même zoom donne la même échelle dans les trois projections au centre de la France.
        for projection in ALL {
            let ratio = size(projection, 46.5) / size(Projection::WebMercator, 46.5);
            assert!(close(ratio, 1.0, 0.003), "{projection:?} : {ratio}");
        }
        // Le Lambert 93 garde les distances dans tout le pays, à un pour mille près environ.
        let ratio = size(Projection::Lambert93, 42.0) / size(Projection::Lambert93, 46.5);
        assert!(close(ratio, 1.0, 0.004), "{ratio}");
    }

    #[test]
    fn the_fan_opens_at_the_180th_meridian() {
        let lambert = Projection::Lambert93;
        let [pole, west, east] =
            [(3.0, 90.0), (-180.0, 0.0), (180.0, 0.0)].map(|(lon, lat)| lambert.to_world(lon, lat));
        // L'ouest et l'est sont de part et d'autre du pôle, au nord de lui.
        assert!(west[0] < pole[0] && pole[0] < east[0]);
        assert!(west[1] < pole[1] && east[1] < pole[1]);
        // Juste à l'est du 180e méridien, on est encore tout à l'ouest de la carte.
        let near = lambert.to_world(-178.0, 0.0);
        assert!((near[0] - west[0]).hypot(near[1] - west[1]) < 0.02);
    }

    #[test]
    fn fixed_positions_stay_precise() {
        for projection in ALL {
            let (origin, side) = projection.frame();
            for (lon, lat) in [
                (2.3522, 48.8566),
                (166.4, -22.3),
                (-68.3, -54.8),
                (-179.9, 70.0),
            ] {
                let world = projection.to_world(lon, lat);
                let fixed = projection.to_fixed(world);
                let back = [0, 1].map(|k| origin[k] + f64::from(fixed[k]) / 32f64.exp2() * side);
                let error = (back[0] - world[0]).hypot(back[1] - world[1]);
                let meters = error * projection.ground_size(world);
                assert!(meters < 0.02, "{projection:?} {lon} : {meters} m");
            }
        }
        assert_eq!(Projection::WebMercator.to_fixed([1.0, -0.1]), [u32::MAX, 0]);
    }

    #[test]
    fn tiles_grow_far_from_france() {
        let stretch = |lat| Projection::Lambert93.stretch(Projection::Lambert93.to_world(3.0, lat));
        assert!(close(stretch(46.5), 1.0, 0.003));
        assert!(close(stretch(0.0), 1.95, 0.01), "{}", stretch(0.0));
        assert!(stretch(-55.0) > 4.0 && stretch(70.0) < 0.6);
        assert_eq!(Projection::WebMercator.stretch([0.5, 0.2]), 1.0);
    }
}
