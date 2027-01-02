//! Caméra, la même en 2D et en 3D et pour toutes les projections de la carte.
//!
//! Le monde est un carré de côté 1, origine en haut à gauche : voir `projection`. Tout est calculé en `f64` ;
//! seules les positions relatives à l'écran partent ensuite vers la carte graphique.
//! Les positions à l'écran sont en pixels logiques, depuis le coin supérieur gauche.
//! Les positions « locales » sont au sol, en pixels logiques depuis le centre de la vue :
//! x vers l'est, y vers le sud, puis la hauteur.

use std::collections::HashSet;
use std::f64::consts::PI;
use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::block::{Block, LocalBlock};
use crate::layer::WorldBounds;
use crate::projection::{Projection, mercator_to_lon_lat};
use crate::tile::{TILE_SIZE, TileId, TileShapes, Tiling};

pub const MAX_ZOOM: f64 = 20.0;
/// Zoom le plus fort pour cadrer la carte sur des données.
const MAX_FIT: f64 = 19.0;
/// Écart entre le zoom de la carte et le plus petit que sert un service, au-delà duquel il faudrait
/// trop d'images.
const TOO_FAR: f64 = 2.0;
/// Inclinaison de la vue 3D, en radians (60°). C'est aussi le maximum : l'horizon reste hors de l'écran.
pub const MAX_PITCH: f64 = PI / 3.0;
/// Distance de l'observateur en 3D, en hauteurs d'écran.
const EYE_DISTANCE: f64 = 1.5;
/// Zoom le plus fort choisi en cadrant sur des données : autour d'un point, on garde du contexte.
/// Une emprise, même petite comme une parcelle, va jusqu'au fond le plus détaillé.
const MAX_FIT_ZOOM: f64 = 16.0;
/// Ce qu'un trait ou un point peut couvrir autour de sa position, en pixels au sol, même au loin
/// en 3D.
const SYMBOL_MARGIN: f64 = 80.0;
/// En dessous, les blocs seraient plus petits que quelques pixels.
const MIN_BLOCK_ZOOM: f64 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub projection: Projection,
    /// Lieu au centre de l'écran, dans le monde.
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
#[derive(Debug, Clone, PartialEq)]
pub struct VisibleTile {
    pub id: TileId,
    /// Facettes par côté, et leurs coins : voir [`crate::tile::TileShape`].
    pub cells: usize,
    pub points: Vec<[f64; 2]>,
}

impl VisibleTile {
    /// Tuile droite, d'une seule facette.
    pub fn flat(id: TileId, [x0, y0]: [f64; 2], [x1, y1]: [f64; 2]) -> Self {
        Self {
            id,
            cells: 1,
            points: vec![[x0, y0], [x1, y0], [x0, y1], [x1, y1]],
        }
    }

    /// Position locale d'un point de la tuile, donné entre 0 et 1 depuis son coin nord-ouest.
    pub fn at(&self, uv: [f64; 2]) -> [f64; 2] {
        let last = self.cells - 1;
        let cell = uv.map(|v| ((v * self.cells as f64) as usize).min(last));
        let [u, v] = [0, 1].map(|k| uv[k] * self.cells as f64 - cell[k] as f64);
        let corner = |i, j| self.points[(cell[1] + j) * (self.cells + 1) + cell[0] + i];
        // Aux coins, la valeur exacte : deux tuiles voisines doivent s'y rejoindre.
        let mix = |a: [f64; 2], b: [f64; 2], t: f64| match t {
            0.0 => a,
            1.0 => b,
            _ => [0, 1].map(|k| a[k] + (b[k] - a[k]) * t),
        };
        let north = mix(corner(0, 0), corner(1, 0), u);
        let south = mix(corner(0, 1), corner(1, 1), u);
        mix(north, south, v)
    }
}

/// Plus près, un lieu est derrière l'observateur.
const NEAREST: f64 = 0.05;
/// Longueur d'un trait, en pixels, en deçà de laquelle la perspective ne se remarque pas.
const FORESHORTENED: f64 = 32.0;

/// Place à l'écran de beaucoup de lieux, pour une même vue.
#[derive(Debug, Clone, Copy)]
pub struct Sight {
    center: [u32; 2],
    fixed_size: f64,
    matrix: [[f64; 4]; 4],
    half: [f64; 2],
}

impl Sight {
    /// `at` : voir [`Projection::to_fixed`]. `copy` : voir [`GroundView::copies`]. `None` : ce lieu
    /// est derrière l'observateur.
    pub fn place(&self, at: [u32; 2], copy: i32) -> Option<[f64; 2]> {
        let seen = self.project(at.map(f64::from), copy);
        (seen[2] > NEAREST).then(|| self.screen(seen))
    }

    /// Vers la droite, vers le haut, et distance à l'observateur : trois nombres qui changent
    /// régulièrement le long d'un trait au sol.
    fn project(&self, at: [f64; 2], copy: i32) -> [f64; 3] {
        let unit = self.fixed_size / 32f64.exp2();
        let from_center = |k: usize| (at[k] - f64::from(self.center[k])) * unit;
        let ground = [
            from_center(0) + f64::from(copy) * self.fixed_size,
            from_center(1),
        ];
        let [right, down, _, origin] = &self.matrix;
        [0, 1, 3].map(|k| right[k] * ground[0] + down[k] * ground[1] + origin[k])
    }

    fn screen(&self, [x, y, distance]: [f64; 3]) -> [f64; 2] {
        [
            self.half[0] * (1.0 + x / distance),
            self.half[1] * (1.0 - y / distance),
        ]
    }

