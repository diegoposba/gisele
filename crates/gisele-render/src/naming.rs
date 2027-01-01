//! Choix des étiquettes que montre une vue : aucune n'en recouvre une autre, même entre couches.
//!
//! Ce choix se fait à l'écart de l'affichage. Entre deux choix, chaque texte suit son lieu. La zone
//! étudiée dépasse de l'écran : ce qui se passe au bord ne change rien au milieu.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

use gisele_core::camera::{Camera, Sight, Viewport};
use gisele_core::circles::{self, Share};
use gisele_core::crs::{Crs, Placer};
use gisele_core::labels::{Anchor, Anchors, Face, LabelStyle, Side, holds, outline};
use gisele_core::layer::VectorData;
use gisele_core::strands::Path;

use crate::along::{Frame, Laid, Manner, Spot, Track, at_ground, frame, visible};
use crate::letters::{AtlasPatch, Letters, Line, WIDEST_HALO, single};

/// Débord de la zone étudiée, en pixels.
const MARGIN: f64 = 160.0;
/// Entre un symbole et son texte, puis entre deux textes, en pixels.
const GAP: f32 = 4.0;
const SPACE: f32 = 2.0;
/// Moitié de la hauteur d'un texte, et place de sa ligne sous son milieu, par rapport à sa taille.
const HALF_HEIGHT: f32 = 0.55;
pub const BASELINE: f32 = 0.34;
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
/// Vide laissé entre deux fois le même nom le long d'une ligne, puis entre deux lignes du même nom,
/// en pixels : les deux chaussées d'un boulevard n'en ont qu'un.
const REPEAT: f64 = 250.0;
const SAME: f32 = 200.0;
/// Le long d'une ligne, places essayées de chaque côté de celle que l'on préfère, et pas entre les
/// premières. Il s'allonge ensuite, pour sortir d'une longue suite de lacets.
const TRIES: i32 = 40;
const NUDGE: f64 = 16.0;
const LONGER: f64 = 12.0;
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

/// Largeur de symboles, en pixels.
#[derive(Debug, Clone)]
pub enum Span {
    /// La même pour tous.
    All(f32),
    /// Part de chaque entité, et largeur de la plus grande.
    Each(Arc<Vec<Share>>, f32),
}

impl PartialEq for Span {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::All(a), Self::All(b)) => a == b,
            (Self::Each(a, x), Self::Each(b, y)) => Arc::ptr_eq(a, b) && x == y,
            _ => false,
        }
    }
}

impl Span {
    /// Moitié de la largeur d'une entité.
    fn half(&self, owner: u32) -> f32 {
        let all = match self {
            Self::All(all) => *all,
            Self::Each(shares, largest) => {
                let share = shares.get(owner as usize).copied().unwrap_or_default();
                circles::pixels(share, *largest)
            }
        };
        all / 2.0
    }
}

/// Symboles d'une couche : leur texte se met à côté.
#[derive(Debug, Clone, PartialEq)]
pub struct Symbols {
    /// Diamètre des points.
    pub points: Span,
    /// Épaisseur des lignes.
    pub lines: Span,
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
/// monde et côté, puis, sur une ligne, laquelle et à quelle distance de ses bouts.
pub type NameKey = (u32, u32, i32, Side, Option<(u32, u32)>);

/// Étiquette à dessiner.
#[derive(Debug, Clone, PartialEq)]
pub struct Name {
    pub layer: u32,
    pub owner: u32,
    pub copy: i32,
    pub side: Side,
    /// Lieu qu'elle nomme, voir `Projection::to_fixed`.
    pub at: [u32; 2],
    /// Début de son texte depuis ce lieu, en pixels.
    pub start: [f32; 2],
    pub line: Arc<Line>,
    /// Ligne que suit son texte : `start` ne sert alors à rien.
    pub track: Option<Arc<Track>>,
}

impl Name {
    pub fn key(&self) -> NameKey {
        let track = self.track.as_ref();
        let place = track.map(|track| (track.strand, track.part.to_bits()));
        (self.layer, self.owner, self.copy, self.side, place)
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

    fn are_free(&self, frames: &[Frame]) -> bool {
        frames.iter().all(|frame| self.is_free(*frame))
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

/// Lieu dans la zone étudiée : à quel exemplaire du monde il appartient, et où il est à l'écran si
/// ce n'est pas une ligne.
type Seen<'a> = (&'a Anchor, i32, Option<[f32; 2]>);

/// Texte des entités d'une couche, mis en forme au besoin.
struct Writer<'a> {
    own: &'a LayerLabels,
    letters: &'a mut Letters,
    typeface: &'a mut Typeface,
    widths: &'a mut Vec<f32>,
}

impl Writer<'_> {
    fn text(&self, owner: u32) -> String {
        single(&(self.own.wording.0)(owner))
    }

