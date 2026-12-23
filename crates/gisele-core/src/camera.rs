//! Caméra 2D en Web Mercator.
//!
//! Le monde est un carré de côté 1, origine en haut à gauche. Tout est calculé en `f64` ;
//! seules les positions relatives à l'écran partent ensuite vers la carte graphique.
//! Les positions à l'écran sont en pixels logiques, depuis le coin supérieur gauche.

use std::collections::HashSet;
use std::f64::consts::PI;

use crate::tile::{TILE_SIZE, TileId};

pub const MIN_ZOOM: f64 = 2.0;
pub const MAX_ZOOM: f64 = 20.0;
/// Niveau le plus détaillé servi par OpenStreetMap.
pub const MAX_TILE_ZOOM: f64 = 19.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub center: [f64; 2],
    pub zoom: f64,
}

/// Zone d'affichage : taille en pixels logiques et facteur d'échelle de l'écran.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    pub width: f64,
    pub height: f64,
    pub scale: f64,
}

/// Tuile à dessiner, avec sa position à l'écran.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VisibleTile {
    pub id: TileId,
    pub min: [f64; 2],
    pub max: [f64; 2],
}

/// Longitude et latitude (degrés, WGS 84) vers le carré unité Web Mercator.
pub fn lon_lat_to_world(lon: f64, lat: f64) -> [f64; 2] {
    let y = (PI / 4.0 + lat.to_radians() / 2.0).tan().ln();
    [lon / 360.0 + 0.5, 0.5 - y / (2.0 * PI)]
}

/// Inverse de [`lon_lat_to_world`].
pub fn world_to_lon_lat([x, y]: [f64; 2]) -> (f64, f64) {
    let lat = 2.0 * ((0.5 - y) * 2.0 * PI).exp().atan() - PI / 2.0;
    ((x - 0.5) * 360.0, lat.to_degrees())
}

impl Default for Camera {
    /// France métropolitaine.
    fn default() -> Self {
        Self {
            center: lon_lat_to_world(2.5, 46.6),
            zoom: 5.5,
        }
    }
}

impl Camera {
    /// Côté du monde entier, en pixels logiques.
    fn world_size(&self) -> f64 {
        TILE_SIZE * self.zoom.exp2()
    }

    pub fn screen_to_world(&self, view: Viewport, [x, y]: [f64; 2]) -> [f64; 2] {
        let size = self.world_size();
        [
            self.center[0] + (x - view.width / 2.0) / size,
            self.center[1] + (y - view.height / 2.0) / size,
        ]
    }

    /// Longitude et latitude (degrés, WGS 84) à cet endroit de l'écran. Rien au nord ni au sud du monde.
    pub fn lon_lat_at(&self, view: Viewport, position: [f64; 2]) -> Option<(f64, f64)> {
        let [x, y] = self.screen_to_world(view, position);
        (0.0..=1.0)
            .contains(&y)
            .then(|| world_to_lon_lat([x.rem_euclid(1.0), y]))
    }

    /// Fait glisser la carte : elle suit le curseur, de `dx`, `dy` pixels.
    pub fn pan(&mut self, view: Viewport, dx: f64, dy: f64) {
        let size = self.world_size();
        self.center[0] -= dx / size;
        self.center[1] -= dy / size;
        self.constrain(view);
    }

    /// Change le zoom en gardant fixe le point du monde situé sous `anchor`.
    pub fn zoom_by(&mut self, view: Viewport, delta: f64, anchor: [f64; 2]) {
        let fixed = self.screen_to_world(view, anchor);
        self.zoom = (self.zoom + delta).clamp(MIN_ZOOM, MAX_ZOOM);
        let moved = self.screen_to_world(view, anchor);
        self.center[0] += fixed[0] - moved[0];
        self.center[1] += fixed[1] - moved[1];
        self.constrain(view);
    }

    /// Le monde se répète d'est en ouest, mais on ne sort pas au nord ni au sud.
    pub fn constrain(&mut self, view: Viewport) {
        self.center[0] = self.center[0].rem_euclid(1.0);
        let half = view.height / 2.0 / self.world_size();
        self.center[1] = if half >= 0.5 {
            0.5
        } else {
            self.center[1].clamp(half, 1.0 - half)
        };
    }

