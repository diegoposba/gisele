//! Choix des étiquettes que montre une vue : aucune n'en recouvre une autre, même entre couches.
//!
//! Ce choix se fait à l'écart de l'affichage. Entre deux choix, chaque texte suit son lieu. La zone
//! étudiée dépasse de l'écran : ce qui se passe au bord ne change rien au milieu.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

use gisele_core::camera::{Camera, Viewport};
use gisele_core::circles::{self, Share};
use gisele_core::crs::{Crs, Placer};
use gisele_core::labels::{Anchor, Anchors, Face, LabelStyle, Side, holds, outline};
use gisele_core::layer::VectorData;

use crate::letters::{AtlasPatch, Letters, Line, WIDEST_HALO, single};

/// Débord de la zone étudiée, en pixels.
const MARGIN: f64 = 160.0;
/// Entre un symbole et son texte, puis entre deux textes, en pixels.
const GAP: f32 = 4.0;
const SPACE: f32 = 2.0;
/// Moitié de la hauteur d'un texte, et place de sa ligne sous son milieu, par rapport à sa taille.
const HALF_HEIGHT: f32 = 0.55;
const BASELINE: f32 = 0.34;
/// Largeur que tout texte dépasse, par rapport à sa taille : un lieu sans cette place-là est écarté
/// sans même lire son texte.
const LEAST: f32 = 0.3;
/// Part de sa largeur estimée qu'un texte prend à coup sûr, une fois ses lettres rapprochées.
const SURE: f32 = 0.85;
/// Côtés d'un point, dans l'ordre où ils sont essayés.
const SIDES: [Side; 4] = [Side::Right, Side::Left, Side::Above, Side::Below];
/// Côté des cases où l'on cherche les textes voisins, puis les points à ne pas couvrir, en pixels.
const CELL: f32 = 64.0;
const DOT: f32 = 4.0;
/// Textes et contours gardés d'un choix à l'autre, au plus.
const KNOWN: usize = 20_000;

/// Texte de chaque entité, demandé seulement s'il y a la place de l'écrire.
#[derive(Clone)]
pub struct Wording(pub Arc<dyn Fn(u32) -> String + Send + Sync>);

impl fmt::Debug for Wording {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("Wording")
    }
}

impl PartialEq for Wording {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// Taille des symboles des points : leur texte se met à côté.
#[derive(Debug, Clone, Default)]
pub struct Symbols {
    /// Rayon commun, en pixels.
    pub radius: f32,
    /// Ou diamètre de chaque entité, et celui de la plus grande.
    pub shares: Option<(Arc<Vec<Share>>, f32)>,
}

impl PartialEq for Symbols {
    fn eq(&self, other: &Self) -> bool {
        let same = match (&self.shares, &other.shares) {
            (Some((a, x)), Some((b, y))) => Arc::ptr_eq(a, b) && x == y,
            (None, None) => true,
            _ => false,
        };
        same && self.radius == other.radius
    }
}

impl Symbols {
    fn radius(&self, owner: u32) -> f32 {
        let Some((shares, largest)) = &self.shares else {
            return self.radius;
        };
        let share = shares.get(owner as usize).copied().unwrap_or_default();
        circles::pixels(share, *largest) / 2.0
    }
}

/// Géométries d'une couche, pour savoir si un texte tient dans son polygone.
#[derive(Debug, Clone)]
pub struct Shapes {
    pub data: Arc<VectorData>,
    pub crs: Crs,
}

impl PartialEq for Shapes {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.data, &other.data) && self.crs == other.crs
    }
}

/// Étiquettes d'une couche.
#[derive(Debug, Clone)]
pub struct LayerLabels {
    pub layer: u32,
    pub style: LabelStyle,
    pub anchors: Arc<Anchors>,
    pub wording: Wording,
    pub symbols: Symbols,
    pub shapes: Shapes,
}

impl PartialEq for LayerLabels {
    fn eq(&self, other: &Self) -> bool {
        self.layer == other.layer
            && self.style == other.style
            && Arc::ptr_eq(&self.anchors, &other.anchors)
            && self.wording == other.wording
            && self.symbols == other.symbols
            && self.shapes == other.shapes
    }
}

