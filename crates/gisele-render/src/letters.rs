//! Lettres des étiquettes : quelle police les dessine, à quelle place, et leur image.
//!
//! Chaque lettre est rangée une seule fois dans une grande image, l'atlas, sous la forme d'une carte
//! de distances à son contour. Elle reste nette à toutes les tailles, et son halo ne coûte rien.

use std::borrow::Cow;
use std::collections::HashMap;
use std::num::NonZero;
use std::ops::Range;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread;

use fontique::{
    Blob, Collection, CollectionOptions, FallbackKey, FamilyId, FamilyInfo, FontInfo, FontStyle,
    FontWeight, FontWidth, GenericFamily, SourceCache,
};
use gisele_core::labels::Face;
use harfrust::font::glyph::outline::{DrawMemory, DrawOptions, PathElement};
use harfrust::{Buffer, Direction, Font, GlyphId, Script, ShapeOptions, ShaperFont, Tag};
use unicode_bidi::BidiInfo;
use unicode_script::{Script as Writing, UnicodeScript};

/// Police des étiquettes à leur départ, et de celles dont la police manque.
pub const FAMILY: &str = "Bricolage Grotesque";

/// Polices livrées avec Gisèle.
const OWN: [&[u8]; 9] = [
    include_bytes!("../polices/bricolage-grotesque-200.ttf"),
    include_bytes!("../polices/bricolage-grotesque-300.ttf"),
    include_bytes!("../polices/bricolage-grotesque-400.ttf"),
    include_bytes!("../polices/bricolage-grotesque-500.ttf"),
    include_bytes!("../polices/bricolage-grotesque-600.ttf"),
    include_bytes!("../polices/bricolage-grotesque-700.ttf"),
    include_bytes!("../polices/bricolage-grotesque-800.ttf"),
    include_bytes!("../polices/young-serif.ttf"),
    include_bytes!("../polices/b612-mono.ttf"),
];

/// Taille des lettres dans l'atlas, en pixels.
const EM: f32 = 48.0;
/// Distance au contour que retient l'atlas, de part et d'autre, dans ses pixels.
const REACH: f32 = 22.0;
/// Cette distance par rapport à la taille du texte.
pub const REACH_SHARE: f32 = REACH / EM;
/// Halo le plus large, par rapport à la taille du texte.
pub const WIDEST_HALO: f32 = (REACH - 1.0) / EM;
/// Côté de l'atlas à son départ, et le plus grand.
const SIDES: [u32; 2] = [2048, 4096];
/// Un texte plus long se coupe : il traverserait l'écran.
const LONGEST: usize = 120;

/// Polices connues : celles de Gisèle, puis celles du système.
struct Shelf {
    fonts: Collection,
    /// Familles livrées avec Gisèle.
    own: Vec<FamilyId>,
}

/// Les chercher prend un moment, la première fois.
fn shelf() -> MutexGuard<'static, Shelf> {
    static SHELF: OnceLock<Mutex<Shelf>> = OnceLock::new();
    let shelf = SHELF.get_or_init(|| {
        let mut fonts = Collection::new(CollectionOptions::default());
        let mut own = Vec::new();
        for data in OWN {
            for (family, _) in fonts.register_fonts(Blob::new(Arc::new(data)), None) {
                if !own.contains(&family) {
                    own.push(family);
                }
            }
        }
        Mutex::new(Shelf { fonts, own })
    });
    shelf.lock().unwrap()
}

/// Largeurs des polices, de la plus étroite à la plus large : celles de [`Face::width`], de 1 à 9.
const WIDTHS: [FontWidth; 9] = [
    FontWidth::ULTRA_CONDENSED,
    FontWidth::EXTRA_CONDENSED,
    FontWidth::CONDENSED,
    FontWidth::SEMI_CONDENSED,
    FontWidth::NORMAL,
    FontWidth::SEMI_EXPANDED,
    FontWidth::EXPANDED,
    FontWidth::EXTRA_EXPANDED,
    FontWidth::ULTRA_EXPANDED,
];

fn width_of(face: Face) -> FontWidth {
    WIDTHS[usize::from(face.width).clamp(1, 9) - 1]
}

fn style_of(face: Face) -> FontStyle {
    if face.italic {
        FontStyle::Italic
    } else {
        FontStyle::Normal
    }
}

/// Police que l'on peut choisir, et ses styles.
#[derive(Debug, Clone, PartialEq)]
pub struct FontFamily {
    pub name: String,
    /// Livrée avec Gisèle.
    pub own: bool,
    /// Faite de symboles, comme Wingdings : on ne lirait pas son nom écrit avec elle.
    pub symbols: bool,
    pub faces: Vec<Face>,
}

fn face_of(font: &FontInfo, weight: f32) -> Face {
    let away = |width: &FontWidth| (width.ratio() - font.width().ratio()).abs();
    let nearest = WIDTHS.iter().map(away).enumerate();
    let nearest = nearest.min_by(|a, b| a.1.total_cmp(&b.1));
    Face {
        weight: weight.round() as u16,
        italic: font.style() != FontStyle::Normal,
        width: nearest.map_or(5, |(rank, _)| rank as u16 + 1),
    }
}