    /// Partie d'un trait au sol dans un cadre de l'écran (gauche, haut, droite, bas). `each` reçoit,
    /// s'il y passe, des points assez serrés pour que la perspective n'y change rien : la part du
    /// trait où chacun se trouve, et sa place à l'écran.
    pub fn stretch(
        &self,
        [a, b]: [[u32; 2]; 2],
        copy: i32,
        [left, top, right, bottom]: [f64; 4],
        mut each: impl FnMut(f64, [f64; 2]),
    ) {
        let [a, b] = [a, b].map(|at| self.project(at.map(f64::from), copy));
        let [wide, high] = self.half;
        // Positif du bon côté de chaque bord.
        let inside = |[x, y, distance]: [f64; 3]| {
            [
                distance - NEAREST,
                wide * (distance + x) - left * distance,
                right * distance - wide * (distance + x),
                high * (distance - y) - top * distance,
                bottom * distance - high * (distance - y),
            ]
        };
        let (mut from, mut to) = (0.0f64, 1.0f64);
        for (start, end) in inside(a).into_iter().zip(inside(b)) {
            match (start >= 0.0, end >= 0.0) {
                (true, true) => {}
                (false, false) => return,
                (false, true) => from = from.max(start / (start - end)),
                (true, false) => to = to.min(start / (start - end)),
            }
        }
        if from >= to {
            return;
        }
        let at = |part: f64| [0, 1, 2].map(|k| a[k] + part * (b[k] - a[k]));
        let ends = [from, to].map(at);
        let flat = (ends[0][2] - ends[1][2]).abs() < 1e-3 * ends[0][2];
        let count = if flat {
            1.0
        } else {
            let [start, end] = ends.map(|end| self.screen(end));
            let length = (end[0] - start[0]).hypot(end[1] - start[1]);
            (length / FORESHORTENED).ceil().clamp(1.0, 256.0)
        };
        for step in 0..=count as u32 {
            let part = from + f64::from(step) / count * (to - from);
            each(part, self.screen(at(part)));
        }
    }
}

/// Ce qu'il faut à la carte graphique pour placer des données autour du centre de la vue.
#[derive(Debug, Clone, PartialEq)]
pub struct GroundView {
    /// Centre de la vue, voir [`Projection::to_fixed`].
    pub center: [u32; 2],
    /// Côté du carré que couvrent ces entiers, en pixels logiques.
    pub fixed_size: f64,
    /// Le monde se répète d'est en ouest : copies visibles, 0 étant celle du centre.
    pub copies: Range<i32>,
    pub viewport: Viewport,
    /// Zone de sol visible, en positions locales.
    ground: [[f64; 2]; 4],
    /// Force de la perspective vers l'horizon : nulle à plat.
    slope: f64,
    /// Direction de l'observateur, au sol.
    pub toward: [f64; 2],
    /// Hauteur à l'écran d'un carré du sol, au centre de la vue : 1 à plat.
    pub flatness: f64,
    /// Éloignement du bas de l'écran : rien de visible n'est plus près.
    pub nearest: f64,
}

impl GroundView {
    /// `matrix` : celle de la caméra, voir [`Camera::matrix`].
    pub fn sight(&self, matrix: &[[f32; 4]; 4]) -> Sight {
        Sight {
            center: self.center,
            fixed_size: self.fixed_size,
            matrix: matrix.map(|column| column.map(f64::from)),
            half: [self.viewport.width / 2.0, self.viewport.height / 2.0],
        }
    }

    /// Éloignement du coin d'un rectangle local le plus proche de l'observateur, 1 étant celui
    /// du centre de l'écran.
    fn distance(&self, min: [f64; 2], max: [f64; 2]) -> f64 {
        let near =
            [0, 1].map(|k| self.toward[k] * if self.toward[k] > 0.0 { max[k] } else { min[k] });
        (1.0 - self.slope * (near[0] + near[1])).max(self.nearest)
    }

    /// Emprise en positions locales, pour une copie du monde, avec ce qui en dépasse.
    fn local(&self, area: FixedArea, copy: i32, margin: f64) -> [[f64; 2]; 2] {
        let unit = self.fixed_size / 32f64.exp2();
        let local = |corner: [u32; 2], margin: f64| {
            let shift = [f64::from(copy) * self.fixed_size, 0.0];
            [0, 1].map(|k| {
                let from_center = f64::from(corner[k]) - f64::from(self.center[k]);
                from_center * unit + shift[k] + margin
            })
        };
        [local(area.min, -margin), local(area.max, margin)]
    }

    /// Pixels de l'écran que mesure au plus une unité entière dans cette emprise, pour une copie
    /// du monde. `None` : l'emprise n'est pas à l'écran.
    pub fn unit_size(&self, area: FixedArea, copy: i32) -> Option<f64> {
        let unit = self.fixed_size / 32f64.exp2();
        let [min, max] = self.local(area, copy, SYMBOL_MARGIN);
        overlaps(min, max, &self.ground)
            .then(|| unit * self.viewport.scale / self.distance(min, max))
    }

    /// Vrai si l'emprise, ou ce qui en dépasse au sol, est à l'écran. `margin` : en pixels
    /// logiques.
    pub fn reaches(&self, area: FixedArea, copy: i32, margin: f64) -> bool {
        let [min, max] = self.local(area, copy, margin);
        overlaps(min, max, &self.ground)
    }
}

/// Emprise en entiers, voir [`Projection::to_fixed`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixedArea {
    pub min: [u32; 2],
    pub max: [u32; 2],
}