/// Étiquettes de quelles couches, et pour quelle vue.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub camera: Camera,
    pub view: Viewport,
    /// De bas en haut : celles du dessus passent d'abord.
    pub layers: Vec<LayerLabels>,
}

/// Ce qui distingue une étiquette d'une autre, d'un choix au suivant : couche, entité, copie du
/// monde et côté.
pub type NameKey = (u32, u32, i32, Side);

/// Étiquette à dessiner.
#[derive(Debug, Clone, PartialEq)]
pub struct Name {
    pub layer: u32,
    pub owner: u32,
    pub copy: i32,
    pub side: Side,
    /// Lieu qu'elle nomme, voir `Projection::to_fixed`.
    pub at: [u32; 2],
    /// Début de sa ligne depuis ce lieu, en pixels.
    pub start: [f32; 2],
    pub line: Arc<Line>,
}

impl Name {
    pub fn key(&self) -> NameKey {
        (self.layer, self.owner, self.copy, self.side)
    }
}

/// Étiquettes choisies.
#[derive(Debug, Clone, Default)]
pub struct Naming {
    pub names: Vec<Name>,
    /// Aspect de chaque couche.
    pub styles: Vec<(u32, LabelStyle)>,
    /// Couches dont les étiquettes ont changé d'aspect, de texte ou de lieux.
    pub changed: Vec<u32>,
    /// Ce qui change dans l'image des lettres, à envoyer avant de dessiner.
    pub patch: Option<AtlasPatch>,
    /// Cette image a été vidée : les étiquettes d'avant ne peuvent plus se dessiner.
    pub cleared: bool,
}

/// Cadre à l'écran : gauche, haut, droite, bas.
type Frame = [f32; 4];

/// Cadres déjà pris.
struct Crowd {
    zone: Frame,
    columns: usize,
    cells: Vec<Vec<Frame>>,
    /// Vrai là où se trouve un point.
    dots: Vec<bool>,
    dot_columns: usize,
}

impl Crowd {
    fn new(view: Viewport) -> Self {
        let far = MARGIN as f32;
        let [width, height] = [view.width as f32, view.height as f32].map(|side| side + 2.0 * far);
        let count = |side: f32, step: f32| (side / step) as usize + 1;
        let columns = count(width, CELL);
        let dot_columns = count(width, DOT);
        Self {
            zone: [-far, -far, width - far, height - far],
            columns,
            cells: vec![Vec::new(); columns * count(height, CELL)],
            dots: vec![false; dot_columns * count(height, DOT)],
            dot_columns,
        }
    }

    fn contains(&self, [x, y]: [f32; 2]) -> bool {
        let [left, top, right, bottom] = self.zone;
        x >= left && x < right && y >= top && y < bottom
    }

    /// Cases que touche un cadre.
    fn cells(
        &self,
        frame: Frame,
        step: f32,
        columns: usize,
    ) -> impl Iterator<Item = usize> + use<> {
        let at = |k: usize| {
            let side = self.zone[k % 2 + 2] - self.zone[k % 2];
            ((frame[k] - self.zone[k % 2]).clamp(0.0, side) / step) as usize
        };
        let (across, down) = (at(0)..=at(2), at(1)..=at(3));
        down.flat_map(move |row| across.clone().map(move |column| row * columns + column))
    }

    fn is_free(&self, frame: Frame) -> bool {
        let apart = |other: &Frame| {
            other[0] >= frame[2]
                || other[2] <= frame[0]
                || other[1] >= frame[3]
                || other[3] <= frame[1]
        };
        self.cells(frame, CELL, self.columns)
            .all(|cell| self.cells[cell].iter().all(apart))
    }

    fn take(&mut self, frame: Frame) {
        for cell in self.cells(frame, CELL, self.columns) {
            self.cells[cell].push(frame);
        }
    }

    fn mark(&mut self, [x, y]: [f32; 2]) {
        let cell = self.cell([x, y]);
        self.dots[cell] = true;
    }