/// Ses styles. Une police qui règle elle-même sa graisse les a toutes : on n'en propose que les
/// usuelles.
fn faces_of(font: &FontInfo) -> Vec<Face> {
    let axis = font
        .axes()
        .iter()
        .find(|axis| axis.tag == Tag::new(b"wght"));
    let known = (1..=9).map(|step| f32::from(step * 100_u16));
    let mut weights: Vec<f32> = axis.map_or_else(Vec::new, |axis| {
        known
            .filter(|w| (axis.min..=axis.max).contains(w))
            .collect()
    });
    if weights.is_empty() {
        weights.push(font.weight().value());
    }
    weights
        .into_iter()
        .map(|weight| face_of(font, weight))
        .collect()
}

fn open(font: &FontInfo, sources: &mut SourceCache) -> Option<Font> {
    let (data, _) = font.load(Some(sources))?.into_raw_parts();
    Font::new(data, font.index())
}

fn describe(family: &FamilyInfo, own: bool, sources: &mut SourceCache) -> FontFamily {
    let mut faces: Vec<Face> = family.fonts().iter().flat_map(faces_of).collect();
    // Les droites d'abord, puis les italiques, de la plus fine à la plus grasse.
    faces.sort_by_key(|face| (face.width.abs_diff(5), face.italic, face.weight));
    faces.dedup();
    let usual = family.default_font().and_then(|font| open(font, sources));
    FontFamily {
        name: family.name().to_owned(),
        own,
        symbols: usual.is_some_and(|font| font.charmap().unicode_is_symbol()),
        faces,
    }
}

/// Polices que l'on peut choisir : celles de Gisèle, puis les autres dans l'ordre alphabétique.
pub fn families() -> &'static [FontFamily] {
    static FAMILIES: OnceLock<Vec<FontFamily>> = OnceLock::new();
    FAMILIES.get_or_init(|| {
        let mut sources = SourceCache::default();
        let (mut families, names) = {
            // Juste le temps de lire les noms : les étiquettes attendent aussi cette étagère.
            let Shelf { fonts, own } = &mut *shelf();
            let own: Vec<FamilyInfo> = own.iter().filter_map(|id| fonts.family(*id)).collect();
            let own = own
                .iter()
                .map(|family| describe(family, true, &mut sources));
            let own: Vec<FontFamily> = own.collect();
            // Une police livrée avec Gisèle peut aussi être installée. Celles dont le nom commence par
            // un point ou un @ servent au système.
            let wanted = |name: &&str| {
                !name.starts_with(['.', '@']) && !own.iter().any(|family| family.name == *name)
            };
            // Une famille peut avoir un nom par langue : on passe par son numéro.
            let ids: Vec<FamilyId> = fonts.family_ids().collect();
            let names = ids.into_iter().filter_map(|id| {
                let name = fonts.family_name(id).filter(wanted)?;
                Some(name.to_owned())
            });
            let names: Vec<String> = names.collect();
            (own, names)
        };
        // Le système met quelques millisecondes à décrire chacune.
        let cores = thread::available_parallelism()
            .map_or(1, NonZero::get)
            .min(8);
        let describe_all = |names: &[String]| -> Vec<FontFamily> {
            let mut fonts = Collection::new(CollectionOptions::default());
            let mut sources = SourceCache::default();
            let known = names.iter().filter_map(|name| fonts.family_by_name(name));
            known
                .map(|family| describe(&family, false, &mut sources))
                .collect()
        };
        thread::scope(|scope| {
            let parts = names.chunks(names.len().div_ceil(cores).max(1));
            let threads: Vec<_> = parts
                .map(|names| scope.spawn(move || describe_all(names)))
                .collect();
            for thread in threads {
                families.extend(thread.join().unwrap_or_default());
            }
        });
        families.sort_by_cached_key(|family| (!family.own, family.name.to_lowercase()));
        // Celle du départ en premier.
        families.sort_by_key(|family| family.name != FAMILY);
        families
    })
}

/// Vrai si cette police est là.
pub fn has_family(name: &str) -> bool {
    shelf().fonts.family_id(name).is_some()
}

/// Lettre dans l'atlas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Letter {
    /// Coin haut gauche et taille, en pixels de l'atlas.
    pub image: [u16; 4],
    /// Ce même rectangle depuis l'origine de la lettre, vers la droite et vers le bas, pour un texte
    /// de taille 1.
    pub from: [f32; 2],
    pub size: [f32; 2],
}

/// Texte mis en forme, pour une taille de 1.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Line {
    pub width: f32,
    /// Lettres, et leur origine depuis le début du texte, vers la droite et vers le bas.
    pub letters: Vec<(Letter, [f32; 2])>,
}