    /// Largeur estimée, en pixels. `None` : il n'y a rien à écrire.
    fn estimate(&mut self, owner: u32) -> Option<f32> {
        let style = &self.own.style;
        let rank = owner as usize;
        if rank >= self.widths.len() {
            let features = self.own.shapes.data.features;
            self.widths.resize(features.max(rank + 1), f32::NAN);
        }
        if self.widths[rank].is_nan() {
            let text = self.text(owner);
            let (known, letters) = (&mut self.typeface.widths, &mut *self.letters);
            let mut width = |sign: char| {
                let known = known.entry(sign);
                *known.or_insert_with(|| letters.width(sign, &style.font, style.face))
            };
            let all: f32 = text.chars().map(&mut width).sum();
            self.widths[rank] = if text.is_empty() { -1.0 } else { all };
        }
        let width = self.widths[rank];
        (width >= 0.0).then_some(width * style.size)
    }

    fn line(&mut self, owner: u32) -> Result<Arc<Line>, Full> {
        let text = self.text(owner);
        if let Some(line) = self.typeface.lines.get(&text) {
            return Ok(line.clone());
        }
        let style = &self.own.style;
        let line = self.letters.line(&text, &style.font, style.face);
        let line = Arc::new(line.ok_or(Full)?);
        self.typeface.lines.insert(text, line.clone());
        Ok(line)
    }
}

/// Choisit les étiquettes d'une vue après l'autre.
pub struct Namer {
    letters: Letters,
    typefaces: HashMap<(String, Face), Typeface>,
    /// Largeur estimée du texte de chaque entité, par couche. `NaN` : pas encore lu. Négative : il
    /// n'y a rien à écrire.
    widths: HashMap<u32, Vec<f32>>,
    outlines: HashMap<(u32, u32), Rings>,
    /// Lignes sur la carte, par couche et par rang.
    paths: HashMap<(u32, u32), Arc<Path>>,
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
            paths: HashMap::new(),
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
        self.paths.retain(|own, _| {
            let now = request.layers.iter().find(|layer| layer.layer == own.0);
            let pair = now.zip(before(own.0));
            pair.is_some_and(|(now, then)| Arc::ptr_eq(&now.anchors, &then.anchors))
        });
        let written =
            |own: &LayerLabels| (own.wording.clone(), own.style.font.clone(), own.style.face);
        self.widths.retain(|layer, _| {
            let now = request.layers.iter().find(|own| own.layer == *layer);
            now.is_some_and(|now| before(*layer).map(written) == Some(written(now)))
        });
        if self.outlines.len() > KNOWN {
            self.outlines.clear();
        }
        if self.paths.len() > KNOWN {
            self.paths.clear();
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
        let screen = [
            0.0,
            0.0,
            request.view.width as f32,
            request.view.height as f32,
        ];
        // Pixels par unité entière, au plus : en 3D, ce qui est proche paraît plus grand.
        let unit = ground.fixed_size / 32f64.exp2() / ground.nearest.clamp(0.05, 1.0);
        let mut crowd = Crowd::new(request.view);
        let mut names: Vec<Name> = Vec::new();
        let mut taken: HashSet<(u32, u32, i32)> = HashSet::new();
        // Milieu de chaque texte posé sur une ligne, par couche et par texte.
        let mut said: HashMap<(u32, *const Line), Vec<[f32; 2]>> = HashMap::new();
        if still {
            for name in before {
                let Some(own) = request.layers.iter().find(|own| own.layer == name.layer) else {
                    continue;
                };
                let (middle, frames) = match &name.track {
                    Some(track) => {
                        let Some(points) = track.screen(&sight, name.copy) else {
                            continue;
                        };
                        let manner = manner(own, track.shift);
                        let laid = track.lay(&points, &name.line, manner, Some(track.reversed));
                        let Some(laid) = laid else { continue };
                        (middle_of(&laid), frames(&laid, &name.line, &own.style))
                    }
                    None => {
                        let Some(at) = place(name.at, name.copy) else {
                            continue;
                        };
                        let seat = Seat {
                            at,
                            radius: own.symbols.points.half(name.owner),
                            style: &own.style,
                        };
                        let width = name.line.width * own.style.size;
                        (at, vec![seat.frame(name.side, width)])
                    }
                };
                // Le nom d'une ligne qui sort de l'écran se remet là où on la voit encore.
                let stays = match &name.track {
                    Some(_) if !own.style.repeated => frames.iter().any(|f| touches(*f, screen)),
                    _ => crowd.contains(middle),
                };
                if stays && crowd.are_free(&frames) {
                    frames.iter().for_each(|frame| crowd.take(*frame));
                    taken.insert((name.layer, name.owner, name.copy));
                    if name.track.is_some() {
                        let key = (name.layer, Arc::as_ptr(&name.line));
                        said.entry(key).or_default().push(middle);
                    }
                    names.push(name.clone());
                }
            }
        }
        let known: HashMap<_, _> = (before.iter())
            .filter(|name| name.track.is_none())
            .map(|name| ((name.layer, name.owner, name.copy), name.side))
            .collect();
        // Ce que portaient les lignes, et ce qu'elles portent déjà.
        let tracks = |names: &[Name]| {
            let mut tracks: HashMap<(u32, u32, i32), Vec<Arc<Track>>> = HashMap::new();
            for name in names {
                if let Some(track) = &name.track {
                    let key = (name.layer, track.strand, name.copy);
                    tracks.entry(key).or_default().push(track.clone());
                }
            }
            tracks
        };
        let (borne, kept) = (tracks(before), tracks(&names));
        // Lieux dans la zone étudiée, couche par couche, celle du dessus d'abord.
        let seen: Vec<(&LayerLabels, Vec<Seen>)> = (request.layers.iter().rev())
            .filter(|own| own.anchors.projection == request.camera.projection)
            .map(|own| {
                let mut seen: Vec<Seen> = Vec::new();
                for anchor in &own.anchors.list {
                    for copy in ground.copies.clone() {
                        if let Some(strand) = anchor.strand {
                            let area = own.anchors.strands.get(strand).area;
                            let long = f64::from(anchor.size) * unit > f64::from(LEAST);
                            if long && ground.reaches(area, copy, MARGIN) {
                                seen.push((anchor, copy, None));
                            }
                            continue;
                        }
                        let at = place(anchor.at, copy).filter(|at| crowd.contains(*at));
                        seen.extend(at.map(|at| (anchor, copy, Some(at))));
                    }
                }
                (own, seen)
            })
            .collect();
        for (_, seen) in &seen {
            for (anchor, _, at) in seen {
                if let Some(at) = at
                    && anchor.size == 0.0
                {
                    crowd.mark(*at);
                }
            }
        }
        for (own, seen) in seen {
            let style = &own.style;
            let size = style.size;
            // Cases où il n'y a déjà plus de place : de loin, des milliers de lieux s'y pressent.
            // Des cercles de tailles différentes n'ont pas la même place autour d'eux.
            let mut full = vec![false; crowd.dots.len()];
            let same = matches!(own.symbols.points, Span::All(_));
            let face = (style.font.clone(), style.face);
            let mut writer = Writer {
                own,
                letters: &mut self.letters,
                typeface: self.typefaces.entry(face).or_default(),
                widths: self.widths.entry(own.layer).or_default(),
            };
            let placer = Placer::new(own.shapes.crs, own.anchors.projection);
            for (anchor, copy, at) in seen {
                let key = (own.layer, anchor.owner, copy);
                let Some((at, strand)) = at.map(|at| (at, None)).or_else(|| {
                    // Une ligne n'a pas qu'un seul lieu.
                    Some(([0.0; 2], Some(anchor.strand?)))
                }) else {
                    continue;
                };
                if let Some(strand) = strand {
                    if !style.repeated && taken.contains(&key) {
                        continue;
                    }
                    let length = f64::from(anchor.size) * unit;
                    let Some(width) = writer.estimate(anchor.owner) else {
                        continue;
                    };
                    if length < f64::from(SURE * width) {
                        continue;
                    }
                    let line = match writer.line(anchor.owner) {
                        Ok(line) => line,
                        Err(Full) if forced => continue,
                        Err(Full) => return Err(Full),
                    };
                    let path = (self.paths)
                        .entry((own.layer, strand))
                        .or_insert_with(|| {
                            let strands = &own.anchors.strands;
                            Arc::new(strands.path(strand, &own.shapes.data, &placer))
                        })
                        .clone();
                    let none = Vec::new();
                    let key = (own.layer, strand, copy);
                    let street = Street {
                        own,
                        anchor,
                        strand,
                        copy,
                        path: &path,
                        line: &line,
                        unit,
                        sight: &sight,
                        screen,
                        borne: borne.get(&key).unwrap_or(&none),
                        kept: kept.get(&key).unwrap_or(&none),
                    };
                    let said = said.entry((own.layer, Arc::as_ptr(&line))).or_default();
                    let found = street.name(&mut crowd, said);
                    if !found.is_empty() {
                        taken.insert((own.layer, anchor.owner, copy));
                        names.extend(found);
                    }
                    continue;
                }
                let cell = crowd.cell(at);
                if full[cell] || taken.contains(&key) {
                    continue;
                }
                let seat = Seat {
                    at,
                    radius: own.symbols.points.half(anchor.owner),
                    style,
                };
                let shape = anchor.size > 0.0;
                let single_side = [if shape { Side::Over } else { style.side }];
                let free = !shape && style.side == Side::Free;
                let sides: &[Side] = if free { &SIDES } else { &single_side };
                let is_free = |side: &Side, width: f32| crowd.is_free(seat.frame(*side, width));
                // Surface du polygone, en pixels.
                let room = (f64::from(anchor.size) * unit).powi(2) as f32;
                let may_fit = |width: f32| {
                    (!shape || !style.fits || width * size <= room)
                        && sides.iter().any(|side| is_free(side, width))
                };
                if !may_fit(LEAST * size) {
                    full[cell] = same && !style.fits;
                    continue;
                }
                let estimate = writer.estimate(anchor.owner);
                if !estimate.is_some_and(|width| may_fit(SURE * width)) {
                    continue;
                }
                let line = match writer.line(anchor.owner) {
                    Ok(line) => line,
                    Err(Full) if forced => continue,
                    Err(Full) => return Err(Full),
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
                    track: None,
                });
            }
        }
        Ok(names)
    }
}