    /// Case d'un lieu, parmi celles de `dots`.
    fn cell(&self, [x, y]: [f32; 2]) -> usize {
        let mut cells = self.cells([x, y, x, y], DOT, self.dot_columns);
        cells.next().unwrap_or_default()
    }

    /// Vrai s'il n'y a pas de point sous un cadre.
    fn is_clear(&self, [left, top, right, bottom]: Frame) -> bool {
        // Les cases du bord dépassent du cadre : le point que l'on nomme peut s'y trouver.
        let inner = [left + DOT, top + DOT, right - DOT, bottom - DOT];
        let mut cells = self.cells(inner, DOT, self.dot_columns);
        !cells.any(|cell| self.dots[cell])
    }
}

/// Milieu d'un texte depuis son lieu.
fn middle(side: Side, radius: f32, width: f32, size: f32) -> [f32; 2] {
    let across = radius + GAP + width / 2.0;
    let along = radius + GAP / 2.0 + HALF_HEIGHT * size;
    match side {
        Side::Right | Side::Free => [across, 0.0],
        Side::Left => [-across, 0.0],
        Side::Above => [0.0, -along],
        Side::Below => [0.0, along],
        Side::Over => [0.0, 0.0],
    }
}

/// Place d'un lieu : où il est à l'écran, le rayon de son symbole et les réglages du texte.
struct Seat<'a> {
    at: [f32; 2],
    radius: f32,
    style: &'a LabelStyle,
}

impl Seat<'_> {
    /// Cadre d'un texte de cette largeur, contour compris.
    fn frame(&self, side: Side, width: f32) -> Frame {
        let size = self.style.size;
        let [x, y] = middle(side, self.radius, width, size);
        let around = SPACE + self.style.halo_width.min(WIDEST_HALO * size);
        let [half, tall] = [width / 2.0 + around, HALF_HEIGHT * size + around];
        let [x, y] = [self.at[0] + x, self.at[1] + y];
        [x - half, y - tall, x + half, y + tall]
    }
}

/// Textes déjà mis en forme dans une police.
#[derive(Default)]
struct Typeface {
    lines: HashMap<String, Arc<Line>>,
    widths: HashMap<char, f32>,
}

/// Contours d'un polygone, voir `Projection::to_fixed`.
type Rings = Arc<Vec<Vec<[u32; 2]>>>;

/// Lieu dans la zone étudiée : à quel exemplaire du monde il appartient, et où il est à l'écran.
type Seen<'a> = (&'a Anchor, i32, [f32; 2]);

/// Choisit les étiquettes d'une vue après l'autre.
pub struct Namer {
    letters: Letters,
    typefaces: HashMap<(String, Face), Typeface>,
    /// Largeur estimée du texte de chaque entité, par couche. `NaN` : pas encore lu. Négative : il
    /// n'y a rien à écrire.
    widths: HashMap<u32, Vec<f32>>,
    outlines: HashMap<(u32, u32), Rings>,
    /// Dernière demande, et ce qui en est sorti.
    last: Option<(Request, Vec<Name>)>,
}

impl Default for Namer {
    fn default() -> Self {
        Self::new()
    }
}

/// L'image des lettres est pleine.
struct Full;

impl Namer {
    /// Cherche les polices du système : cela prend un moment, la première fois.
    pub fn new() -> Self {
        Self {
            letters: Letters::new(),
            typefaces: HashMap::new(),
            widths: HashMap::new(),
            outlines: HashMap::new(),
            last: None,
        }
    }