/// Partie de l'atlas à envoyer à la carte graphique.
#[derive(Debug, Clone, PartialEq)]
pub struct AtlasPatch {
    /// Côté de l'atlas entier.
    pub side: u32,
    /// Première ligne à remplacer. Les suivantes sont dans `rows`.
    pub top: u32,
    pub rows: Vec<u8>,
}

/// Range les lettres par étages, de gauche à droite.
struct Atlas {
    side: u32,
    pixels: Vec<u8>,
    /// Étage en cours : son haut, sa hauteur et la place déjà prise.
    top: u32,
    height: u32,
    left: u32,
    /// Lignes changées depuis le dernier envoi.
    changed: Option<[u32; 2]>,
}

impl Atlas {
    fn new(side: u32) -> Self {
        Self {
            side,
            pixels: vec![0; (side * side) as usize],
            top: 0,
            height: 0,
            left: 0,
            changed: Some([0, side]),
        }
    }

    /// Réserve un rectangle. `None` : il n'y a plus de place.
    fn reserve(&mut self, [width, height]: [u32; 2]) -> Option<[u32; 2]> {
        let same = self.left + width <= self.side;
        let (left, top, tallest) = if same {
            (self.left, self.top, self.height)
        } else {
            (0, self.top + self.height, 0)
        };
        if width > self.side || top + height > self.side {
            return None;
        }
        (self.left, self.top, self.height) = (left + width, top, tallest.max(height));
        Some([left, top])
    }

    fn write(&mut self, [left, top]: [u32; 2], width: u32, image: &[u8]) {
        let rows = image.chunks_exact(width as usize);
        let height = rows.len() as u32;
        for (row, line) in (top..).zip(rows) {
            let start = (row * self.side + left) as usize;
            self.pixels[start..start + line.len()].copy_from_slice(line);
        }
        let [from, to] = self.changed.unwrap_or([top, top]);
        self.changed = Some([from.min(top), to.max(top + height)]);
    }

    fn patch(&mut self) -> Option<AtlasPatch> {
        let [top, bottom] = self.changed.take()?;
        let row = self.side as usize;
        Some(AtlasPatch {
            side: self.side,
            top,
            rows: self.pixels[top as usize * row..bottom as usize * row].to_vec(),
        })
    }
}

/// Police ouverte, dans un de ses styles.
struct Open {
    font: Font,
    /// Taille de son dessin, dans ses propres unités.
    em: f32,
}

/// Rang d'une police dans [`Letters::open`].
type Rank = usize;

/// Morceau d'un texte écrit dans une seule police et une seule écriture.
struct Piece {
    place: Range<usize>,
    font: Rank,
    writing: Writing,
}

/// Met les textes en forme et dessine leurs lettres.
pub struct Letters {
    fonts: Collection,
    sources: SourceCache,
    open: Vec<Open>,
    /// Police demandée, dans ce style.
    chosen: HashMap<(String, Face), Rank>,
    /// Police d'un style donné qui a ce signe, quand la sienne ne l'a pas. `None` : aucune.
    spare: HashMap<(Face, char), Option<Rank>>,
    /// Le rang de chaque police ouverte, d'après son fichier, sa place dedans et ses réglages.
    ranks: HashMap<(u64, u32, Vec<u32>), Rank>,
    buffer: Buffer,
    known: HashMap<(Rank, u32), Option<Letter>>,
    atlas: Atlas,
}

impl Letters {
    /// Cherche les polices du système : cela prend un moment, la première fois.
    pub fn new() -> Self {
        Self {
            fonts: shelf().fonts.clone(),
            sources: SourceCache::default(),
            open: Vec::new(),
            chosen: HashMap::new(),
            spare: HashMap::new(),
            ranks: HashMap::new(),
            buffer: Buffer::new(),
            known: HashMap::new(),
            atlas: Atlas::new(SIDES[0]),
        }
    }

    /// Ce qui a changé dans l'atlas depuis la dernière fois.
    pub fn patch(&mut self) -> Option<AtlasPatch> {
        self.atlas.patch()
    }

    /// Ouvre la police d'une famille qui ressemble le plus à ce style.
    fn find(&mut self, family: FamilyId, face: Face) -> Option<Rank> {
        let family = self.fonts.family(family)?;
        let (width, style) = (width_of(face), style_of(face));
        let weight = FontWeight::new(f32::from(face.weight));
        let own = family.match_font(width, style, weight, false)?;
        // Une police variable se règle : sa graisse, sa largeur et son inclinaison.
        let settings = own.synthesis(width, style, weight);
        let settings = settings.variation_settings();
        let key = (
            own.source().id().to_u64(),
            own.index(),
            settings.iter().map(|(_, value)| value.to_bits()).collect(),
        );
        if let Some(rank) = self.ranks.get(&key) {
            return Some(*rank);
        }
        let font = open(own, &mut self.sources)?;
        let font = font.instance_builder().variations(settings).build();
        let em = f32::from(font.units_per_em().max(1));
        self.open.push(Open { font, em });
        self.ranks.insert(key, self.open.len() - 1);
        Some(self.open.len() - 1)
    }