    /// Tuiles qui couvrent l'écran, les plus proches du centre en premier.
    pub fn visible_tiles(&self, view: Viewport) -> Vec<VisibleTile> {
        // Sur un écran à forte densité, on prend des tuiles plus détaillées.
        let z = (self.zoom + view.scale.log2())
            .round()
            .clamp(0.0, MAX_TILE_ZOOM);
        let n = z.exp2();
        let size = self.world_size() / n;
        let [cx, cy] = self.center.map(|c| c * n);
        let (half_w, half_h) = (view.width / 2.0 / size, view.height / 2.0 / size);

        let columns = (cx - half_w).floor() as i64..(cx + half_w).ceil() as i64;
        let first_row = (cy - half_h).floor().max(0.0) as i64;
        let last_row = (cy + half_h).ceil().min(n) as i64;

        // Chaque bord est calculé une seule façon : deux tuiles voisines se touchent exactement.
        let edge_x = |x: i64| (x as f64 - cx) * size + view.width / 2.0;
        let edge_y = |y: i64| (y as f64 - cy) * size + view.height / 2.0;

        let mut tiles: Vec<(f64, VisibleTile)> = Vec::new();
        for x in columns {
            for y in first_row..last_row {
                let distance = (x as f64 + 0.5 - cx).hypot(y as f64 + 0.5 - cy);
                let id = TileId::new(z as u8, x.rem_euclid(n as i64) as u32, y as u32);
                tiles.push((
                    distance,
                    VisibleTile {
                        id,
                        min: [edge_x(x), edge_y(y)],
                        max: [edge_x(x + 1), edge_y(y + 1)],
                    },
                ));
            }
        }
        tiles.sort_by(|a, b| a.0.total_cmp(&b.0));
        tiles.into_iter().map(|(_, tile)| tile).collect()
    }
}

/// Identifiants uniques, dans l'ordre donné (une tuile peut apparaître plusieurs fois à l'écran).
pub fn unique_ids(tiles: &[VisibleTile]) -> Vec<TileId> {
    let mut seen = HashSet::new();
    tiles
        .iter()
        .map(|t| t.id)
        .filter(|id| seen.insert(*id))
        .collect()
}

/// Zoom progressif : chaque cran de molette est réparti sur plusieurs images.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ZoomAnimation {
    remaining: f64,
    anchor: [f64; 2],
}

impl ZoomAnimation {
    /// Durée caractéristique de l'amorti, en secondes.
    const EASING: f64 = 0.07;

    pub fn add(&mut self, camera: &Camera, delta: f64, anchor: [f64; 2]) {
        // On ne cumule pas au-delà des limites : sinon le retour en arrière paraîtrait bloqué.
        let target = (camera.zoom + self.remaining + delta).clamp(MIN_ZOOM, MAX_ZOOM);
        self.remaining = target - camera.zoom;
        self.anchor = anchor;
    }

    pub fn is_active(&self) -> bool {
        self.remaining != 0.0
    }