    pub fn name(&mut self, request: Request) -> Naming {
        let last = self.last.take();
        let before = |layer: u32| {
            let layers = last.iter().flat_map(|(request, _)| &request.layers);
            layers.into_iter().find(move |own| own.layer == layer)
        };
        let changed: Vec<u32> = (request.layers.iter())
            .filter(|own| before(own.layer) != Some(own))
            .map(|own| own.layer)
            .collect();
        let moved = |own: &(u32, u32)| {
            let now = request.layers.iter().find(|layer| layer.layer == own.0);
            let then = before(own.0);
            now.zip(then).is_none_or(|(now, then)| {
                now.shapes != then.shapes || now.anchors.projection != then.anchors.projection
            })
        };
        self.outlines.retain(|own, _| !moved(own));
        let written =
            |own: &LayerLabels| (own.wording.clone(), own.style.font.clone(), own.style.face);
        self.widths.retain(|layer, _| {
            let now = request.layers.iter().find(|own| own.layer == *layer);
            now.is_some_and(|now| before(*layer).map(written) == Some(written(now)))
        });
        if self.outlines.len() > KNOWN {
            self.outlines.clear();
        }
        for typeface in self.typefaces.values_mut() {
            if typeface.lines.len() > KNOWN {
                typeface.lines.clear();
            }
        }
        let names = last.as_ref().map_or(&[][..], |(_, names)| names);
        // En se déplaçant seulement, ce qui se lit déjà reste en place.
        let still = last.as_ref().is_some_and(|(last, _)| {
            let of = |camera: &Camera| (camera.zoom, camera.bearing, camera.pitch);
            of(&last.camera) == of(&request.camera) && changed.is_empty()
        });
        let mut cleared = false;
        let names = self.choose(&request, names, still, false);
        let names = names.unwrap_or_else(|Full| {
            // Les lettres qui ne servent plus laissent leur place.
            cleared = true;
            self.letters.clear();
            (self.typefaces.values_mut()).for_each(|typeface| typeface.lines.clear());
            let again = self.choose(&request, &[], false, true);
            again.unwrap_or_default()
        });
        let styles = request.layers.iter();
        let styles = styles.map(|own| (own.layer, own.style.clone())).collect();
        self.last = Some((request, names.clone()));
        Naming {
            names,
            styles,
            changed,
            patch: self.letters.patch(),
            cleared,
        }
    }