    /// Police demandée, ou celle de Gisèle si elle manque.
    fn choose(&mut self, family: &str, face: Face) -> Option<Rank> {
        let key = (family.to_owned(), face);
        if let Some(rank) = self.chosen.get(&key) {
            return Some(*rank);
        }
        let names = [family, FAMILY].into_iter();
        let ids: Vec<FamilyId> = names
            .filter_map(|name| self.fonts.family_id(name))
            .collect();
        let rank = ids.into_iter().find_map(|id| self.find(id, face))?;
        self.chosen.insert(key, rank);
        Some(rank)
    }

    fn has(&self, font: Rank, sign: char) -> bool {
        self.open[font].font.charmap().map_unicode(sign).is_some()
    }

    /// Police de secours pour un signe : celle que le système conseille pour son écriture, sinon
    /// n'importe laquelle qui l'a.
    fn rescue(&mut self, sign: char, face: Face) -> Option<Rank> {
        if let Some(known) = self.spare.get(&(face, sign)) {
            return *known;
        }
        let writing = fontique::Script::from_bytes(
            sign.script()
                .short_name()
                .as_bytes()
                .try_into()
                .unwrap_or(*b"Zyyy"),
        );
        let advised = self
            .fonts
            .fallback_families(FallbackKey::new(writing, None));
        let mut ids: Vec<FamilyId> = advised.collect();
        for usual in [
            GenericFamily::SystemUi,
            GenericFamily::Emoji,
            GenericFamily::Math,
        ] {
            ids.extend(self.fonts.generic_families(usual));
        }
        let mut found = ids.into_iter().find_map(|id| {
            let rank = self.find(id, face)?;
            self.has(rank, sign).then_some(rank)
        });
        if found.is_none() {
            let all: Vec<FamilyId> = self.fonts.family_ids().collect();
            let has = |id: &FamilyId| {
                let family = self.fonts.family(*id)?;
                let font = open(family.default_font()?, &mut self.sources)?;
                let charmap = font.charmap();
                // Une police de symboles répond à tout, avec ses propres dessins.
                (!charmap.unicode_is_symbol() && charmap.map_unicode(sign).is_some()).then_some(*id)
            };
            let id = all.iter().find_map(has);
            found = id.and_then(|id| self.find(id, face));
        }
        self.spare.insert((face, sign), found);
        found
    }

    /// Découpe un texte d'un seul sens selon les polices et les écritures qu'il lui faut.
    fn split(&mut self, text: &str, main: Rank, face: Face) -> Vec<Piece> {
        let mut pieces: Vec<Piece> = Vec::new();
        for (at, sign) in text.char_indices() {
            let end = at + sign.len_utf8();
            let writing = sign.script();
            // Un accent, une espace ou un signe invisible va avec ce qui le précède.
            let joined = writing == Writing::Inherited || sign.is_whitespace() || is_joint(sign);
            if joined && let Some(last) = pieces.last_mut() {
                last.place.end = end;
                continue;
            }
            let font = match self.has(main, sign) || joined {
                true => main,
                false => self.rescue(sign, face).unwrap_or(main),
            };
            let common = matches!(writing, Writing::Common | Writing::Inherited);
            match pieces.last_mut() {
                // La ponctuation et les chiffres prennent l'écriture d'à côté.
                Some(last)
                    if last.font == font
                        && (common
                            || last.writing == writing
                            || last.writing == Writing::Common) =>
                {
                    last.place.end = end;
                    if !common {
                        last.writing = writing;
                    }
                }
                _ => pieces.push(Piece {
                    place: at..end,
                    font,
                    writing,
                }),
            }
        }
        pieces
    }

    /// Lettres d'un texte de taille 1, de gauche à droite, avec leur origine, puis sa largeur.
    fn shape(&mut self, text: &str, family: &str, face: Face) -> (Vec<Glyph>, f32) {
        let (mut glyphs, mut far) = (Vec::new(), 0.0);
        let Some(main) = self.choose(family, face) else {
            return (glyphs, far);
        };
        let order = BidiInfo::new(text, None);
        for paragraph in &order.paragraphs {
            let (levels, runs) = order.visual_runs(paragraph, paragraph.range.clone());
            for run in runs {
                let backwards = levels[run.start].is_rtl();
                let own = &text[run];
                let mut pieces = self.split(own, main, face);
                if backwards {
                    pieces.reverse();
                }
                for piece in pieces {
                    let text = &own[piece.place.clone()];
                    far = self.place(text, &piece, backwards, far, &mut glyphs);
                }
            }
        }
        (glyphs, far)
    }