fn touches(a: Frame, b: Frame) -> bool {
    a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1]
}

fn manner(own: &LayerLabels, shift: f32) -> Manner {
    Manner {
        size: own.style.size,
        shift,
        curved: own.style.curved,
    }
}

/// Cadre de chaque lettre d'un texte posé, contour compris.
fn frames(laid: &Laid, line: &Line, style: &LabelStyle) -> Vec<Frame> {
    let size = style.size;
    let around = SPACE + style.halo_width.min(WIDEST_HALO * size);
    let letters = line.letters.iter().zip(&laid.stances);
    letters
        .map(|((letter, _), stance)| frame(letter, stance, size, HALF_HEIGHT * size, around))
        .collect()
}

fn middle_of(laid: &Laid) -> [f32; 2] {
    let ends = laid.stances.first().zip(laid.stances.last());
    ends.map_or([0.0; 2], |(a, b)| [0, 1].map(|k| (a.at[k] + b.at[k]) / 2.0))
}

/// Ligne à nommer dans une vue.
struct Street<'a> {
    own: &'a LayerLabels,
    anchor: &'a Anchor,
    strand: u32,
    copy: i32,
    path: &'a Path,
    line: &'a Arc<Line>,
    /// Pixels par unité entière, au plus.
    unit: f64,
    sight: &'a Sight,
    screen: Frame,
    /// Ce qu'elle portait au choix précédent, et ce qu'elle en garde.
    borne: &'a [Arc<Track>],
    kept: &'a [Arc<Track>],
}