    /// `before` : étiquettes du choix précédent. `still` : elles passent d'abord. `forced` : un
    /// texte pour lequel l'image des lettres n'a plus de place est laissé de côté.
    fn choose(
        &mut self,
        request: &Request,
        before: &[Name],
        still: bool,
        forced: bool,
    ) -> Result<Vec<Name>, Full> {
        let ground = request.camera.ground_view(request.view);
        let sight = request.camera.sight(request.view);
        let place = |anchor: [u32; 2], copy: i32| {
            let [x, y] = sight.place(anchor, copy)?;
            Some([x as f32, y as f32])
        };
        let mut crowd = Crowd::new(request.view);
        let mut names: Vec<Name> = Vec::new();
        let mut taken: HashSet<(u32, u32, i32)> = HashSet::new();
        if still {
            for name in before {
                let own = request.layers.iter().find(|own| own.layer == name.layer);
                let Some((own, at)) = own.zip(place(name.at, name.copy)) else {
                    continue;
                };
                let seat = Seat {
                    at,
                    radius: own.symbols.radius(name.owner),
                    style: &own.style,
                };
                let frame = seat.frame(name.side, name.line.width * own.style.size);
                if crowd.contains(at) && crowd.is_free(frame) {
                    crowd.take(frame);
                    taken.insert((name.layer, name.owner, name.copy));
                    names.push(name.clone());
                }
            }
        }
        let known: HashMap<_, _> = before
            .iter()
            .map(|name| ((name.layer, name.owner, name.copy), name.side))
            .collect();
        // Lieux dans la zone étudiée, couche par couche, celle du dessus d'abord.
        let seen: Vec<(&LayerLabels, Vec<Seen>)> = (request.layers.iter().rev())
            .filter(|own| own.anchors.projection == request.camera.projection)
            .map(|own| {
                let mut seen = Vec::new();
                for anchor in &own.anchors.list {
                    for copy in ground.copies.clone() {
                        let at = place(anchor.at, copy).filter(|at| crowd.contains(*at));
                        seen.extend(at.map(|at| (anchor, copy, at)));
                    }
                }
                (own, seen)
            })
            .collect();
        for (_, seen) in &seen {
            for (anchor, _, at) in seen {
                if anchor.side == 0.0 {
                    crowd.mark(*at);
                }
            }
        }
        // Pixels par unité entière, au plus : en 3D, ce qui est proche paraît plus grand.
        let unit = ground.fixed_size / 32f64.exp2() / ground.nearest.clamp(0.05, 1.0);
        for (own, seen) in seen {
            let style = &own.style;
            let size = style.size;
            // Cases où il n'y a déjà plus de place : de loin, des milliers de lieux s'y pressent.
            // Des cercles de tailles différentes n'ont pas la même place autour d'eux.
            let mut full = vec![false; crowd.dots.len()];
            let same = own.symbols.shares.is_none();
            let face = (style.font.clone(), style.face);
            let typeface = self.typefaces.entry(face).or_default();
            let widths = self.widths.entry(own.layer).or_default();
            let letters = &mut self.letters;
            for (anchor, copy, at) in seen {
                let key = (own.layer, anchor.owner, copy);
                let cell = crowd.cell(at);
                if full[cell] || taken.contains(&key) {
                    continue;
                }
                let seat = Seat {
                    at,
                    radius: own.symbols.radius(anchor.owner),
                    style,
                };
                let shape = anchor.side > 0.0;
                let single_side = [if shape { Side::Over } else { style.side }];
                let free = !shape && style.side == Side::Free;
                let sides: &[Side] = if free { &SIDES } else { &single_side };
                let is_free = |side: &Side, width: f32| crowd.is_free(seat.frame(*side, width));
                // Surface du polygone, en pixels.
                let room = (f64::from(anchor.side) * unit).powi(2) as f32;
                let may_fit = |width: f32| {
                    (!shape || !style.fits || width * size <= room)
                        && sides.iter().any(|side| is_free(side, width))
                };
                if !may_fit(LEAST * size) {
                    full[cell] = same && !style.fits;
                    continue;
                }
                let owner = anchor.owner as usize;
                if owner >= widths.len() {
                    widths.resize(own.shapes.data.features.max(owner + 1), f32::NAN);
                }
                let text = || single(&(own.wording.0)(anchor.owner));
                if widths[owner].is_nan() {
                    let text = text();
                    let mut width = |sign: char| {
                        let known = typeface.widths.entry(sign);
                        *known.or_insert_with(|| letters.width(sign, &style.font, style.face))
                    };
                    let all: f32 = text.chars().map(&mut width).sum();
                    widths[owner] = if text.is_empty() { -1.0 } else { all };
                }
                if widths[owner] < 0.0 || !may_fit(SURE * widths[owner] * size) {
                    continue;
                }
                let text = text();
                let line = match typeface.lines.get(&text) {
                    Some(line) => line.clone(),
                    None => {
                        let Some(line) = letters.line(&text, &style.font, style.face) else {
                            if forced {
                                continue;
                            }
                            return Err(Full);
                        };
                        let line = Arc::new(line);
                        typeface.lines.insert(text, line.clone());
                        line
                    }
                };
                let width = line.width * size;
                if !may_fit(width) {
                    continue;
                }
                // Le côté d'avant d'abord : le texte ne saute pas d'un côté à l'autre.
                let last = known.get(&key).filter(|side| sides.contains(side));
                let sides = || last.into_iter().chain(sides);
                let clear = |side: &&Side| crowd.is_clear(seat.frame(**side, width));
                let mut open = sides().filter(|side| is_free(side, width));
                let side = if free {
                    open.clone().find(clear).or_else(|| open.next())
                } else {
                    open.next()
                };
                let Some(side) = side.copied() else {
                    continue;
                };
                let frame = seat.frame(side, width);
                if shape && style.fits {
                    let rings = (self.outlines)
                        .entry((own.layer, anchor.owner))
                        .or_insert_with(|| rings(own, anchor.owner));
                    if !fits(rings, frame, |at| sight.place(at, copy)) {
                        continue;
                    }
                }
                let [x, y] = middle(side, seat.radius, width, size);
                crowd.take(frame);
                names.push(Name {
                    layer: own.layer,
                    owner: anchor.owner,
                    copy,
                    side,
                    at: anchor.at,
                    start: [x - width / 2.0, y + BASELINE * size],
                    line,
                });
            }
        }
        Ok(names)
    }
}