    /// Met en forme un morceau à partir de `far`. Donne où il finit.
    fn place(
        &mut self,
        text: &str,
        piece: &Piece,
        backwards: bool,
        mut far: f32,
        glyphs: &mut Vec<Glyph>,
    ) -> f32 {
        let Open { font, em } = &self.open[piece.font];
        let buffer = &mut self.buffer;
        buffer.clear();
        buffer.push_str(text);
        buffer.set_direction(if backwards {
            Direction::RightToLeft
        } else {
            Direction::LeftToRight
        });
        let tag = piece.writing.short_name().as_bytes().try_into();
        let tag = tag.map(|tag: [u8; 4]| Tag::new(&tag));
        buffer.set_script(tag.ok().and_then(Script::from_iso15924_tag));
        let shaped = harfrust::shape(&ShaperFont::new(font), buffer, ShapeOptions::new());
        if shaped.is_err() {
            return far;
        }
        let places = buffer.glyph_positions();
        for (glyph, place) in buffer.glyph_infos().iter().zip(places) {
            let [across, up] = [place.x_offset, place.y_offset].map(|v| v as f32 / em);
            glyphs.push(Glyph {
                font: piece.font,
                id: glyph.glyph_id,
                // Dans une police, la hauteur se compte vers le haut.
                at: [far + across, -up],
            });
            far += place.x_advance as f32 / em;
        }
        far
    }

    /// Largeur d'un signe seul, pour un texte de taille 1.
    pub fn width(&mut self, sign: char, family: &str, face: Face) -> f32 {
        self.shape(sign.encode_utf8(&mut [0; 4]), family, face).1
    }

    /// Met en forme un texte d'une ligne : voir [`single`]. `None` : il n'y a plus de place dans
    /// l'atlas.
    pub fn line(&mut self, text: &str, family: &str, face: Face) -> Option<Line> {
        let (glyphs, width) = self.shape(text, family, face);
        let mut line = Line {
            width,
            letters: Vec::with_capacity(glyphs.len()),
        };
        for glyph in glyphs {
            if let Some(letter) = self.letter(glyph.font, glyph.id)? {
                line.letters.push((letter, glyph.at));
            }
        }
        Some(line)
    }

    /// Repart d'un atlas vide, plus grand s'il peut l'être. Les lettres déjà connues n'y sont plus.
    pub fn clear(&mut self) {
        self.atlas = Atlas::new(SIDES[1]);
        self.known.clear();
    }

    /// Lettre de l'atlas, dessinée s'il le faut. À l'intérieur, `None` : il n'y a rien à dessiner,
    /// comme pour une espace. À l'extérieur : il n'y a plus de place.
    fn letter(&mut self, font: Rank, glyph: u32) -> Option<Option<Letter>> {
        if let Some(known) = self.known.get(&(font, glyph)) {
            return Some(*known);
        }
        let Open { font: own, em } = &self.open[font];
        let mut path: Vec<PathElement> = Vec::new();
        let outline = own.outline_glyphs().get(GlyphId::new(glyph));
        let drawn = outline.and_then(|outline| {
            let options = DrawOptions::new();
            outline
                .draw(&options, DrawMemory::Scratch, &mut path)
                .ok()?;
            draw(&path, EM / em)
        });
        let letter = match drawn {
            None => None,
            Some(drawn) => {
                let [left, top] = self.atlas.reserve(drawn.size)?;
                self.atlas.write([left, top], drawn.size[0], &drawn.pixels);
                Some(Letter {
                    image: [left, top, drawn.size[0], drawn.size[1]].map(|v| v as u16),
                    from: drawn.from.map(|v| v / EM),
                    size: drawn.size.map(|v| v as f32 / EM),
                })
            }
        };
        self.known.insert((font, glyph), letter);
        Some(letter)
    }
}

/// Lettre d'une police, et son origine pour un texte de taille 1.
struct Glyph {
    font: Rank,
    id: u32,
    at: [f32; 2],
}

/// Signe qui ne se dessine pas, et lie ceux qui l'entourent ou en change l'aspect.
fn is_joint(sign: char) -> bool {
    matches!(sign, '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}')
}

/// Le même texte sur une ligne, coupé s'il est très long.
pub fn single(text: &str) -> String {
    let mut letters = text.trim().chars();
    let line = letters.by_ref().take(LONGEST);
    let mut line: String = line.map(|c| if c.is_control() { ' ' } else { c }).collect();
    if letters.next().is_some() {
        line.push('…');
    }
    line
}

/// Image d'une lettre : 128 sur son contour, plus à l'intérieur, moins à l'extérieur.
struct Drawn {
    size: [u32; 2],
    /// Coin haut gauche depuis l'origine de la lettre.
    from: [f32; 2],
    pixels: Vec<u8>,
}

type Point = [f32; 2];