/// Place possible : la ligne sous le texte, le texte posé et les cadres de ses lettres.
struct Fitted {
    track: Track,
    laid: Laid,
    frames: Vec<Frame>,
}

impl Street<'_> {
    fn half(&self) -> f64 {
        f64::from(self.line.width * self.own.style.size) / 2.0
    }

    /// De la ligne au milieu de son texte.
    fn shift(&self) -> f32 {
        let size = self.own.style.size;
        let away = self.own.symbols.lines.half(self.anchor.owner) + GAP / 2.0 + HALF_HEIGHT * size;
        match self.own.style.line_side {
            Side::Above => -away,
            Side::Below => away,
            _ => 0.0,
        }
    }

    /// Essaie une place. `before` : le sens du texte, s'il y était déjà.
    fn attempt(
        &self,
        run: &[Spot],
        far: f64,
        before: Option<bool>,
        crowd: &Crowd,
        said: &[[f32; 2]],
    ) -> Option<Fitted> {
        let style = &self.own.style;
        let end = run.last()?.far;
        // Une ligne juste assez longue l'est encore à un demi-pixel près.
        if far < self.half() - 0.5 || far > end - self.half() + 0.5 {
            return None;
        }
        let (mut track, points) = Track::new(run, far, self.line.width * style.size, style.size);
        track.shift = self.shift();
        let manner = manner(self.own, track.shift);
        let laid = track.lay(&points, self.line, manner, before)?;
        if !laid.is_legible(before.is_some()) {
            return None;
        }
        let middle = middle_of(&laid);
        let near = |other: &[f32; 2]| (other[0] - middle[0]).hypot(other[1] - middle[1]) < SAME;
        let frames = frames(&laid, self.line, style);
        if said.iter().any(near) || !crowd.are_free(&frames) {
            return None;
        }
        track.strand = self.strand;
        track.part = (crate::along::at_screen(run, far).along / self.path.length) as f32;
        track.reversed = laid.reversed;
        Some(Fitted {
            track,
            laid,
            frames,
        })
    }

    /// Cherche autour d'une place, à `reach` pixels au plus : la plus proche où le texte est presque
    /// droit, sinon la plus proche où il se lit.
    fn search(
        &self,
        run: &[Spot],
        goal: f64,
        reach: f64,
        crowd: &Crowd,
        said: &[[f32; 2]],
    ) -> Option<Fitted> {
        let (least, most) = (self.half(), run.last()?.far - self.half());
        if most < least - 1.0 {
            return None;
        }
        let goal = goal.clamp(least.min(most), most.max(least));
        let nudge = NUDGE.max(self.half() / 2.0);
        let mut second = None;
        for step in 0..=TRIES {
            let step = f64::from(step);
            let away = nudge * (step + step * step / LONGER);
            if away > reach {
                break;
            }
            let places = [goal - away, goal + away];
            for far in &places[..if step == 0.0 { 1 } else { 2 }] {
                let Some(found) = self.attempt(run, *far, None, crowd, said) else {
                    continue;
                };
                if found.laid.is_gentle() {
                    return Some(found);
                }
                second.get_or_insert(found);
            }
        }
        second
    }

    /// La place d'avant, si elle convient encore.
    fn same(
        &self,
        runs: &[Vec<Spot>],
        track: &Track,
        crowd: &Crowd,
        said: &[[f32; 2]],
    ) -> Option<Fitted> {
        let along = f64::from(track.part) * self.path.length;
        let run = runs.iter().find(|run| holds_place(run, along))?;
        let far = at_ground(run, along).far;
        let mut found = self.attempt(run, far, Some(track.reversed), crowd, said)?;
        // Exactement la même : elle ne reparaît pas.
        found.track.part = track.part;
        Some(found)
    }

    fn name(&self, crowd: &mut Crowd, said: &mut Vec<[f32; 2]>) -> Vec<Name> {
        let runs = visible(self.path, self.sight, self.copy, crowd.zone);
        let spacing = 2.0 * self.half() + REPEAT;
        let halvings = (self.path.length * self.unit / spacing).log2().floor();
        let mut names = Vec::new();
        if !self.own.style.repeated || halvings < 1.0 {
            if self.kept.is_empty()
                && let Some(found) = self.once(&runs, crowd, said)
            {
                names.push(self.settle(found, crowd, said));
            }
            return names;
        }
        // Une place à chaque moitié, puis à chaque quart : en zoomant, d'autres s'ajoutent entre
        // elles, et aucune ne bouge.
        let step = self.path.length / halvings.min(30.0).exp2();
        let mut slots: Vec<(u32, u64, usize)> = Vec::new();
        for (rank, run) in runs.iter().enumerate() {
            let [from, to] = [0, run.len() - 1].map(|spot| run[spot].along / step);
            let inner = halvings.min(30.0).exp2() - 1.0;
            let ranks = from.ceil().max(1.0) as u64..=to.floor().min(inner) as u64;
            slots.extend(ranks.map(|slot| (slot.trailing_zeros(), slot, rank)));
        }
        slots.sort_by_key(|(level, slot, _)| (std::cmp::Reverse(*level), *slot));
        for (_, slot, rank) in slots {
            let goal = slot as f64 * step;
            let here = |track: &&Arc<Track>, reach: f64| {
                (f64::from(track.part) * self.path.length - goal).abs() < reach
            };
            if self.kept.iter().any(|track| here(&track, step / 2.0)) {
                continue;
            }
            let last = self.borne.iter().find(|track| here(track, step / 4.0));
            let last = last.and_then(|track| self.same(&runs, track, crowd, said));
            let run = &runs[rank];
            let found = last.or_else(|| {
                let goal = at_ground(run, goal).far;
                self.search(run, goal, step * self.unit / 8.0, crowd, said)
            });
            if let Some(found) = found {
                names.push(self.settle(found, crowd, said));
            }
        }
        names
    }

    /// Le milieu de la ligne s'il se voit, sinon le milieu de ce qu'on en voit.
    fn once(&self, runs: &[Vec<Spot>], crowd: &Crowd, said: &[[f32; 2]]) -> Option<Fitted> {
        let middle = self.path.length / 2.0;
        let mut shown = visible(self.path, self.sight, self.copy, self.screen);
        let centered = shown.iter().any(|run| holds_place(run, middle));
        let last = self.borne.first().filter(|track| {
            // Revenu en entier à l'écran, le nom reprend sa place au milieu.
            !centered || (track.part - 0.5).abs() <= 0.25
        });
        if let Some(found) = last.and_then(|track| self.same(runs, track, crowd, said))
            && (shown.is_empty() || found.frames.iter().any(|f| touches(*f, self.screen)))
        {
            return Some(found);
        }
        if shown.is_empty() {
            shown = runs.to_vec();
        }
        let length = |run: &Vec<Spot>| run.last().map_or(0.0, |end| end.far);
        shown.sort_by(|a, b| length(b).total_cmp(&length(a)));
        let halves = shown
            .iter()
            .take(3)
            .map(|run| crate::along::at_screen(run, length(run) / 2.0).along);
        let goals = centered.then_some(middle).into_iter().chain(halves);
        goals
            .filter_map(|goal| {
                let run = runs.iter().find(|run| holds_place(run, goal))?;
                let far = at_ground(run, goal).far;
                self.search(run, far, f64::INFINITY, crowd, said)
            })
            .next()
    }

    fn settle(&self, found: Fitted, crowd: &mut Crowd, said: &mut Vec<[f32; 2]>) -> Name {
        found.frames.iter().for_each(|frame| crowd.take(*frame));
        said.push(middle_of(&found.laid));
        Name {
            layer: self.own.layer,
            owner: self.anchor.owner,
            copy: self.copy,
            side: self.own.style.line_side,
            at: found.track.at(),
            start: [0.0; 2],
            line: self.line.clone(),
            track: Some(Arc::new(found.track)),
        }
    }
}

