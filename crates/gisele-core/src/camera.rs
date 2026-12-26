//! Caméra en Web Mercator, la même en 2D et en 3D.
//!
//! Le monde est un carré de côté 1, origine en haut à gauche. Tout est calculé en `f64` ;
//! seules les positions relatives à l'écran partent ensuite vers la carte graphique.
//! Les positions à l'écran sont en pixels logiques, depuis le coin supérieur gauche.
//! Les positions « locales » sont au sol, en pixels logiques depuis le centre de la vue :
//! x vers l'est, y vers le sud, puis la hauteur.

use std::collections::HashSet;
use std::f64::consts::PI;
use std::ops::Range;

use crate::block::{Block, LocalBlock};
use crate::layer::WorldBounds;
use crate::tile::{TILE_SIZE, TileId};

pub const MIN_ZOOM: f64 = 2.0;
pub const MAX_ZOOM: f64 = 20.0;
/// Niveau le plus détaillé servi par OpenStreetMap.
pub const MAX_TILE_ZOOM: f64 = 19.0;
/// Inclinaison de la vue 3D, en radians (60°). C'est aussi le maximum : l'horizon reste hors de l'écran.
pub const MAX_PITCH: f64 = PI / 3.0;
/// Circonférence de la Terre à l'équateur, en mètres (WGS 84).
const EARTH_CIRCUMFERENCE: f64 = 40_075_016.686;
/// Distance de l'observateur en 3D, en hauteurs d'écran.
const EYE_DISTANCE: f64 = 1.5;
/// Zoom le plus fort choisi en cadrant sur des données : autour d'un point, on garde du contexte.
const MAX_FIT_ZOOM: f64 = 16.0;
/// En dessous, les blocs seraient plus petits que quelques pixels.
const MIN_BLOCK_ZOOM: f64 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub center: [f64; 2],
    pub zoom: f64,
    /// Direction en haut de l'écran, en radians depuis le nord, vers l'est.
    pub bearing: f64,
    /// Inclinaison en radians : 0 à la verticale (2D), [`MAX_PITCH`] au plus.
    pub pitch: f64,
}

/// Zone d'affichage : taille en pixels logiques et facteur d'échelle de l'écran.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    pub width: f64,
    pub height: f64,
    pub scale: f64,
}

/// Tuile à dessiner, avec sa position locale (au sol, depuis le centre de la vue).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VisibleTile {
    pub id: TileId,
    pub min: [f64; 2],
    pub max: [f64; 2],
}

/// Ce qu'il faut à la carte graphique pour placer des données autour du centre de la vue.
#[derive(Debug, Clone, PartialEq)]
pub struct GroundView {
    /// Centre de la vue, voir [`to_fixed`].
    pub center: [u32; 2],
    /// Côté du monde entier, en pixels logiques.
    pub world_size: f64,
    /// Le monde se répète d'est en ouest : copies visibles, 0 étant celle du centre.
    pub copies: Range<i32>,
    pub viewport: Viewport,
}

/// Position dans le carré unité, en entiers de 32 bits. La précision est d'un centimètre partout
/// sur Terre, et la carte graphique soustrait des entiers sans erreur d'arrondi.
pub fn to_fixed(world: [f64; 2]) -> [u32; 2] {
    // La conversion s'arrête d'elle-même à la plus grande valeur.
    world.map(|v| (v * 32f64.exp2()).round() as u32)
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
            bearing: 0.0,
            pitch: 0.0,
        }
    }
}

impl Camera {
    /// Côté du monde entier, en pixels logiques.
    fn world_size(&self) -> f64 {
        TILE_SIZE * self.zoom.exp2()
    }

    /// Mètres au sol par pixel logique, au centre de la vue. Valable à plat seulement.
    pub fn meters_per_pixel(&self) -> f64 {
        let (_, lat) = world_to_lon_lat(self.center);
        EARTH_CIRCUMFERENCE * lat.to_radians().cos() / self.world_size()
    }

    /// Force de la perspective : nulle en 2D, elle s'ouvre avec l'inclinaison pour éviter un saut.
    fn perspective(&self, view: Viewport) -> f64 {
        self.pitch.sin() / MAX_PITCH.sin() / (EYE_DISTANCE * view.height)
    }