impl FixedArea {
    pub fn point(place: [u32; 2]) -> Self {
        Self {
            min: place,
            max: place,
        }
    }

    pub fn union(self, other: Self) -> Self {
        Self {
            min: [0, 1].map(|k| self.min[k].min(other.min[k])),
            max: [0, 1].map(|k| self.max[k].max(other.max[k])),
        }
    }

    pub fn overlaps(self, other: Self) -> bool {
        (0..2).all(|k| self.min[k] <= other.max[k] && other.min[k] <= self.max[k])
    }
}

impl Default for Camera {
    fn default() -> Self {
        Self::new(Projection::default())
    }
}

/// Vue de la carte telle qu'un projet la retient, en degrés.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct View {
    /// Longitude et latitude au centre de l'écran.
    pub center: [f64; 2],
    pub zoom: f64,
    pub bearing: f64,
    pub pitch: f64,
}

impl Camera {
    /// Vue de départ : la France métropolitaine.
    pub fn new(projection: Projection) -> Self {
        Self {
            projection,
            center: projection.to_world(2.5, 46.6),
            zoom: 5.5,
            bearing: 0.0,
            pitch: 0.0,
        }
    }

    /// Vue à retenir. `None` : le centre de l'écran n'est nulle part sur Terre.
    pub fn view(&self) -> Option<View> {
        let (lon, lat) = self.projection.lon_lat(self.center)?;
        Some(View {
            center: [lon, lat],
            zoom: self.zoom,
            bearing: self.bearing.to_degrees(),
            pitch: self.pitch.to_degrees(),
        })
    }

    /// Reprend une vue retenue. Un lieu impossible ramène à la vue de départ.
    pub fn from_view(projection: Projection, view: View) -> Self {
        let mut camera = Self::new(projection);
        let [lon, lat] = view.center;
        if projection.contains(lon, lat) {
            camera.center = projection.to_world(lon, lat);
            camera.zoom = camera.limit(view.zoom);
            camera.bearing = view.bearing.to_radians();
            camera.pitch = view.pitch.to_radians().clamp(0.0, MAX_PITCH);
        }
        camera
    }

    /// Change la projection de la carte, en gardant le même lieu au centre et la même échelle.
    /// Si ce lieu n'existe pas dans la nouvelle projection, on revient à la vue de départ.
    pub fn switch(&mut self, view: Viewport, projection: Projection) {
        let place = self.projection.lon_lat(self.center);
        match place.filter(|(lon, lat)| projection.contains(*lon, *lat)) {
            Some((lon, lat)) => {
                let before = self.projection.ground_size(self.center);
                self.projection = projection;
                self.center = projection.to_world(lon, lat);
                let after = projection.ground_size(self.center);
                self.zoom = self.limit(self.zoom + (after / before).log2());
            }
            None => *self = Self::new(projection),
        }
        self.constrain(view);
    }

    /// Zoom permis le plus proche. Au plus faible, toute la carte tient à l'écran.
    fn limit(&self, zoom: f64) -> f64 {
        let min = if self.projection.repeats() { 2.0 } else { 0.5 };
        zoom.clamp(min, MAX_ZOOM)
    }

    /// Côté du monde, en pixels logiques.
    fn world_size(&self) -> f64 {
        TILE_SIZE * self.zoom.exp2()
    }

    /// Mètres au sol par pixel logique, en un lieu fixe : seul le zoom la change, pas les
    /// déplacements. Ce lieu est le même dans toutes les projections, qui se comparent donc.
    pub fn scale(&self) -> f64 {
        let place = self.projection.to_world(3.0, 46.5);
        self.projection.ground_size(place) / self.world_size()
    }