/// Vrai si cette partie de ligne passe à cette distance du début.
fn holds_place(run: &[Spot], along: f64) -> bool {
    let ends = run.first().zip(run.last());
    ends.is_some_and(|(from, to)| (from.along..=to.along).contains(&along))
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
    use gisele_core::labels::Choice;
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
            line_side: Side::Over,
            curved: true,
            repeated: false,
            zooms: [0.0, 20.0],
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
        let anchors = Anchors::new(&data, &seats(&data, Crs::WGS_84), &Choice::ALL, &placer);
        LayerLabels {
            layer,
            style: style(),
            anchors: Arc::new(anchors),
            wording: Wording(Arc::new(move |owner| names[owner as usize].clone())),
            symbols: Symbols {
                points: Span::All(8.0),
                lines: Span::All(2.0),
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

    /// Une seule entité par ligne, en pixels depuis le milieu de la vue, vers l'est et le nord.
    fn lines(list: &[&[[f64; 2]]]) -> VectorData {
        let mut data = VectorData::default();
        for line in list {
            let places = line.iter().map(|at| at.map(|v| v * PIXEL));
            data.lines.push(places.collect());
            data.close_feature();
        }
        data
    }

    /// Texte posé, tel qu'il est à l'écran.
    fn laid(request: &Request, name: &Name) -> Laid {
        let own = request.layers.iter().find(|own| own.layer == name.layer);
        let track = name.track.as_ref().unwrap();
        let sight = request.camera.sight(request.view);
        let points = track.screen(&sight, name.copy).unwrap();
        let manner = manner(own.unwrap(), track.shift);
        (track.lay(&points, &name.line, manner, Some(track.reversed))).unwrap()
    }

    /// Un seul nom, avec son milieu à l'écran.
    fn only(namer: &mut Namer, request: &Request) -> (Name, [f32; 2]) {
        let names = namer.name(request.clone()).names;
        let [name] = &names[..] else {
            panic!("un nom et non {}", names.len())
        };
        (name.clone(), middle_of(&laid(request, name)))
    }

    #[test]
    fn a_name_waits_for_room_on_its_line() {
        let mut namer = Namer::new();
        let short: &[[f64; 2]] = &[[-20.0, 0.0], [20.0, 0.0]];
        let mut asked = request(vec![labels(1, lines(&[short]), &["Rue de la République"])]);
        assert!(namer.name(asked.clone()).names.is_empty());
        // Huit fois plus grande à l'écran, elle la porte en son milieu.
        asked.camera.zoom += 3.0;
        let (name, middle) = only(&mut namer, &asked);
        assert!((middle[0] - 500.0).abs() < 1.0 && (middle[1] - 300.0).abs() < 1.0);
        assert_eq!(name.track.unwrap().part, 0.5);
    }

    #[test]
    fn letters_follow_the_curve() {
        // Un grand arc de cercle, parcouru d'est en ouest.
        let arc: Vec<[f64; 2]> = (0..=60)
            .map(|step| f64::from(step) * 0.05)
            .map(|angle| [150.0 * angle.cos(), 150.0 * angle.sin()])
            .collect();
        let mut namer = Namer::new();
        let mut asked = request(vec![labels(1, lines(&[&arc]), &["Ravine Blanche"])]);
        let (name, _) = only(&mut namer, &asked);
        let curved = laid(&asked, &name);
        assert!(curved.reversed, "de gauche à droite");
        for stance in &curved.stances {
            // À la bonne distance du centre, et tangente au cercle : elle monte puis redescend.
            let from = [stance.at[0] - 500.0, stance.at[1] - 300.0];
            assert!((from[0].hypot(from[1]) - 150.0).abs() < 1.5, "{from:?}");
            let across = stance.turn[0] * from[0] + stance.turn[1] * from[1];
            assert!(
                across.abs() < 0.08 * 150.0 && stance.turn[0] > 0.8,
                "{stance:?}"
            );
        }
        assert!(curved.stances[0].turn[1] < -0.2 && curved.stances.last().unwrap().turn[1] > 0.2);

        // Au-dessus, plus loin du centre ; en dessous, plus près.
        let mut reach = |side: Side, curved: bool| {
            let style = &mut asked.layers[0].style;
            (style.line_side, style.curved) = (side, curved);
            let (name, _) = only(&mut namer, &asked);
            let places = laid(&asked, &name).stances.into_iter();
            let far = places.map(|s| (s.at[0] - 500.0).hypot(s.at[1] - 300.0));
            far.fold((f32::MAX, 0.0f32), |(a, b), far| (a.min(far), b.max(far)))
        };
        assert!(reach(Side::Above, true).0 > 158.0);
        assert!(reach(Side::Below, true).1 < 142.0);
        // Droit, il ne touche pas la ligne non plus.
        assert!(reach(Side::Above, false).0 > 155.0);
    }

    #[test]
    fn a_name_looks_for_a_calm_stretch() {
        // Des lacets au milieu, puis un long passage droit à l'est.
        let mut road: Vec<[f64; 2]> = vec![[-60.0, 0.0]];
        for step in 0..12 {
            let x = -60.0 + 10.0 * f64::from(step);
            road.extend([[x, 40.0], [x + 5.0, -40.0]]);
        }
        road.extend([[70.0, 0.0], [300.0, 0.0]]);
        let mut namer = Namer::new();
        let asked = request(vec![labels(1, lines(&[&road]), &["Chemin du Col"])]);
        let (name, middle) = only(&mut namer, &asked);
        assert!(
            middle[0] > 570.0 && (middle[1] - 300.0).abs() < 3.0,
            "{middle:?}"
        );
        assert!(laid(&asked, &name).is_gentle());
    }

    #[test]
    fn a_name_reads_from_left_to_right_whatever_the_bearing() {
        let street: &[[f64; 2]] = &[[-150.0, 0.0], [150.0, 0.0]];
        let mut namer = Namer::new();
        let mut asked = request(vec![labels(1, lines(&[street]), &["Rue Orbe"])]);
        for bearing in [0.0, 1.0, 2.0, 3.0, 4.0, 5.0] {
            asked.camera.bearing = bearing;
            for pitch in [0.0, 0.9] {
                asked.camera.pitch = pitch;
                let (name, middle) = only(&mut namer, &asked);
                let laid = laid(&asked, &name);
                assert!(laid.stances.iter().all(|stance| stance.turn[0] > 0.0));
                assert!((middle[0] - 500.0).abs() < 2.0 && (middle[1] - 300.0).abs() < 2.0);
            }
        }
        // Presque verticale, il garde son sens au lieu de basculer.
        asked.camera.pitch = 0.0;
        for bearing in [1.5, 1.6, 1.55, 1.63] {
            asked.camera.bearing = bearing;
            let (name, _) = only(&mut namer, &asked);
            assert!(!name.track.unwrap().reversed, "{bearing}");
        }
    }

    #[test]
    fn a_long_line_keeps_its_name_in_sight() {
        let river: &[[f64; 2]] = &[[-9000.0, 0.0], [9000.0, 0.0]];
        let mut namer = Namer::new();
        let mut asked = request(vec![labels(1, lines(&[river]), &["Le Rhône"])]);
        let (first, _) = only(&mut namer, &asked);
        let slide = |asked: &mut Request, pixels: f64| {
            asked.camera.center[0] += pixels * PIXEL / 360.0;
        };
        // Tant qu'on le voit, il ne bouge pas.
        slide(&mut asked, 400.0);
        let (same, middle) = only(&mut namer, &asked);
        assert_eq!(same.key(), first.key());
        assert!((middle[0] - 100.0).abs() < 1.0);
        // Sorti de l'écran, il reparaît au milieu de ce qu'on voit de la ligne.
        slide(&mut asked, 600.0);
        let (other, middle) = only(&mut namer, &asked);
        assert_ne!(other.key(), first.key());
        assert!((middle[0] - 500.0).abs() < 1.0, "{middle:?}");
    }

    #[test]
    fn a_repeated_name_keeps_its_places_when_zooming() {
        let road: &[[f64; 2]] = &[[-4000.0, 10.0], [4000.0, 10.0]];
        let mut namer = Namer::new();
        let mut asked = request(vec![labels(1, lines(&[road]), &["D6015"])]);
        asked.layers[0].style.repeated = true;
        let mut places = |asked: &Request| {
            let names = namer.name(asked.clone()).names;
            let across = names.iter().map(|name| middle_of(&laid(asked, name))[0]);
            let mut across: Vec<f32> = across.collect();
            across.sort_by(f32::total_cmp);
            let keys: HashSet<NameKey> = names.iter().map(Name::key).collect();
            (across, keys)
        };
        let (across, before) = places(&asked);
        assert!(across.len() >= 2, "{across:?}");
        let gaps = across.windows(2).map(|pair| pair[1] - pair[0]);
        assert!(
            gaps.clone().all(|gap| (250.0..800.0).contains(&gap)),
            "{across:?}"
        );
        asked.camera.zoom += 1.0;
        let (_, after) = places(&asked);
        // Deux fois plus près, ceux qui restent dans la vue n'ont pas changé de place.
        assert!(!before.is_disjoint(&after));
        assert!(after.len() >= 2);
    }

    #[test]
    fn two_carriageways_have_a_single_name() {
        let (one, other) = (
            [[-200.0, 0.0], [200.0, 0.0]],
            [[-200.0, 30.0], [200.0, 30.0]],
        );
        let mut namer = Namer::new();
        let named = |names: [&str; 2]| labels(1, lines(&[&one, &other]), &names);
        let count = |namer: &mut Namer, names| namer.name(request(vec![named(names)])).names.len();
        assert_eq!(count(&mut namer, ["Quai de Seine", "Quai de Seine"]), 1);
        assert_eq!(count(&mut namer, ["Quai de Seine", "Quai du Port"]), 2);
    }

    #[test]
    fn names_of_lines_do_not_cover_each_other() {
        let spokes: Vec<[[f64; 2]; 2]> = (0..40)
            .map(|rank| f64::from(rank) * 0.157)
            .map(|angle| [[0.0, 0.0], [angle.cos() * 400.0, angle.sin() * 250.0]])
            .collect();
        let spokes: Vec<&[[f64; 2]]> = spokes.iter().map(|spoke| &spoke[..]).collect();
        let words: Vec<String> = (0..40).map(|rank| format!("Allée {rank}")).collect();
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let mut asked = request(vec![labels(1, lines(&spokes), &words)]);
        asked.camera.pitch = 0.6;
        let names = Namer::new().name(asked.clone()).names;
        assert!(names.len() > 15, "{}", names.len());
        let ink: Vec<(u32, [f32; 2])> = (names.iter())
            .flat_map(|name| {
                laid(&asked, name)
                    .stances
                    .into_iter()
                    .map(|s| (name.owner, s.at))
            })
            .collect();
        for (i, (owner, a)) in ink.iter().enumerate() {
            for (other, b) in &ink[..i] {
                let apart = (a[0] - b[0]).hypot(a[1] - b[1]);
                assert!(
                    owner == other || apart > 8.0,
                    "{owner} et {other} : {apart}"
                );
            }
        }
    }
}