fn rings(own: &LayerLabels, owner: u32) -> Rings {
    let projection = own.anchors.projection;
    let placer = Placer::new(own.shapes.crs, projection);
    let rings = outline(&own.shapes.data, owner, &placer).into_iter();
    let fixed = rings.map(|ring| ring.into_iter().map(|at| projection.to_fixed(at)).collect());
    Arc::new(fixed.collect())
}

/// Vrai si un cadre tient dans un polygone.
fn fits(rings: &Rings, frame: Frame, place: impl Fn([u32; 2]) -> Option<[f64; 2]>) -> bool {
    let placed: Option<Vec<Vec<[f64; 2]>>> = (rings.iter())
        .map(|ring| ring.iter().map(|at| place(*at)).collect())
        .collect();
    placed.is_some_and(|rings| holds(&rings, frame.map(f64::from)))
}

#[cfg(test)]
mod tests {
    use gisele_core::center::seats;
    use gisele_core::projection::Projection;

    use super::*;
    use crate::FAMILY;

    const VIEW: Viewport = Viewport {
        width: 1000.0,
        height: 600.0,
        scale: 1.0,
    };

    fn style() -> LabelStyle {
        LabelStyle {
            font: FAMILY.into(),
            face: Face {
                weight: 500,
                italic: false,
                width: 5,
            },
            size: 13.0,
            color: [0; 3],
            halo: [255; 3],
            halo_width: 1.5,
            side: Side::Free,
            fits: false,
        }
    }

    /// Degrés dans un pixel.
    const PIXEL: f64 = 0.01;

    /// La vue est centrée sur l'origine.
    fn camera() -> Camera {
        Camera {
            center: [0.5, 0.5],
            zoom: (360.0 / PIXEL / 256.0).log2(),
            ..Camera::default()
        }
    }

    fn labels(layer: u32, data: VectorData, names: &[&str]) -> LayerLabels {
        let names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        let placer = Placer::new(Crs::WGS_84, Projection::WebMercator);
        let anchors = Anchors::new(&seats(&data, Crs::WGS_84), None, |_| true, &placer);
        LayerLabels {
            layer,
            style: style(),
            anchors: Arc::new(anchors),
            wording: Wording(Arc::new(move |owner| names[owner as usize].clone())),
            symbols: Symbols {
                radius: 4.0,
                shares: None,
            },
            shapes: Shapes {
                data: Arc::new(data),
                crs: Crs::WGS_84,
            },
        }
    }

    fn points(at: &[[f64; 2]]) -> VectorData {
        let mut data = VectorData::default();
        for at in at {
            data.points.push(at.map(|v| v * PIXEL));
            data.close_feature();
        }
        data
    }

    fn squares(list: &[([f64; 2], f64)]) -> VectorData {
        let mut data = VectorData::default();
        for ([x, y], half) in list {
            let corners = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
            let ring = corners.map(|[a, b]| [(x + a * half) * PIXEL, (y + b * half) * PIXEL]);
            data.polygons.push(vec![ring.to_vec()]);
            data.close_feature();
        }
        data
    }

    fn request(layers: Vec<LayerLabels>) -> Request {
        Request {
            camera: camera(),
            view: VIEW,
            layers,
        }
    }

    fn found(naming: &Naming) -> Vec<(u32, u32, Side)> {
        let names = naming.names.iter();
        names
            .map(|name| (name.layer, name.owner, name.side))
            .collect()
    }

    #[test]
    fn a_text_takes_the_side_that_is_free() {
        let mut namer = Namer::new();
        // Le deuxième est là où irait le texte du premier ; le troisième est seul.
        let data = points(&[[0.0, 0.0], [20.0, 0.0], [0.0, 60.0]]);
        let own = labels(1, data, &["Avignon", "Orange", "Apt"]);
        let naming = namer.name(request(vec![own.clone()]));
        let expected = [(1, 0, Side::Left), (1, 1, Side::Right), (1, 2, Side::Right)];
        assert_eq!(found(&naming), expected);
        assert!(naming.patch.is_some());
        // Rien de neuf à envoyer pour la même vue.
        let again = namer.name(request(vec![own.clone()]));
        assert_eq!(again.names, naming.names);
        assert!(again.patch.is_none() && again.changed.is_empty());
        // Un côté imposé : celui qui en couvrirait un autre attend.
        let mut fixed = own;
        fixed.style.side = Side::Right;
        let naming = namer.name(request(vec![fixed]));
        assert_eq!(naming.changed, [1]);
        assert_eq!(found(&naming), [(1, 0, Side::Right), (1, 2, Side::Right)]);
    }