    /// Mètres au sol par pixel logique, au centre de la vue. Valable à plat seulement.
    pub fn meters_per_pixel(&self) -> f64 {
        self.projection.ground_size(self.center) / self.world_size()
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

    /// Inverse de [`Self::screen_to_world`]. `None` : ce lieu est derrière l'observateur.
    pub fn world_to_screen(&self, view: Viewport, world: [f64; 2]) -> Option<[f64; 2]> {
        let size = self.world_size();
        let [x, y] = [0, 1].map(|k| (world[k] - self.center[k]) * size);
        let (sin, cos) = self.bearing.sin_cos();
        let [right, forward] = [x * cos + y * sin, y * cos - x * sin];
        let (sin, cos) = self.pitch.sin_cos();
        let distance = 1.0 - self.perspective(view) * sin * forward;
        (distance > 0.05).then(|| {
            [
                view.width / 2.0 + right / distance,
                view.height / 2.0 + forward * cos / distance,
            ]
        })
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

    /// Longitude et latitude (degrés, WGS 84) à cet endroit de l'écran. Rien en dehors de la carte.
    pub fn lon_lat_at(&self, view: Viewport, position: [f64; 2]) -> Option<(f64, f64)> {
        self.projection
            .lon_lat(self.screen_to_world(view, position))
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
        self.zoom = self.limit(self.zoom + delta);
        self.place(view, fixed, anchor);
        self.constrain(view);
    }

    /// On ne sort pas de la carte au nord ni au sud. D'est en ouest, elle se répète ; sinon,
    /// son centre reste à l'écran.
    /// La marge se réduit avec l'inclinaison : en 3D, seul le centre doit rester dans le monde.
    pub fn constrain(&mut self, view: Viewport) {
        let WorldBounds { min, max } = self.projection.extent();
        self.center[0] = if self.projection.repeats() {
            self.center[0].rem_euclid(1.0)
        } else {
            self.center[0].clamp(min[0], max[0])
        };
        let half = view.height / 2.0 / self.world_size() * (1.0 - self.pitch / MAX_PITCH);
        self.center[1] = if half >= (max[1] - min[1]) / 2.0 {
            (min[1] + max[1]) / 2.0
        } else {
            self.center[1].clamp(min[1] + half, max[1] - half)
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
        let most = if size == [0.0; 2] {
            MAX_FIT_ZOOM
        } else {
            MAX_FIT
        };
        // Pixels par unité ; infini pour un point seul, d'où la limite de zoom.
        let scale = ((right - left).max(1.0) / width).min((bottom - top).max(1.0) / height);
        // En 3D, le premier plan est agrandi : on recule un peu.
        let margin = 0.6 * self.pitch / MAX_PITCH;
        self.zoom = self.limit(((scale / TILE_SIZE).log2() - margin).min(most));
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
        if !self.projection.repeats() {
            return 0..1;
        }
        let xs = ground.map(|[x, _]| self.center[0] + x / self.world_size());
        let first = xs.into_iter().fold(f64::INFINITY, f64::min).floor();
        let last = xs.into_iter().fold(f64::NEG_INFINITY, f64::max).ceil();
        first as i32..last as i32
    }

    pub fn sight(&self, view: Viewport) -> Sight {
        self.ground_view(view).sight(&self.matrix(view))
    }

    pub fn ground_view(&self, view: Viewport) -> GroundView {
        let ground = self.visible_ground(view);
        let slope = self.perspective(view) * self.pitch.sin();
        GroundView {
            ground,
            slope,
            toward: [-self.bearing.sin(), self.bearing.cos()],
            flatness: self.pitch.cos(),
            nearest: 1.0 - slope * self.bottom_of_ground(view),
            center: self.projection.to_fixed(self.center),
            fixed_size: self.world_size() * self.projection.fixed_size(),
            copies: self.visible_copies(&ground),
            viewport: view,
        }
    }

    /// Tuiles qui couvrent l'écran, les plus proches du centre en premier.
    /// En vue inclinée, elles sont moins détaillées au loin.
    pub fn visible_tiles(
        &self,
        view: Viewport,
        tiling: &Tiling,
        shapes: &mut TileShapes,
    ) -> Vec<VisibleTile> {
        let size = self.world_size();
        let seen = self.ground_view(view);
        let detail = self.zoom + tiling.shift(view.scale);
        let roots = tiling.roots(self.projection);
        let first = roots.first().map_or(0, |id| id.z);
        let [least, most] = tiling.zooms.map(|z| f64::from(z.max(first)));
        // Loin de la France, le Lambert 93 agrandit les tuiles : il en faut de plus détaillées.
        // On compte en niveaux entiers, pour ne pas en mélanger deux autour du centre de la vue.
        // Le découpage d'un service a ses propres tailles, qui tombent entre deux zooms de la carte.
        let stretch = tiling.stretch(self.projection, self.center).log2();
        let detail = detail
            + if tiling.grid.is_some() {
                stretch
            } else {
                stretch.round()
            };

        let mut tiles: Vec<(f64, VisibleTile)> = Vec::new();
        // On part du monde entier et on découpe en quatre tant que le détail est insuffisant.
        let mut stack: Vec<(i32, TileId)> = (seen.copies.clone())
            .flat_map(|copy| roots.iter().map(move |id| (copy, *id)))
            .collect();
        while let Some((copy, id)) = stack.pop() {
            if !tiling.reaches(id) {
                continue;
            }
            let shape = shapes.get(self.projection, tiling.grid, id);
            let local = |[x, y]: [f64; 2]| {
                [
                    (f64::from(copy) + x - self.center[0]) * size,
                    (y - self.center[1]) * size,
                ]
            };
            let (min, max) = (local(shape.bounds.min), local(shape.bounds.max));
            if !overlaps(min, max, &seen.ground) {
                continue;
            }
            let distance = seen.distance(min, max);
            let wanted =
                (detail - distance.log2()).round() + (shape.stretch.log2() - stretch).round();
            if wanted < least - TOO_FAR {
                continue;
            }
            let wanted = wanted.max(least).min(most);
            if f64::from(id.z) < wanted {
                stack.extend(id.children().map(|child| (copy, child)));
            } else {
                let from_center = (min[0] + max[0]).hypot(min[1] + max[1]);
                let tile = VisibleTile {
                    id,
                    cells: shape.cells,
                    points: shape.points.iter().map(|p| local(*p)).collect(),
                };
                tiles.push((from_center, tile));
            }
        }
        tiles.sort_by(|a, b| a.0.total_cmp(&b.0));
        tiles.into_iter().map(|(_, tile)| tile).collect()
    }

    /// Place d'un endroit du monde dans le découpage d'un service, en tuiles du niveau 0, et largeur
    /// d'un pixel de l'écran dans la même unité. `None` : il n'a pas d'images là.
    pub fn place_in(&self, tiling: &Tiling, world: [f64; 2]) -> Option<([f64; 2], f64)> {
        let (lon, lat) = self.projection.lon_lat(world)?;
        let place = match &tiling.grid {
            Some(grid) => grid.find(lon, lat)?,
            None => crate::projection::lon_lat_to_mercator(lon, lat),
        };
        let inside = tiling.within.is_none_or(|[west, north, east, south]| {
            (west..east).contains(&place[0]) && (north..south).contains(&place[1])
        });
        let pixel = 1.0 / (self.world_size() * tiling.stretch(self.projection, world));
        inside.then_some((place, pixel))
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
        // Les blocs sont décrits en Web Mercator.
        let place = |world: [f64; 2]| {
            let (lon, lat) = mercator_to_lon_lat(world);
            self.projection.to_world(lon, lat)
        };
        blocks
            .iter()
            .map(|b| {
                let mercator = Projection::WebMercator.ground_size(b.min);
                let (min, max) = (place(b.min), place(b.max));
                let height = b.height * mercator / self.projection.ground_size(min);
                // Le monde se répète : on prend la copie la plus proche.
                let turn = if self.projection.repeats() {
                    (min[0] - self.center[0]).round()
                } else {
                    0.0
                };
                LocalBlock {
                    min: local(min, turn),
                    max: local(max, turn),
                    height: height * size,
                    color: b.color,
                }
            })
            .collect()
    }
}

/// Vrai si le rectangle et le quadrilatère convexe se recouvrent, un simple contact exclu.
/// Ils sont séparés s'il existe une droite entre eux, parallèle à l'un de leurs côtés.
pub(crate) fn overlaps(min: [f64; 2], max: [f64; 2], quad: &[[f64; 2]; 4]) -> bool {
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
        let target = camera.limit(camera.zoom + self.remaining + delta);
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

    /// Inclinaison à atteindre.
    pub fn pitch(&self) -> f64 {
        self.to[1]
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
    use crate::crs::Crs;
    use crate::grid::Grid;
    use crate::projection::lon_lat_to_mercator as lon_lat_to_world;

    const VIEW: Viewport = Viewport {
        width: 1280.0,
        height: 800.0,
        scale: 1.0,
    };

    fn close(a: f64, b: f64, tolerance: f64) -> bool {
        (a - b).abs() < tolerance
    }

    #[test]
    fn a_saved_view_comes_back() {
        for projection in [
            Projection::WebMercator,
            Projection::Wgs84,
            Projection::Lambert93,
        ] {
            let camera = Camera {
                center: projection.to_world(5.4, 43.9),
                zoom: 13.7,
                bearing: -1.2,
                pitch: 0.8,
                ..Camera::new(projection)
            };
            let view = camera.view().unwrap();
            assert!(close(view.center[0], 5.4, 1e-9) && close(view.center[1], 43.9, 1e-9));
            let back = Camera::from_view(projection, view);
            assert!((0..2).all(|k| close(back.center[k], camera.center[k], 1e-12)));
            assert!(close(back.bearing, camera.bearing, 1e-12));
            assert!(close(back.pitch, camera.pitch, 1e-12));
            assert_eq!(back.zoom, camera.zoom);

            // Un fichier retouché à la main ne mène jamais hors de la carte.
            let wrong = View {
                center: [5.4, 120.0],
                ..view
            };
            assert_eq!(
                Camera::from_view(projection, wrong),
                Camera::new(projection)
            );
            let far = View {
                zoom: 99.0,
                pitch: 170.0,
                ..view
            };
            let far = Camera::from_view(projection, far);
            assert_eq!((far.zoom, far.pitch), (MAX_ZOOM, MAX_PITCH));
        }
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

    fn tiles(camera: &Camera, view: Viewport) -> Vec<VisibleTile> {
        camera.visible_tiles(view, &Tiling::default(), &mut TileShapes::default())
    }

    #[test]
    fn a_service_is_asked_only_for_what_it_has() {
        let mut camera = Camera {
            zoom: 10.0,
            ..Camera::default()
        };
        let mut zooms = |zoom: f64, tiling: Tiling| {
            camera.zoom = zoom;
            let tiles = camera.visible_tiles(VIEW, &tiling, &mut TileShapes::default());
            let mut zooms: Vec<u8> = tiles.iter().map(|tile| tile.id.z).collect();
            zooms.dedup();
            zooms
        };
        let own = Tiling {
            zooms: [6, 12],
            ..Tiling::default()
        };
        assert_eq!(zooms(10.0, own), [10]);
        assert_eq!(zooms(18.0, own), [12]);
        // Un peu trop loin, il reste ses images les plus grossières ; beaucoup trop, plus rien.
        assert_eq!(zooms(4.0, own), [6]);
        assert!(zooms(3.0, own).is_empty());
        // Des images deux fois plus grandes : un niveau de moins.
        assert_eq!(zooms(10.0, Tiling { side: 512, ..own }), [9]);
    }

    /// Découpages relevés sur de vrais services, avec ce qu'ils couvrent, en degrés.
    fn own_tilings() -> [Tiling; 4] {
        let tiling = |code, corner, pixel: f64, zooms, region| {
            let crs = Crs::from_code(code).unwrap();
            let grid = Grid {
                crs,
                corner,
                span: [pixel * 256.0; 2],
            };
            Tiling {
                zooms,
                within: grid.cover(region),
                grid: Some(grid),
                ..Tiling::default()
            }
        };
        let france = [-5.5, 41.0, 10.0, 51.5];
        let world = [-180.0, -90.0, 180.0, 90.0];
        [
            tiling(2154, [0.0, 12e6], 209_715.2, [6, 20], france),
            tiling(4326, [-180.0, 90.0], 0.703_125, [0, 19], world),
            // Celui de la Suisse : incliné par rapport au nord, sur les deux autres cartes.
            tiling(
                2056,
                [2_420_000.0, 1_350_000.0],
                4000.0,
                [0, 15],
                [5.9, 45.8, 10.5, 47.9],
            ),
            tiling(3857, [-1e6, 7e6], 2000.0, [2, 14], france),
        ]
    }

    #[test]
    fn a_service_can_have_its_own_tiles() {
        let projections = [
            Projection::WebMercator,
            Projection::Wgs84,
            Projection::Lambert93,
        ];
        let places = [(6.6, 46.4), (7.5, 47.2)];
        for tiling in own_tilings() {
            let grid = tiling.grid.unwrap();
            for (projection, (lon, lat)) in projections
                .into_iter()
                .flat_map(|projection| places.map(|place| (projection, place)))
            {
                for (zoom, pitch) in [(8.0, 0.0), (11.3, 0.0), (15.6, 0.0), (12.0, MAX_PITCH)] {
                    let camera = Camera {
                        center: projection.to_world(lon, lat),
                        zoom,
                        bearing: 0.3,
                        pitch,
                        projection,
                    };
                    let mut shapes = TileShapes::default();
                    let tiles = camera.visible_tiles(VIEW, &tiling, &mut shapes);
                    let case = format!("{} sur {projection:?}, zoom {zoom}", grid.crs.code());
                    assert!(
                        !tiles.is_empty() && tiles.len() < 150,
                        "{case} : {}",
                        tiles.len()
                    );
                    // Chaque point de l'écran a sa tuile, et elle est posée au bon endroit.
                    for position in [[640.0, 400.0], [200.0, 300.0], [1100.0, 700.0]] {
                        let ground = camera.screen_to_ground(VIEW, position);
                        let world = camera.screen_to_world(VIEW, position);
                        let (lon, lat) = projection.lon_lat(world).unwrap();
                        let place = grid.find(lon, lat).unwrap();
                        let [west, north, east, south] = tiling.within.unwrap();
                        let [x, y] = place;
                        if !((west..east).contains(&x) && (north..south).contains(&y)) {
                            continue;
                        }
                        let over = tiles.iter().filter_map(|tile| {
                            let n = f64::from(tile.id.z).exp2();
                            let uv = [x * n - f64::from(tile.id.x), y * n - f64::from(tile.id.y)];
                            uv.iter()
                                .all(|v| (0.0..1.0).contains(v))
                                .then_some((tile, uv))
                        });
                        let over: Vec<_> = over.collect();
                        assert_eq!(over.len(), 1, "{case} : une tuile et une seule");
                        let (tile, uv) = over[0];
                        let [dx, dy] = [0, 1].map(|k| tile.at(uv)[k] - ground[k]);
                        assert!(dx.hypot(dy) < 1.0, "{case} : décalée de {dx} et {dy}");
                        // À plat, ses 256 pixels en couvrent à peu près autant à l'écran.
                        let [a, b] = [[0.0, 0.5], [1.0, 0.5]].map(|uv| tile.at(uv));
                        let width = (b[0] - a[0]).hypot(b[1] - a[1]);
                        let limited = tiling.zooms.contains(&tile.id.z);
                        let fits = (175.0..375.0).contains(&width);
                        assert!(pitch > 0.0 || limited || fits, "{case} : {width} pixels");
                    }
                }
            }
        }
    }

    #[test]
    fn an_example_is_taken_where_the_service_has_images() {
        let [lambert, ..] = own_tilings();
        // Avignon est dans la région : la tuile de cet endroit, à peu près au zoom de la carte.
        let here = lambert.sample((4.8, 43.95), 12.0);
        let n = f64::from(here.z).exp2();
        let [x, y] = lambert.grid.unwrap().find(4.8, 43.95).unwrap();
        assert_eq!([here.x, here.y], [x, y].map(|v| (v * n) as u32));
        assert_eq!(here.z, 12);
        // New York n'y est pas : une tuile large, au milieu de la France.
        let away = lambert.sample((-74.0, 40.7), 12.0);
        assert_eq!(away.z, 6);
        assert!(lambert.reaches(away));
        // Le découpage du web ne change pas.
        let web = Tiling::default();
        assert_eq!(web.sample((4.8, 43.95), 12.2), TileId::new(12, 2102, 1490));
        assert_eq!(web.sample((200.0, 89.0), 3.0), TileId::new(3, 7, 0));
        // Il peut n'avoir d'images que dans une région.
        let some = Tiling {
            within: Some([0.5, 0.25, 0.75, 0.5]),
            ..web
        };
        assert!(some.reaches(TileId::new(0, 0, 0)) && some.reaches(TileId::new(2, 2, 1)));
        assert!(!some.reaches(TileId::new(2, 1, 1)) && !some.reaches(TileId::new(2, 2, 2)));
    }

    /// Nombre de tuiles sous un point de l'écran.
    fn tiles_under(camera: &Camera, tiles: &[VisibleTile], position: [f64; 2]) -> usize {
        let [x, y] = camera.screen_to_ground(VIEW, position);
        tiles
            .iter()
            .filter(|t| {
                let ([x0, y0], [x1, y1]) = (t.at([0.0, 0.0]), t.at([1.0, 1.0]));
                (x0..x1).contains(&x) && (y0..y1).contains(&y)
            })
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
                projection: Projection::WebMercator,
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
    fn a_place_is_found_back_on_the_screen() {
        for (bearing, pitch) in [(0.0, 0.0), (1.2, 0.4), (-2.5, MAX_PITCH)] {
            let camera = Camera {
                bearing,
                pitch,
                ..Camera::default()
            };
            for position in [[0.0, 0.0], [1000.0, 30.0], [420.0, 700.0]] {
                let world = camera.screen_to_world(VIEW, position);
                let [x, y] = camera.world_to_screen(VIEW, world).unwrap();
                assert!((x - position[0]).hypot(y - position[1]) < 1e-6);
            }
        }
        // En 3D, un lieu loin derrière l'observateur n'est nulle part à l'écran.
        let camera = Camera {
            pitch: MAX_PITCH,
            zoom: 12.0,
            ..Camera::default()
        };
        let behind = [camera.center[0], camera.center[1] + 0.1];
        assert_eq!(camera.world_to_screen(VIEW, behind), None);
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
            let tiles = tiles(&camera, VIEW);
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
        let levels: HashSet<u8> = tiles(&far, VIEW).iter().map(|t| t.id.z).collect();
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
            zoom: 2.0,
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
            let tiles = tiles(&camera, VIEW);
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
        assert_eq!(tiles(&camera, VIEW)[0].id.z, 6);
        assert_eq!(tiles(&camera, retina)[0].id.z, 7);
    }

    #[test]
    fn world_repeats_across_the_antimeridian() {
        let camera = Camera {
            center: lon_lat_to_world(180.0, 0.0),
            zoom: 4.0,
            ..Camera::default()
        };
        let tiles = tiles(&camera, VIEW);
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
        // Une parcelle de quelques mètres se voit mieux de plus près.
        let small = WorldBounds {
            min: point.min,
            max: point.min.map(|x| x + 2e-7),
        };
        camera.fit(VIEW, small, area);
        assert_eq!(camera.zoom, MAX_FIT);
    }

    const PROJECTIONS: [Projection; 3] = [
        Projection::WebMercator,
        Projection::Wgs84,
        Projection::Lambert93,
    ];

    /// Chaque endroit de l'écran montre le bon morceau de la bonne tuile.
    #[test]
    fn tiles_are_in_the_right_place_in_every_projection() {
        let corsica = (8.7, 42.0);
        for projection in PROJECTIONS {
            for ((lon, lat), zoom, bearing, pitch) in [
                (corsica, 0.5, 0.0, 0.0),
                (corsica, 2.0, 0.0, 0.0),
                (corsica, 4.4, 0.0, 0.0),
                (corsica, 6.2, 0.7, 0.0),
                (corsica, 9.5, 0.0, MAX_PITCH),
                (corsica, 14.0, 2.0, 0.5),
                // La Réunion, Ushuaïa, la Nouvelle-Calédonie, le détroit de Béring.
                ((55.5, -21.1), 3.0, 0.0, MAX_PITCH),
                ((-68.3, -54.8), 7.5, 0.0, 0.0),
                ((166.4, -22.3), 11.5, 1.0, MAX_PITCH),
                ((-179.0, 66.0), 5.0, 0.0, 0.0),
            ] {
                let mut camera = Camera {
                    center: projection.to_world(lon, lat),
                    zoom,
                    bearing,
                    pitch,
                    projection,
                };
                camera.constrain(VIEW);
                let tiles = tiles(&camera, VIEW);
                assert!(tiles.len() < 150, "{projection:?} {zoom} : {}", tiles.len());
                for i in 0..=16 {
                    for j in 0..=10 {
                        let position = [f64::from(i) * 80.0, f64::from(j) * 80.0];
                        let Some((lon, lat)) = camera.lon_lat_at(VIEW, position) else {
                            continue;
                        };
                        if lat.abs() > 85.0 {
                            continue; // le fond de carte s'arrête là
                        }
                        let world = lon_lat_to_world(lon, lat);
                        let ground = camera.screen_to_ground(VIEW, position);
                        let error = tiles
                            .iter()
                            .filter_map(|tile| {
                                let n = f64::from(tile.id.z).exp2();
                                let u = world[0] * n - f64::from(tile.id.x);
                                let v = world[1] * n - f64::from(tile.id.y);
                                let inside = (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v);
                                let [x, y] = tile.at([u.clamp(0.0, 1.0), v.clamp(0.0, 1.0)]);
                                inside.then(|| (x - ground[0]).hypot(y - ground[1]))
                            })
                            .fold(f64::INFINITY, f64::min);
                        assert!(
                            error < 0.35,
                            "{projection:?}, zoom {zoom}, {position:?} : {error} px"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn switching_projection_keeps_the_place_and_the_scale() {
        for from in PROJECTIONS {
            for to in PROJECTIONS {
                let mut camera = Camera {
                    center: from.to_world(5.4, 43.9),
                    zoom: 11.0,
                    ..Camera::new(from)
                };
                let scale = camera.meters_per_pixel();
                camera.switch(VIEW, to);
                assert_eq!(camera.projection, to);
                let (lon, lat) = camera.lon_lat_at(VIEW, [640.0, 400.0]).unwrap();
                assert!(close(lon, 5.4, 1e-9) && close(lat, 43.9, 1e-9));
                assert!(close(camera.meters_per_pixel() / scale, 1.0, 1e-6));
            }
        }
        // L'Antarctique n'est pas sur la carte en Lambert 93 : retour en France.
        let mut camera = Camera {
            center: lon_lat_to_world(55.5, -75.0),
            zoom: 9.0,
            ..Camera::default()
        };
        camera.switch(VIEW, Projection::Lambert93);
        assert_eq!(camera, Camera::new(Projection::Lambert93));
    }

    #[test]
    fn the_map_stays_on_screen_in_every_projection() {
        for projection in PROJECTIONS {
            for direction in [[1e6, 1e6], [-1e6, -1e6], [1e6, -1e6]] {
                let mut camera = Camera::new(projection);
                camera.pan(VIEW, [0.0, 0.0], direction);
                let extent = projection.extent();
                for k in 0..2 {
                    assert!((extent.min[k]..=extent.max[k]).contains(&camera.center[k]));
                }
            }
        }
        // En Lambert 93, la carte ne se répète pas.
        let camera = Camera {
            zoom: 0.5,
            ..Camera::new(Projection::Lambert93)
        };
        assert_eq!(camera.ground_view(VIEW).copies, 0..1);
    }

    #[test]
    fn what_is_off_screen_is_left_out() {
        let camera = Camera {
            center: [0.0, 0.5],
            zoom: 10.0,
            ..Camera::default()
        };
        let place = |x: f64, y: f64| {
            FixedArea::point(Projection::WebMercator.to_fixed([x.rem_euclid(1.0), y]))
        };
        let step = 1.0 / camera.world_size();
        let flat = camera.ground_view(VIEW);
        let unit = camera.world_size() / 32f64.exp2() * VIEW.scale;
        for (x, y, copy) in [(0.0, 0.0, 0), (100.0, -100.0, 0), (-100.0, 100.0, -1)] {
            let area = place(x * step, 0.5 + y * step);
            let size = flat.unit_size(area, copy);
            assert!(
                size.is_some_and(|s| (s / unit - 1.0).abs() < 1e-9),
                "{x} {y}"
            );
            assert_eq!(flat.unit_size(area, copy + 1), None, "autre copie du monde");
        }
        assert_eq!(flat.unit_size(place(0.25, 0.5), 0), None);
        assert_eq!(flat.unit_size(place(0.0, 0.25), 0), None);

        // En 3D, ce qui est en bas de l'écran est plus près, donc plus grand.
        let tilted = Camera {
            pitch: MAX_PITCH,
            ..camera
        };
        let seen = tilted.ground_view(VIEW);
        let size = |y: f64| seen.unit_size(place(0.0, 0.5 + y * step), 0).unwrap();
        assert!(size(200.0) > size(0.0) && size(0.0) > 1.3 * size(-600.0));
        // Une grande emprise compte pour son point le plus proche.
        let whole = place(0.0, 0.5 - 600.0 * step).union(place(0.0, 0.5 + 200.0 * step));
        assert_eq!(seen.unit_size(whole, 0), Some(size(200.0)));
    }

    #[test]
    fn the_scale_follows_the_zoom_alone() {
        let camera = Camera {
            center: Projection::WebMercator.to_world(2.4, 47.0),
            zoom: 9.0,
            ..Camera::default()
        };
        let moved = Camera {
            center: Projection::WebMercator.to_world(-30.0, -60.0),
            ..camera
        };
        assert_eq!(moved.scale(), camera.scale());
        let closer = Camera {
            zoom: 10.0,
            ..camera
        };
        assert!((camera.scale() / closer.scale() - 2.0).abs() < 1e-9);
        // Une autre projection, au même endroit et de même grandeur à l'écran.
        let near = camera.scale() / camera.meters_per_pixel() - 1.0;
        assert!(near.abs() < 0.02, "{near}");
        let mut lambert = camera;
        lambert.switch(VIEW, Projection::Lambert93);
        let near = camera.scale() / lambert.scale() - 1.0;
        assert!(near.abs() < 0.02, "{near}");
    }

    #[test]
    fn a_line_is_followed_only_where_it_shows() {
        let view = Viewport {
            width: 800.0,
            height: 600.0,
            scale: 1.0,
        };
        let frame = [0.0, 0.0, 800.0, 600.0];
        let mut camera = Camera {
            center: [0.5, 0.5],
            zoom: 4.0,
            ..Camera::default()
        };
        let world = |x: f64, y: f64| camera.projection.to_fixed([0.5 + x, 0.5 + y]);
        // D'ouest en est, à travers tout l'écran : il mesure 4 096 pixels par monde.
        let ends = [world(-0.25, 0.0), world(0.25, 0.0)];
        let follow = |camera: &Camera, ends| {
            let mut found = Vec::new();
            let sight = camera.sight(view);
            sight.stretch(ends, 0, frame, |part, at| found.push((part, at)));
            found
        };
        let [(first, west), (last, east)] = follow(&camera, ends)[..] else {
            panic!("deux bouts")
        };
        assert!((west[0]).abs() < 1e-3 && (east[0] - 800.0).abs() < 1e-3);
        assert!((first - (0.5 - 400.0 / 2048.0)).abs() < 1e-6 && (first + last - 1.0).abs() < 1e-6);
        assert!(follow(&camera, [world(-0.25, 0.2), world(0.25, 0.2)]).is_empty());

        // En 3D, vers l'horizon et derrière l'observateur : chaque point est à sa place exacte.
        camera.pitch = 1.0;
        let ends = [world(0.0, 0.5), world(0.02, -0.5)];
        let found = follow(&camera, ends);
        assert!(found.len() > 5, "{}", found.len());
        let sight = camera.sight(view);
        for (part, at) in found {
            let fixed = [0, 1].map(|k| {
                let [a, b] = ends.map(|end| f64::from(end[k]));
                (a + part * (b - a)).round() as u32
            });
            let expected = sight.place(fixed, 0).unwrap();
            assert!((at[0] - expected[0]).hypot(at[1] - expected[1]) < 1e-2);
            assert!((-1e-3..=600.001).contains(&at[1]), "{at:?}");
        }
    }
}