    /// Avancée vers l'observateur du sol visible en bas de l'écran.
    fn bottom_of_ground(&self, view: Viewport) -> f64 {
        self.unproject(view, [0.0, view.height / 2.0])[1]
    }

    /// Position au sol, axes alignés sur l'écran, d'un point donné depuis le centre de l'écran.
    fn unproject(&self, view: Viewport, [x, y]: [f64; 2]) -> [f64; 2] {
        let (sin, cos) = self.pitch.sin_cos();
        let slope = self.perspective(view) * sin;
        // La souris peut sortir de la fenêtre : on s'arrête avant l'horizon.
        let y = if slope > 0.0 {
            y.max(-0.7 * cos / slope)
        } else {
            y
        };
        let forward = y / (cos + slope * y);
        [x * (1.0 - slope * forward), forward]
    }

    /// Position locale du sol sous un point de l'écran.
    fn screen_to_ground(&self, view: Viewport, [x, y]: [f64; 2]) -> [f64; 2] {
        let [u, v] = self.unproject(view, [x - view.width / 2.0, y - view.height / 2.0]);
        let (sin, cos) = self.bearing.sin_cos();
        [u * cos - v * sin, u * sin + v * cos]
    }

    pub fn screen_to_world(&self, view: Viewport, position: [f64; 2]) -> [f64; 2] {
        let size = self.world_size();
        let [x, y] = self.screen_to_ground(view, position);
        [self.center[0] + x / size, self.center[1] + y / size]
    }

    /// Matrice (par colonnes) des positions locales vers la carte graphique, profondeur comprise.
    pub fn matrix(&self, view: Viewport) -> [[f32; 4]; 4] {
        let (sin_b, cos_b) = self.bearing.sin_cos();
        let (sin_p, cos_p) = self.pitch.sin_cos();
        let k = self.perspective(view);
        let right = [cos_b, sin_b, 0.0];
        let down = [-sin_b * cos_p, cos_b * cos_p, -sin_p];
        let toward = [-sin_b * sin_p, cos_b * sin_p, cos_p];
        // Profondeur : 0 tout près de l'observateur, 1 au-delà du sol visible.
        let range = 4.0 * view.height;
        let near = if k > 0.0 { range.min(0.95 / k) } else { range };
        let depth = (1.0 + k * range) / (-range - near);
        let column = |i: usize| {
            [
                2.0 / view.width * right[i],
                -2.0 / view.height * down[i],
                depth * toward[i],
                -k * toward[i],
            ]
            .map(|v| v as f32)
        };
        let origin = [0.0, 0.0, -depth * near, 1.0].map(|v| v as f32);
        [column(0), column(1), column(2), origin]
    }

    /// Longitude et latitude (degrés, WGS 84) à cet endroit de l'écran. Rien au nord ni au sud du monde.
    pub fn lon_lat_at(&self, view: Viewport, position: [f64; 2]) -> Option<(f64, f64)> {
        let [x, y] = self.screen_to_world(view, position);
        (0.0..=1.0)
            .contains(&y)
            .then(|| world_to_lon_lat([x.rem_euclid(1.0), y]))
    }

    /// Fait glisser la carte : le lieu situé sous `from` passe sous `to`.
    pub fn pan(&mut self, view: Viewport, from: [f64; 2], to: [f64; 2]) {
        let grabbed = self.screen_to_world(view, from);
        self.place(view, grabbed, to);
        self.constrain(view);
    }

    /// Tourne et incline la vue autour du lieu situé sous `anchor`.
    pub fn orient(&mut self, view: Viewport, bearing: f64, pitch: f64, anchor: [f64; 2]) {
        let fixed = self.screen_to_world(view, anchor);
        self.bearing = (bearing + PI).rem_euclid(2.0 * PI) - PI;
        self.pitch = pitch.clamp(0.0, MAX_PITCH);
        self.place(view, fixed, anchor);
        self.constrain(view);
    }