/// Dessine un contour, agrandi `scale` fois. `None` : il est vide.
fn draw(path: &[PathElement], scale: f32) -> Option<Drawn> {
    let edges = flatten(path, scale);
    let points = || edges.iter().flatten();
    let (mut min, mut max) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);
    for point in points() {
        for k in 0..2 {
            min[k] = min[k].min(point[k]);
            max[k] = max[k].max(point[k]);
        }
    }
    if edges.is_empty() || !min.iter().chain(&max).all(|v| v.is_finite()) {
        return None;
    }
    let from = min.map(|v| (v - REACH).floor());
    let size = [0, 1].map(|k| ((max[k] + REACH).ceil() - from[k]).clamp(1.0, 512.0) as u32);
    let [width, height] = size.map(|v| v as usize);
    // Carré de la distance au bord le plus proche, pour le centre de chaque pixel.
    let mut nearest = vec![REACH * REACH; width * height];
    // Nombre de tours que fait le contour autour de chaque pixel.
    let mut turns = vec![0i16; width * height];
    let place = |edge: &[Point; 2]| edge.map(|p| [p[0] - from[0] - 0.5, p[1] - from[1] - 0.5]);
    for [a, b] in outer(&edges).iter().map(place) {
        let along = [b[0] - a[0], b[1] - a[1]];
        let length = (along[0] * along[0] + along[1] * along[1]).max(1e-12);
        let span = |k: usize, most: usize| {
            let (low, high) = (a[k].min(b[k]) - REACH, a[k].max(b[k]) + REACH);
            (low.max(0.0) as usize)..(high.max(0.0) as usize + 1).min(most)
        };
        for y in span(1, height) {
            for x in span(0, width) {
                let to = [x as f32 - a[0], y as f32 - a[1]];
                let t = ((to[0] * along[0] + to[1] * along[1]) / length).clamp(0.0, 1.0);
                let away = [to[0] - t * along[0], to[1] - t * along[1]];
                let own = &mut nearest[y * width + x];
                *own = own.min(away[0] * away[0] + away[1] * away[1]);
            }
        }
    }
    // Les bords cachés comptent aussi : sans eux, un contour ne se refermerait plus.
    for [a, b] in edges.iter().map(place) {
        // Chaque ligne traversée change de côté tout ce qui est à droite du bord.
        let (low, high) = (a[1].min(b[1]), a[1].max(b[1]));
        let slope = (b[0] - a[0]) / (b[1] - a[1]);
        for y in (low.ceil().max(0.0) as usize)..height {
            let row = y as f32;
            if row >= high {
                break;
            }
            let x = a[0] + (row - a[1]) * slope;
            let first = (x.ceil().max(0.0) as usize).min(width);
            let way = if b[1] > a[1] { 1 } else { -1 };
            turns[y * width + first..(y + 1) * width]
                .iter_mut()
                .for_each(|turn| *turn += way);
        }
    }
    let pixels = nearest.iter().zip(&turns).map(|(near, turn)| {
        let away = near.sqrt() / REACH * if *turn == 0 { -1.0 } else { 1.0 };
        (127.5 + 127.5 * away).round() as u8
    });
    Some(Drawn {
        size,
        from,
        pixels: pixels.collect(),
    })
}

/// Contour en petits traits, vers la droite et vers le bas.
fn flatten(path: &[PathElement], scale: f32) -> Vec<[Point; 2]> {
    let mut edges = Vec::new();
    let (mut start, mut last) = ([0.0; 2], [0.0; 2]);
    // Dans une police, la hauteur se compte vers le haut.
    let place = |x: f32, y: f32| [x * scale, -y * scale];
    let mut line = |last: &mut Point, to: Point| {
        if *last != to {
            edges.push([*last, to]);
        }
        *last = to;
    };
    for step in path {
        match *step {
            PathElement::MoveTo { x, y } => {
                line(&mut last, start);
                (start, last) = (place(x, y), place(x, y));
            }
            PathElement::LineTo { x, y } => line(&mut last, place(x, y)),
            PathElement::QuadTo { cx0, cy0, x, y } => {
                let (from, control, to) = (last, place(cx0, cy0), place(x, y));
                for step in 1..=CURVE {
                    let t = step as f32 / CURVE as f32;
                    let at = |k: usize| {
                        let (a, b) = (
                            from[k] + (control[k] - from[k]) * t,
                            control[k] + (to[k] - control[k]) * t,
                        );
                        a + (b - a) * t
                    };
                    line(&mut last, [at(0), at(1)]);
                }
            }
            PathElement::CurveTo {
                cx0,
                cy0,
                cx1,
                cy1,
                x,
                y,
            } => {
                let points = [last, place(cx0, cy0), place(cx1, cy1), place(x, y)];
                for step in 1..=CURVE {
                    let t = step as f32 / CURVE as f32;
                    let s = 1.0 - t;
                    let parts = [s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t];
                    let at = |k: usize| (0..4).map(|i| parts[i] * points[i][k]).sum();
                    line(&mut last, [at(0), at(1)]);
                }
            }
            PathElement::Close => line(&mut last, start),
        }
    }
    line(&mut last, start);
    edges
}

/// Traits pour une courbe : à la taille de l'atlas, l'écart ne se voit pas.
const CURVE: usize = 8;