    /// Avance de `dt` secondes.
    pub fn step(&mut self, camera: &mut Camera, view: Viewport, dt: f64) {
        let mut delta = self.remaining * (1.0 - (-dt / Self::EASING).exp());
        if (self.remaining - delta).abs() < 0.002 {
            delta = self.remaining;
        }
        self.remaining -= delta;
        camera.zoom_by(view, delta, self.anchor);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEW: Viewport = Viewport {
        width: 1280.0,
        height: 800.0,
        scale: 1.0,
    };

    fn close(a: f64, b: f64, tolerance: f64) -> bool {
        (a - b).abs() < tolerance
    }

    #[test]
    fn projects_known_places() {
        assert_eq!(lon_lat_to_world(0.0, 0.0), [0.5, 0.5]);
        // Paris est dans la tuile 10/518/352.
        let [x, y] = lon_lat_to_world(2.3522, 48.8566).map(|v| (v * 1024.0).floor());
        assert_eq!((x, y), (518.0, 352.0));
        let (lon, lat) = world_to_lon_lat(lon_lat_to_world(-61.55, 16.25));
        assert!(close(lon, -61.55, 1e-9) && close(lat, 16.25, 1e-9));
    }

    #[test]
    fn zoom_keeps_the_point_under_the_cursor() {
        let mut camera = Camera::default();
        let anchor = [1000.0, 150.0];
        let before = camera.screen_to_world(VIEW, anchor);
        camera.zoom_by(VIEW, 3.7, anchor);
        let after = camera.screen_to_world(VIEW, anchor);
        assert!(close(before[0], after[0], 1e-12) && close(before[1], after[1], 1e-12));
    }

    #[test]
    fn reads_coordinates_under_the_cursor() {
        let camera = Camera {
            center: lon_lat_to_world(2.3522, 48.8566),
            zoom: 12.0,
        };
        let (lon, lat) = camera.lon_lat_at(VIEW, [640.0, 400.0]).unwrap();
        assert!(close(lon, 2.3522, 1e-9) && close(lat, 48.8566, 1e-9));
        // À l'est de l'antiméridien, on repart de -180°.
        let pacific = Camera {
            center: lon_lat_to_world(179.9, 0.0),
            zoom: 8.0,
        };
        let (lon, _) = pacific.lon_lat_at(VIEW, [740.0, 400.0]).unwrap();
        assert!((-180.0..-179.0).contains(&lon), "{lon}");
        // Fenêtre plus haute que le monde : pas de coordonnées dans les marges.
        let tall = Viewport {
            height: 2000.0,
            ..VIEW
        };
        let mut world = Camera {
            zoom: MIN_ZOOM,
            ..Camera::default()
        };
        world.constrain(tall);
        assert_eq!(world.lon_lat_at(tall, [640.0, 10.0]), None);
    }

    #[test]
    fn pan_follows_the_cursor() {
        let mut camera = Camera::default();
        let grabbed = camera.screen_to_world(VIEW, [400.0, 400.0]);
        camera.pan(VIEW, 120.0, -35.0);
        let now = camera.screen_to_world(VIEW, [520.0, 365.0]);
        assert!(close(grabbed[0], now[0], 1e-12) && close(grabbed[1], now[1], 1e-12));
    }

    #[test]
    fn stays_inside_the_world() {
        let mut camera = Camera::default();
        camera.pan(VIEW, 0.0, 1e9);
        assert!(close(
            camera.screen_to_world(VIEW, [0.0, 0.0])[1],
            0.0,
            1e-12
        ));
        camera.pan(VIEW, 1e6, 0.0);
        assert!((0.0..1.0).contains(&camera.center[0]));
        camera.zoom_by(VIEW, 99.0, [0.0, 0.0]);
        assert_eq!(camera.zoom, MAX_ZOOM);
    }

    #[test]
    fn visible_tiles_cover_the_screen_without_gaps() {
        for zoom in [2.0, 5.5, 11.3, 19.9] {
            let mut camera = Camera {
                zoom,
                ..Camera::default()
            };
            camera.constrain(VIEW);
            let tiles = camera.visible_tiles(VIEW);
            // Chaque pixel testé est dans une tuile et une seule.
            for px in [0.0, 333.3, 640.0, 1279.9] {
                for py in [0.0, 400.0, 799.9] {
                    let hits = tiles.iter().filter(|t| {
                        (t.min[0]..t.max[0]).contains(&px) && (t.min[1]..t.max[1]).contains(&py)
                    });
                    assert_eq!(hits.count(), 1, "zoom {zoom}, pixel {px} {py}");
                }
            }
            assert!(tiles.len() < 60, "zoom {zoom} : {} tuiles", tiles.len());
        }
    }

    #[test]
    fn dense_screens_use_more_detailed_tiles() {
        let camera = Camera {
            zoom: 6.0,
            ..Camera::default()
        };
        let retina = Viewport { scale: 2.0, ..VIEW };
        assert_eq!(camera.visible_tiles(VIEW)[0].id.z, 6);
        assert_eq!(camera.visible_tiles(retina)[0].id.z, 7);
    }

    #[test]
    fn world_repeats_across_the_antimeridian() {
        let camera = Camera {
            center: lon_lat_to_world(180.0, 0.0),
            zoom: 4.0,
        };
        let tiles = camera.visible_tiles(VIEW);
        assert!(tiles.iter().any(|t| t.id.x == 0) && tiles.iter().any(|t| t.id.x == 15));
    }

    #[test]
    fn animation_reaches_its_target_and_stops() {
        let mut camera = Camera::default();
        let mut animation = ZoomAnimation::default();
        animation.add(&camera, 1.0, [10.0, 10.0]);
        let mut frames = 0;
        while animation.is_active() {
            animation.step(&mut camera, VIEW, 1.0 / 60.0);
            frames += 1;
            assert!(frames < 120, "l'animation ne s'arrête pas");
        }
        assert!(close(camera.zoom, 6.5, 1e-9));
        animation.add(&camera, 1000.0, [10.0, 10.0]);
        animation.step(&mut camera, VIEW, 1000.0);
        assert!(!animation.is_active() && close(camera.zoom, MAX_ZOOM, 1e-9));
    }
}