    /// Déplace la vue pour amener un lieu sous un point de l'écran.
    pub fn place(&mut self, view: Viewport, world: [f64; 2], position: [f64; 2]) {
        let current = self.screen_to_world(view, position);
        self.center[0] += world[0] - current[0];
        self.center[1] += world[1] - current[1];
    }

    /// Change le zoom en gardant fixe le point du monde situé sous `anchor`.
    pub fn zoom_by(&mut self, view: Viewport, delta: f64, anchor: [f64; 2]) {
        let fixed = self.screen_to_world(view, anchor);
        self.zoom = (self.zoom + delta).clamp(MIN_ZOOM, MAX_ZOOM);
        self.place(view, fixed, anchor);
        self.constrain(view);
    }

    /// Le monde se répète d'est en ouest, mais on ne sort pas au nord ni au sud.
    /// La marge se réduit avec l'inclinaison : en 3D, seul le centre doit rester dans le monde.
    pub fn constrain(&mut self, view: Viewport) {
        self.center[0] = self.center[0].rem_euclid(1.0);
        let half = view.height / 2.0 / self.world_size() * (1.0 - self.pitch / MAX_PITCH);
        self.center[1] = if half >= 0.5 {
            0.5
        } else {
            self.center[1].clamp(half, 1.0 - half)
        };
    }

    /// Montre toute une emprise dans une zone de l'écran (gauche, haut, droite, bas),
    /// sans changer l'orientation de la vue.
    pub fn fit(&mut self, view: Viewport, bounds: WorldBounds, area: [f64; 4]) {
        let [left, top, right, bottom] = area;
        let (sin, cos) = self.bearing.sin_cos();
        let (sin, cos) = (sin.abs(), cos.abs());
        let size = [0, 1].map(|i| bounds.max[i] - bounds.min[i]);
        let width = size[0] * cos + size[1] * sin;
        // L'inclinaison écrase la hauteur.
        let height = (size[0] * sin + size[1] * cos) * self.pitch.cos();
        // Pixels par unité ; infini pour un point seul, d'où la limite de zoom.
        let scale = ((right - left).max(1.0) / width).min((bottom - top).max(1.0) / height);
        // En 3D, le premier plan est agrandi : on recule un peu.
        let margin = 0.6 * self.pitch / MAX_PITCH;
        self.zoom = ((scale / TILE_SIZE).log2() - margin).clamp(MIN_ZOOM, MAX_FIT_ZOOM);
        let center = [0, 1].map(|i| (bounds.min[i] + bounds.max[i]) / 2.0);
        self.place(view, center, [(left + right) / 2.0, (top + bottom) / 2.0]);
        self.constrain(view);
    }