/// Ne garde que les bords visibles. Une lettre peut être faite de formes qui se recouvrent : leurs
/// bords cachés y laisseraient des traits clairs.
fn outer(edges: &[[Point; 2]]) -> Cow<'_, [[Point; 2]]> {
    // Côté d'un point : le nombre de tours que fait le contour autour de lui.
    let turns = |[x, y]: Point| -> i32 {
        let crossed = edges.iter().filter_map(|[a, b]| {
            let down = a[1] <= y && b[1] > y;
            let up = b[1] <= y && a[1] > y;
            if !(down || up) {
                return None;
            }
            let at = a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            (at <= x).then_some(if down { 1 } else { -1 })
        });
        crossed.sum()
    };
    let seen = |[a, b]: &[Point; 2]| {
        let along = [b[0] - a[0], b[1] - a[1]];
        let length = along[0].hypot(along[1]).max(1e-6);
        let across = [-along[1] / length * 0.02, along[0] / length * 0.02];
        let middle = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        let side = |sign: f32| turns([0, 1].map(|k| middle[k] + sign * across[k])) != 0;
        side(1.0) != side(-1.0)
    };
    if edges.iter().all(seen) {
        return Cow::Borrowed(edges);
    }
    // Un long trait peut n'être caché qu'en partie.
    let pieces = edges.iter().flat_map(|[a, b]| {
        let count = ((b[0] - a[0]).hypot(b[1] - a[1]) / 0.5).ceil().max(1.0) as usize;
        let at = move |step: usize| {
            let t = step as f32 / count as f32;
            [0, 1].map(|k| a[k] + (b[k] - a[k]) * t)
        };
        (0..count).map(move |step| [at(step), at(step + 1)])
    });
    Cow::Owned(pieces.filter(seen).collect())
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    const REGULAR: Face = Face {
        weight: 400,
        italic: false,
        width: 5,
    };

    fn pixel(letters: &Letters, letter: &Letter, [x, y]: [f32; 2]) -> u8 {
        let [left, top, ..] = letter.image.map(u32::from);
        let at = |k: usize, p: f32| ((p - letter.from[k]) * EM) as u32;
        let rank = (top + at(1, y)) * letters.atlas.side + left + at(0, x);
        letters.atlas.pixels[rank as usize]
    }

    #[test]
    fn no_letter_has_a_stray_line() {
        // À travers une lettre, la distance au contour ne saute jamais d'un pixel au suivant.
        let steepest = (127.5 / REACH * 1.5).ceil() as u8;
        let mut letters = Letters::new();
        let signs: String = ('!'..='~').chain('À'..='ÿ').collect();
        for family in families().iter().filter(|family| family.own) {
            for face in &family.faces {
                // Toutes ne tiendraient pas ensemble.
                letters.clear();
                for sign in signs.chars() {
                    let line = letters.line(&sign.to_string(), &family.name, *face);
                    for (letter, _) in line.unwrap().letters {
                        let [left, top, width, height] = letter.image.map(usize::from);
                        let side = letters.atlas.side as usize;
                        let at = |x: usize, y: usize| letters.atlas.pixels[y * side + x];
                        for y in top + 1..top + height {
                            for x in left + 1..left + width {
                                let beside = [at(x - 1, y), at(x, y - 1)];
                                let jump = beside.map(|near| near.abs_diff(at(x, y))).into_iter();
                                let name = &family.name;
                                assert!(jump.max() <= Some(steepest), "{sign} de {name} {face:?}");
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_text_becomes_letters() {
        let mut letters = Letters::new();
        let line = letters.line("Il a là", FAMILY, REGULAR).unwrap();
        assert_eq!(line.letters.len(), 5, "les espaces ne se dessinent pas");
        assert!(line.letters.is_sorted_by(|a, b| a.1[0] < b.1[0]));
        // Le I est un trait vertical de 0,7 fois la taille : plein au milieu, vide à côté.
        let (bar, _) = line.letters[0];
        let width = letters.width('I', FAMILY, REGULAR);
        assert!(pixel(&letters, &bar, [width / 2.0, -0.35]) > 132);
        assert!(pixel(&letters, &bar, [width / 2.0, 0.1]) < 105);
        assert!(pixel(&letters, &bar, [width / 2.0 + 0.3, -0.35]) < 70);
        // Une même lettre n'est rangée qu'une fois.
        let known = letters.known.len();
        let again = letters.line("la li", FAMILY, REGULAR).unwrap();
        assert_eq!(letters.known.len(), known + 1);
        assert_eq!(again.letters[0].0, line.letters[1].0);
    }

    #[test]
    fn a_style_changes_the_letters() {
        let mut letters = Letters::new();
        let bold = Face {
            weight: 800,
            ..REGULAR
        };
        let [thin, thick] = [REGULAR, bold].map(|face| letters.width('m', FAMILY, face));
        assert!(thick > thin, "{thin} {thick}");
        // Une police qui manque est remplacée par celle de Gisèle.
        assert_eq!(letters.width('m', "Police absente", REGULAR), thin);
        assert!(!has_family("Police absente"));
        let families = families();
        assert!(families[..3].iter().all(|family| family.own));
        assert_eq!(families[0].name, FAMILY);
        let weights: Vec<u16> = families[0].faces.iter().map(|face| face.weight).collect();
        assert_eq!(weights, [200, 300, 400, 500, 600, 700, 800]);
        let names: HashSet<&str> = families.iter().map(|family| &*family.name).collect();
        assert_eq!(names.len(), families.len(), "chaque nom une seule fois");
    }

    /// Origine de chaque lettre, de gauche à droite, et rang de sa police.
    fn places(letters: &mut Letters, text: &str) -> Vec<(f32, Rank)> {
        let (glyphs, width) = letters.shape(text, FAMILY, REGULAR);
        let places: Vec<_> = glyphs
            .iter()
            .map(|glyph| (glyph.at[0], glyph.font))
            .collect();
        assert!(
            places.iter().all(|(at, _)| (-0.1..=width).contains(at)),
            "{text}"
        );
        places
    }

    #[test]
    fn an_accent_stays_with_its_letter() {
        let mut letters = Letters::new();
        // Écrit en un signe ou en deux, le même « é ».
        let [whole, apart] = ["été", "e\u{301}te\u{301}"].map(|t| places(&mut letters, t));
        assert_eq!(whole, apart);
        // « f » et « i » peuvent se lier, pas une lettre et une espace.
        assert_eq!(places(&mut letters, "a b").len(), 3);
    }

    #[test]
    fn hebrew_reads_from_right_to_left() {
        let mut letters = Letters::new();
        // Aucune police n'est livrée pour lui : il en faut une sur cet ordinateur.
        let Some(other) = letters.rescue('ש', REGULAR) else {
            return;
        };
        let main = letters.choose(FAMILY, REGULAR).unwrap();
        assert_ne!(other, main);
        // « Parc », puis « chalom » : le mot hébreu est à droite, sa première lettre tout au bout.
        let text = "Parc שלום";
        let (glyphs, width) = letters.shape(text, FAMILY, REGULAR);
        let fonts: Vec<Rank> = glyphs.iter().map(|glyph| glyph.font).collect();
        assert_eq!(fonts, [[main; 5].as_slice(), &[other; 4]].concat());
        assert!(glyphs.is_sorted_by(|a, b| a.at[0] < b.at[0]));
        let first = letters.shape("ש", FAMILY, REGULAR).0[0].id;
        assert_eq!(glyphs.last().unwrap().id, first);
        // Seul, un signe a la largeur qu'il a dans le mot, à l'espacement près.
        let alone: f32 = text
            .chars()
            .map(|sign| letters.width(sign, FAMILY, REGULAR))
            .sum();
        assert!((alone - width).abs() < 0.2, "{alone} {width}");
    }

    #[test]
    fn a_sign_no_font_has_is_still_drawn() {
        let mut letters = Letters::new();
        // Un signe réservé, qu'aucune police ne dessine : sa case vide, dans la police demandée.
        let main = letters.choose(FAMILY, REGULAR).unwrap();
        let (glyphs, width) = letters.shape("a\u{10fffd}b", FAMILY, REGULAR);
        assert_eq!(glyphs.len(), 3);
        assert!(width > 1.0 && glyphs[0].font == main && glyphs[2].font == main);
        // On ne la cherche pas deux fois.
        let known = letters.spare.len();
        letters.shape("\u{10fffd}", FAMILY, REGULAR);
        assert_eq!(letters.spare.len(), known);
    }

    #[test]
    fn a_full_atlas_starts_again() {
        let mut atlas = Atlas::new(100);
        assert_eq!(atlas.reserve([60, 30]), Some([0, 0]));
        assert_eq!(atlas.reserve([40, 50]), Some([60, 0]));
        assert_eq!(atlas.reserve([10, 60]), None);
        assert_eq!(atlas.reserve([10, 40]), Some([0, 50]));
        assert_eq!(atlas.reserve([95, 40]), None);
    }

    #[test]
    fn shapes_that_overlap_have_a_single_outline() {
        let square = |x: f32| {
            let far = x + 20.0;
            let corners = [[x, x], [far, x], [far, far], [x, far]];
            (0..4).map(move |i| [corners[i], corners[(i + 1) % 4]])
        };
        let all: Vec<_> = square(0.0).chain(square(10.0)).collect();
        let edges = outer(&all);
        let length = |[a, b]: &[Point; 2]| (b[0] - a[0]).hypot(b[1] - a[1]);
        let around: f32 = edges.iter().map(length).sum();
        assert!((around - 120.0).abs() < 2.0, "{around}");
    }

    #[test]
    fn a_text_holds_on_one_line() {
        assert_eq!(single(" Haut\nBas "), "Haut Bas");
        let long = single(&"é".repeat(LONGEST + 1));
        assert_eq!(long.chars().count(), LONGEST + 1);
        assert!(long.ends_with('…'));
    }
}