    #[test]
    fn the_layer_above_and_the_largest_go_first() {
        let mut namer = Namer::new();
        let below = labels(1, squares(&[([0.0, 0.0], 20.0)]), &["En dessous"]);
        let list = [([10.0, 2.0], 5.0), ([5.0, 0.0], 30.0), ([90.0, 60.0], 5.0)];
        let above = labels(2, squares(&list), &["Petit", "Grand", "Loin"]);
        let naming = namer.name(request(vec![below, above]));
        assert_eq!(found(&naming), [(2, 1, Side::Over), (2, 2, Side::Over)]);
        let start = naming.names[0].start;
        assert!(start[0] < -10.0 && start[1] > 0.0, "{start:?}");
    }

    #[test]
    fn a_text_may_have_to_fit_in_its_polygon() {
        let mut namer = Namer::new();
        let list = [([-200.0, 0.0], 60.0), ([200.0, 0.0], 15.0)];
        let mut own = labels(1, squares(&list), &["Avignon", "Avignon"]);
        assert_eq!(namer.name(request(vec![own.clone()])).names.len(), 2);
        own.style.fits = true;
        assert_eq!(
            found(&namer.name(request(vec![own.clone()]))),
            [(1, 0, Side::Over)]
        );
        // En s'approchant, il tient.
        let mut near = request(vec![own]);
        near.camera.zoom += 2.0;
        near.camera.center[0] += 200.0 * PIXEL / 360.0;
        assert_eq!(found(&namer.name(near)), [(1, 1, Side::Over)]);
    }

    #[test]
    fn texts_stay_in_place_while_moving() {
        let mut namer = Namer::new();
        let at: Vec<[f64; 2]> = (0..400)
            .map(|i| {
                [
                    f64::from(i) * 47.0 % 960.0 - 480.0,
                    f64::from(i % 37) * 15.0 - 270.0,
                ]
            })
            .collect();
        let names: Vec<String> = (0..400).map(|i| format!("Lieu {i}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let own = labels(1, points(&at), &names);
        let first = namer.name(request(vec![own.clone()]));
        assert!(first.names.len() > 20, "{}", first.names.len());
        let mut moved = request(vec![own]);
        moved.camera.center[0] += 31.0 * PIXEL / 360.0;
        let second = namer.name(moved);
        for name in &first.names {
            assert!(second.names.contains(name), "{} a disparu", name.owner);
        }
    }

    #[test]
    fn no_text_covers_another() {
        let mut namer = Namer::new();
        let at: Vec<[f64; 2]> = (0..900)
            .map(|i| {
                [
                    f64::from(i) * 57.3 % 1000.0 - 500.0,
                    f64::from(i) * 31.1 % 600.0 - 300.0,
                ]
            })
            .collect();
        let names: Vec<String> = (0..900).map(|i| "Mot ".repeat(i % 4 + 1)).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut tilted = request(vec![labels(1, points(&at), &names)]);
        tilted.camera.pitch = 0.8;
        tilted.camera.bearing = 0.5;
        let sight = tilted.camera.sight(VIEW);
        let naming = namer.name(tilted);
        let frames: Vec<Frame> = (naming.names.iter())
            .map(|name| {
                let at = sight.place(name.at, name.copy).unwrap();
                let [x, y] = [0, 1].map(|k| at[k] as f32 + name.start[k]);
                [x, y - 13.0 * 0.7, x + name.line.width * 13.0, y]
            })
            .collect();
        assert!(frames.len() > 50, "{}", frames.len());
        for (i, a) in frames.iter().enumerate() {
            for b in &frames[..i] {
                let apart = a[0] >= b[2] || a[2] <= b[0] || a[1] >= b[3] || a[3] <= b[1];
                assert!(apart, "{a:?} {b:?}");
            }
        }
    }
}