    /// Zone de sol visible : un trapèze, à partir des quatre coins de l'écran.
    fn visible_ground(&self, view: Viewport) -> [[f64; 2]; 4] {
        let (w, h) = (view.width, view.height);
        [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]].map(|c| self.screen_to_ground(view, c))
    }

    fn visible_copies(&self, ground: &[[f64; 2]; 4]) -> Range<i32> {
        let xs = ground.map(|[x, _]| self.center[0] + x / self.world_size());
        let first = xs.into_iter().fold(f64::INFINITY, f64::min).floor();
        let last = xs.into_iter().fold(f64::NEG_INFINITY, f64::max).ceil();
        first as i32..last as i32
    }

    pub fn ground_view(&self, view: Viewport) -> GroundView {
        GroundView {
            center: to_fixed(self.center),
            world_size: self.world_size(),
            copies: self.visible_copies(&self.visible_ground(view)),
            viewport: view,
        }
    }

    /// Tuiles qui couvrent l'écran, les plus proches du centre en premier.
    /// En vue inclinée, elles sont moins détaillées au loin.
    pub fn visible_tiles(&self, view: Viewport) -> Vec<VisibleTile> {
        let size = self.world_size();
        let (sin_b, cos_b) = self.bearing.sin_cos();
        let slope = self.perspective(view) * self.pitch.sin();
        let ground = self.visible_ground(view);
        // Éloignement (1 au centre) du bas de l'écran : rien de visible n'est plus près.
        let bottom = 1.0 - slope * self.bottom_of_ground(view);
        // Sur un écran à forte densité, on prend des tuiles plus détaillées.
        let detail = self.zoom + view.scale.log2();

        let mut tiles: Vec<(f64, VisibleTile)> = Vec::new();
        // On part du monde entier et on découpe en quatre tant que le détail est insuffisant.
        let mut stack: Vec<(i32, TileId)> = self
            .visible_copies(&ground)
            .map(|copy| (copy, TileId::new(0, 0, 0)))
            .collect();
        while let Some((copy, id)) = stack.pop() {
            // Un même bord donne toujours le même nombre : les tuiles voisines se touchent exactement.
            let n = f64::from(id.z).exp2();
            let edge_x = |x: u32| (f64::from(copy) + f64::from(x) / n - self.center[0]) * size;
            let edge_y = |y: u32| (f64::from(y) / n - self.center[1]) * size;
            let min = [edge_x(id.x), edge_y(id.y)];
            let max = [edge_x(id.x + 1), edge_y(id.y + 1)];
            if !overlaps(min, max, &ground) {
                continue;
            }
            // Coin de la tuile le plus proche de l'observateur.
            let near = -sin_b * if sin_b > 0.0 { min[0] } else { max[0] }
                + cos_b * if cos_b > 0.0 { max[1] } else { min[1] };
            let distance = (1.0 - slope * near).max(bottom);
            let wanted = (detail - distance.log2()).round().clamp(0.0, MAX_TILE_ZOOM);
            if f64::from(id.z) < wanted {
                stack.extend(id.children().map(|child| (copy, child)));
            } else {
                let from_center = (min[0] + max[0]).hypot(min[1] + max[1]);
                tiles.push((from_center, VisibleTile { id, min, max }));
            }
        }
        tiles.sort_by(|a, b| a.0.total_cmp(&b.0));
        tiles.into_iter().map(|(_, tile)| tile).collect()
    }

    /// Place des blocs autour du centre de la vue.
    pub fn local_blocks(&self, blocks: &[Block]) -> Vec<LocalBlock> {
        if self.zoom < MIN_BLOCK_ZOOM {
            return Vec::new();
        }
        let size = self.world_size();
        let local = |[x, y]: [f64; 2], turn: f64| {
            [
                (x - self.center[0] - turn) * size,
                (y - self.center[1]) * size,
            ]
        };
        blocks
            .iter()
            .map(|b| {
                // Le monde se répète : on prend la copie la plus proche.
                let turn = (b.min[0] - self.center[0]).round();
                LocalBlock {
                    min: local(b.min, turn),
                    max: local(b.max, turn),
                    height: b.height * size,
                    color: b.color,
                }
            })
            .collect()
    }
}

/// Vrai si le rectangle et le quadrilatère convexe se recouvrent, un simple contact exclu.
/// Ils sont séparés s'il existe une droite entre eux, parallèle à l'un de leurs côtés.
fn overlaps(min: [f64; 2], max: [f64; 2], quad: &[[f64; 2]; 4]) -> bool {
    let rect = [min, [max[0], min[1]], max, [min[0], max[1]]];
    let sides = (0..4).map(|i| {
        let ([ax, ay], [bx, by]) = (quad[i], quad[(i + 1) % 4]);
        [ay - by, bx - ax]
    });
    let range = |points: &[[f64; 2]; 4], [nx, ny]: [f64; 2]| {
        let p = points.map(|[x, y]| x * nx + y * ny);
        (
            p.into_iter().fold(f64::INFINITY, f64::min),
            p.into_iter().fold(f64::NEG_INFINITY, f64::max),
        )
    };
    [[1.0, 0.0], [0.0, 1.0]].into_iter().chain(sides).all(|n| {
        let ((a0, a1), (b0, b1)) = (range(&rect, n), range(quad, n));
        a0 < b1 && b0 < a1
    })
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

/// Rotation et inclinaison progressives, pour la bascule 2D/3D.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TurnAnimation {
    from: [f64; 2],
    to: [f64; 2],
    anchor: [f64; 2],
    elapsed: f64,
}

impl TurnAnimation {
    /// Durée, en secondes.
    const DURATION: f64 = 0.7;

    /// `bearing` et `pitch` : orientation à atteindre.
    pub fn new(camera: &Camera, bearing: f64, pitch: f64, anchor: [f64; 2]) -> Self {
        Self {
            from: [camera.bearing, camera.pitch],
            to: [bearing, pitch],
            anchor,
            elapsed: 0.0,
        }
    }

    /// Vrai si l'animation mène à une vue 3D.
    pub fn leads_to_3d(&self) -> bool {
        self.to != [0.0, 0.0]
    }

    /// Avance de `dt` secondes. Renvoie vrai quand l'orientation voulue est atteinte.
    pub fn step(&mut self, camera: &mut Camera, view: Viewport, dt: f64) -> bool {
        self.elapsed += dt;
        let t = (self.elapsed / Self::DURATION).min(1.0);
        // Départ et arrivée en douceur ; l'arrivée est exacte.
        let eased = t * t * (3.0 - 2.0 * t);
        let [bearing, pitch] = if t < 1.0 {
            [0, 1].map(|i| self.from[i] + (self.to[i] - self.from[i]) * eased)
        } else {
            self.to
        };
        camera.orient(view, bearing, pitch, self.anchor);
        t >= 1.0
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
    fn scale_follows_latitude_and_zoom() {
        let at = |lat, zoom| {
            Camera {
                center: lon_lat_to_world(2.0, lat),
                zoom,
                ..Camera::default()
            }
            .meters_per_pixel()
        };
        // Valeur de référence d'OpenStreetMap : 156 543 m par pixel à l'équateur, niveau 0.
        assert!(close(at(0.0, 0.0), 156_543.03, 0.01));
        // À 60° de latitude, un degré de longitude est deux fois plus court.
        assert!(close(at(60.0, 0.0), 156_543.03 / 2.0, 0.01));
        // Un niveau de zoom divise l'échelle par deux.
        assert!(close(at(45.0, 10.0), at(45.0, 11.0) * 2.0, 1e-9));
    }

    /// Nombre de tuiles sous un point de l'écran.
    fn tiles_under(camera: &Camera, tiles: &[VisibleTile], position: [f64; 2]) -> usize {
        let [x, y] = camera.screen_to_ground(VIEW, position);
        tiles
            .iter()
            .filter(|t| (t.min[0]..t.max[0]).contains(&x) && (t.min[1]..t.max[1]).contains(&y))
            .count()
    }

    /// Position à l'écran et profondeur d'un point local, calculées comme la carte graphique.
    fn project(camera: &Camera, point: [f64; 3]) -> [f64; 3] {
        let m = camera.matrix(VIEW).map(|c| c.map(f64::from));
        let clip = [0, 1, 2, 3]
            .map(|i| m[0][i] * point[0] + m[1][i] * point[1] + m[2][i] * point[2] + m[3][i]);
        [
            (clip[0] / clip[3] + 1.0) * VIEW.width / 2.0,
            (1.0 - clip[1] / clip[3]) * VIEW.height / 2.0,
            clip[2] / clip[3],
        ]
    }

    fn orientations() -> impl Iterator<Item = Camera> {
        [0.0, 0.02, 0.5, MAX_PITCH].into_iter().flat_map(|pitch| {
            [0.0, 0.7, 2.0, -1.6].map(|bearing| Camera {
                center: lon_lat_to_world(2.3522, 48.8566),
                zoom: 13.4,
                bearing,
                pitch,
            })
        })
    }

    #[test]
    fn matrix_and_cursor_agree_in_every_orientation() {
        for camera in orientations() {
            for position in [[640.0, 400.0], [0.0, 0.0], [1280.0, 0.0], [300.0, 790.0]] {
                let [x, y] = camera.screen_to_ground(VIEW, position);
                let [sx, sy, depth] = project(&camera, [x, y, 0.0]);
                assert!(
                    close(sx, position[0], 0.01) && close(sy, position[1], 0.01),
                    "{camera:?} : {position:?} donne {sx} {sy}"
                );
                assert!((0.0..1.0).contains(&depth), "profondeur {depth}");
            }
        }
    }

    #[test]
    fn gestures_keep_the_grabbed_place_in_every_orientation() {
        let same = |a: [f64; 2], b: [f64; 2]| close(a[0], b[0], 1e-12) && close(a[1], b[1], 1e-12);
        for start in orientations() {
            let (from, to) = ([900.0, 120.0], [420.0, 610.0]);
            let place = start.screen_to_world(VIEW, from);
            let mut camera = start;
            camera.pan(VIEW, from, to);
            assert!(same(place, camera.screen_to_world(VIEW, to)), "glisser");
            camera = start;
            camera.zoom_by(VIEW, -1.3, from);
            assert!(same(place, camera.screen_to_world(VIEW, from)), "zoom");
            camera = start;
            camera.orient(VIEW, 1.1, 0.8, from);
            assert!(same(place, camera.screen_to_world(VIEW, from)), "rotation");
        }
    }

    #[test]
    fn bearing_and_height_point_the_right_way() {
        let mut camera = Camera {
            zoom: 16.0,
            bearing: PI / 2.0,
            pitch: MAX_PITCH,
            ..Camera::default()
        };
        // Regard vers l'est : l'est est en haut, le sud à droite.
        assert!(project(&camera, [100.0, 0.0, 0.0])[1] < 400.0);
        assert!(project(&camera, [0.0, 100.0, 0.0])[0] > 640.0);
        camera.bearing = 0.0;
        let ground = project(&camera, [0.0, 0.0, 0.0]);
        let top = project(&camera, [0.0, 0.0, 80.0]);
        assert!(top[1] < ground[1] && top[2] < ground[2]);
        // Plus au nord, donc plus loin.
        assert!(project(&camera, [0.0, -200.0, 0.0])[2] > ground[2]);
    }

    #[test]
    fn tilted_tiles_cover_the_screen_and_stay_few() {
        for camera in orientations() {
            let tiles = camera.visible_tiles(VIEW);
            for px in [0.5, 333.3, 640.0, 1279.5] {
                for py in [0.5, 200.0, 400.0, 799.5] {
                    let count = tiles_under(&camera, &tiles, [px, py]);
                    assert_eq!(count, 1, "{camera:?}, pixel {px} {py}");
                }
            }
            assert!(tiles.len() < 90, "{camera:?} : {} tuiles", tiles.len());
        }
        let far = Camera {
            pitch: MAX_PITCH,
            zoom: 13.0,
            ..Camera::default()
        };
        let levels: HashSet<u8> = far.visible_tiles(VIEW).iter().map(|t| t.id.z).collect();
        assert!(levels.len() > 1, "même détail partout : {levels:?}");
    }

    #[test]
    fn switching_to_3d_and_back_restores_the_view() {
        let start = Camera {
            zoom: 9.0,
            ..Camera::default()
        };
        let mut camera = start;
        for (bearing, pitch) in [(0.6, MAX_PITCH), (0.0, 0.0)] {
            let mut turn = TurnAnimation::new(&camera, bearing, pitch, [790.0, 400.0]);
            assert_eq!(turn.leads_to_3d(), pitch > 0.0);
            let mut frames = 0;
            while !turn.step(&mut camera, VIEW, 1.0 / 60.0) {
                frames += 1;
                assert!(frames < 60, "l'animation ne s'arrête pas");
            }
            assert!(close(camera.bearing, bearing, 1e-12) && camera.pitch == pitch);
        }
        // De retour en 2D : exactement à plat, nord en haut.
        assert_eq!((camera.bearing, camera.pitch), (0.0, 0.0));
        assert!(close(camera.center[0], start.center[0], 1e-9));
        assert!(close(camera.center[1], start.center[1], 1e-9));
    }

    #[test]
    fn blocks_have_their_real_size() {
        let camera = Camera {
            center: lon_lat_to_world(2.3522, 48.8566),
            zoom: 17.0,
            ..Camera::default()
        };
        let block = Block::new((2.3522, 48.8566), 100.0, 50.0, [0; 3]);
        let local = camera.local_blocks(&[block])[0];
        let side = local.max[0] - local.min[0];
        // À Paris, au zoom 17, un pixel vaut environ 0,786 m.
        assert!(close(side, 100.0 / 0.786, 0.2), "{side}");
        assert!(close(local.height * 2.0, side, 1e-6));
        assert!(Camera::default().local_blocks(&[block]).is_empty());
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
            ..Camera::default()
        };
        let (lon, lat) = camera.lon_lat_at(VIEW, [640.0, 400.0]).unwrap();
        assert!(close(lon, 2.3522, 1e-9) && close(lat, 48.8566, 1e-9));
        // À l'est de l'antiméridien, on repart de -180°.
        let pacific = Camera {
            center: lon_lat_to_world(179.9, 0.0),
            zoom: 8.0,
            ..Camera::default()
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
        camera.pan(VIEW, [400.0, 400.0], [520.0, 365.0]);
        let now = camera.screen_to_world(VIEW, [520.0, 365.0]);
        assert!(close(grabbed[0], now[0], 1e-12) && close(grabbed[1], now[1], 1e-12));
    }

    #[test]
    fn stays_inside_the_world() {
        let mut camera = Camera::default();
        camera.pan(VIEW, [0.0, 0.0], [0.0, 1e9]);
        assert!(close(
            camera.screen_to_world(VIEW, [0.0, 0.0])[1],
            0.0,
            1e-12
        ));
        camera.pan(VIEW, [0.0, 0.0], [1e6, 0.0]);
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
                    let count = tiles_under(&camera, &tiles, [px, py]);
                    assert_eq!(count, 1, "zoom {zoom}, pixel {px} {py}");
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
            ..Camera::default()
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

    #[test]
    fn fitting_shows_the_whole_area_between_the_panels() {
        let corners = [lon_lat_to_world(4.6, 44.4), lon_lat_to_world(5.8, 43.6)];
        let vaucluse = WorldBounds {
            min: corners[0],
            max: corners[1],
        };
        let area = [376.0, 124.0, 1240.0, 731.0];
        for (bearing, pitch) in [(0.0, 0.0), (0.7, 0.0), (0.0, MAX_PITCH), (2.0, MAX_PITCH)] {
            let mut camera = Camera {
                bearing,
                pitch,
                ..Camera::default()
            };
            camera.fit(VIEW, vaucluse, area);
            let middle = [0, 1].map(|i| (corners[0][i] + corners[1][i]) / 2.0);
            let shown = camera.screen_to_world(VIEW, [808.0, 427.5]);
            assert!(close(shown[0], middle[0], 1e-9) && close(shown[1], middle[1], 1e-9));
            // Les coins de la zone libre entourent les données dans la vue à plat, bien remplie.
            if (bearing, pitch) == (0.0, 0.0) {
                let min = camera.screen_to_world(VIEW, [area[0], area[1]]);
                let max = camera.screen_to_world(VIEW, [area[2], area[3]]);
                assert!(min[0] <= corners[0][0] + 1e-9 && min[1] <= corners[0][1] + 1e-9);
                assert!(max[0] >= corners[1][0] - 1e-9 && max[1] >= corners[1][1] - 1e-9);
                assert!(
                    close(min[1], corners[0][1], 1e-9),
                    "pas plus loin que nécessaire"
                );
            }
        }
        // Un point seul : on ne descend pas au zoom maximal.
        let mut camera = Camera::default();
        let point = WorldBounds {
            min: corners[0],
            max: corners[0],
        };
        camera.fit(VIEW, point, area);
        assert_eq!(camera.zoom, MAX_FIT_ZOOM);
    }

    #[test]
    fn fixed_positions_are_precise_to_a_centimetre() {
        let paris = lon_lat_to_world(2.3522, 48.8566);
        let back = to_fixed(paris).map(|v| f64::from(v) / 32f64.exp2());
        let error = (back[0] - paris[0]).hypot(back[1] - paris[1]) * EARTH_CIRCUMFERENCE;
        assert!(error < 0.01, "{error} m");
        assert_eq!(to_fixed([1.0, -0.1]), [u32::MAX, 0]);
    }
}
