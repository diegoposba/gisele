//! Lettres des étiquettes : quelle police les dessine, à quelle place, et leur image.
//!
//! Chaque lettre est rangée une seule fois dans une grande image, l'atlas, sous la forme d'une carte
//! de distances à son contour. Elle reste nette à toutes les tailles, et son halo ne coûte rien.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use cosmic_text::fontdb::{Database, FaceInfo, ID, Source};
use cosmic_text::{
    Attrs, AttrsList, CacheKey, CacheKeyFlags, Command, Family, FontSystem, Hinting, LayoutLine,
    ShapeLine, Shaping, Stretch, Style, SwashCache, Weight, Wrap,
};
use gisele_core::labels::Face;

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

/// Polices connues : celles de Gisèle, puis celles du système. Les chercher prend un moment.
fn fonts() -> &'static Database {
    static FONTS: OnceLock<Database> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut fonts = Database::new();
        for data in OWN {
            fonts.load_font_source(Source::Binary(Arc::new(data)));
        }
        fonts.load_system_fonts();
        fonts
    })
}

/// Police que l'on peut choisir, et ses styles.
#[derive(Debug, Clone, PartialEq)]
pub struct FontFamily {
    pub name: String,
    /// Livrée avec Gisèle.
    pub own: bool,
    /// Faite de symboles, comme Wingdings : on ne lirait pas son nom écrit avec elle.
    pub symbols: bool,
    /// Nom PostScript de son style le plus courant : le système ne range pas toujours une police sous
    /// le même nom de famille que nous.
    pub usual: String,
    pub faces: Vec<Face>,
}

fn family_name(face: &FaceInfo) -> Option<&str> {
    face.families.first().map(|(name, _)| name.as_str())
}

fn face_of(info: &FaceInfo, weight: u16) -> Face {
    Face {
        weight,
        italic: info.style != Style::Normal,
        width: info.stretch.to_number(),
    }
}

/// Graisses usuelles que permet une police qui les règle d'elle-même, aucune si elle n'en a qu'une.
/// Puis si elle est faite de symboles.
fn look_inside(fonts: &Database, id: ID) -> (Vec<u16>, bool) {
    use cosmic_text::skrifa::{FontRef, MetadataProvider, Tag};
    let read = fonts.with_face_data(id, |data, index| {
        let font = FontRef::from_index(data, index).ok()?;
        let axis = font.axes().get_by_tag(Tag::new(b"wght"));
        let range = axis.map(|axis| axis.min_value()..=axis.max_value());
        Some((range, font.charmap().is_symbol()))
    });
    let (range, symbols) = read.flatten().unwrap_or_default();
    let known = (1..=9).map(|step| step * 100);
    let known = known.filter(|weight| {
        let weight = f32::from(*weight);
        range.as_ref().is_some_and(|range| range.contains(&weight))
    });
    (known.collect(), symbols)
}

/// Polices que l'on peut choisir : celles de Gisèle, puis les autres dans l'ordre alphabétique.
pub fn families() -> &'static [FontFamily] {
    static FAMILIES: OnceLock<Vec<FontFamily>> = OnceLock::new();
    FAMILIES.get_or_init(|| {
        let fonts = fonts();
        let mut families: Vec<FontFamily> = Vec::new();
        let mut usual = Vec::new();
        for info in fonts.faces() {
            // Les polices dont le nom commence par un point ou un @ servent au système.
            let Some(name) = family_name(info).filter(|name| !name.starts_with(['.', '@'])) else {
                continue;
            };
            let rank = families.iter().position(|family| family.name == name);
            let rank = rank.unwrap_or_else(|| {
                families.push(FontFamily {
                    name: name.to_owned(),
                    own: matches!(info.source, Source::Binary(_)),
                    symbols: false,
                    usual: String::new(),
                    faces: Vec::new(),
                });
                usual.push(u16::MAX);
                families.len() - 1
            });
            // Ce qui la sépare d'un style droit, normal et de largeur habituelle.
            let gap = info.weight.0.abs_diff(400)
                + 1000 * u16::from(info.style != Style::Normal)
                + 100 * info.stretch.to_number().abs_diff(5);
            if gap < usual[rank] {
                usual[rank] = gap;
                families[rank].usual.clone_from(&info.post_script_name);
            }
            let (mut own, symbols) = look_inside(fonts, info.id);
            families[rank].symbols |= symbols;
            if own.is_empty() {
                own.push(info.weight.0);
            }
            let faces = own.into_iter().map(|weight| face_of(info, weight));
            families[rank].faces.extend(faces);
        }
        for family in &mut families {
            // Les droites d'abord, puis les italiques, de la plus fine à la plus grasse.
            (family.faces).sort_by_key(|face| (face.width.abs_diff(5), face.italic, face.weight));
            family.faces.dedup();
        }
        families.sort_by_cached_key(|family| (!family.own, family.name.to_lowercase()));
        // Celle du départ en premier.
        families.sort_by_key(|family| family.name != FAMILY);
        families
    })
}

/// Vrai si cette police est là.
pub fn has_family(name: &str) -> bool {
    fonts()
        .faces()
        .any(|face| face.families.iter().any(|(known, _)| known == name))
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

type LetterKey = (ID, u16, Weight, CacheKeyFlags);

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

/// Met les textes en forme et dessine leurs lettres.
pub struct Letters {
    fonts: FontSystem,
    outlines: SwashCache,
    known: HashMap<LetterKey, Option<Letter>>,
    atlas: Atlas,
}

impl Letters {
    /// Cherche les polices du système : cela prend un moment, la première fois.
    pub fn new() -> Self {
        // La langue ne sert qu'à choisir entre les écritures d'Asie qui se partagent leurs signes.
        let fonts = FontSystem::new_with_locale_and_db("fr".to_owned(), fonts().clone());
        Self {
            fonts,
            outlines: SwashCache::new(),
            known: HashMap::new(),
            atlas: Atlas::new(SIDES[0]),
        }
    }

    /// Ce qui a changé dans l'atlas depuis la dernière fois.
    pub fn patch(&mut self) -> Option<AtlasPatch> {
        self.atlas.patch()
    }

    fn shape(&mut self, text: &str, family: &str, face: Face) -> Vec<LayoutLine> {
        let family = if has_family(family) { family } else { FAMILY };
        let attributes = Attrs::new()
            .family(Family::Name(family))
            .weight(Weight(face.weight))
            .stretch(stretch(face.width))
            .style(if face.italic {
                Style::Italic
            } else {
                Style::Normal
            });
        let attributes = AttrsList::new(&attributes);
        let shaped = ShapeLine::new(&mut self.fonts, text, &attributes, Shaping::Advanced, 1);
        shaped.layout(1.0, None, Wrap::None, None, None, Hinting::Disabled)
    }

    /// Largeur d'un signe seul, pour un texte de taille 1.
    pub fn width(&mut self, sign: char, family: &str, face: Face) -> f32 {
        let lines = self.shape(sign.encode_utf8(&mut [0; 4]), family, face);
        lines.iter().map(|line| line.w).sum()
    }

    /// Met en forme un texte d'une ligne : voir [`single`]. `None` : il n'y a plus de place dans
    /// l'atlas.
    pub fn line(&mut self, text: &str, family: &str, face: Face) -> Option<Line> {
        let mut line = Line::default();
        for own in self.shape(text, family, face) {
            for glyph in &own.glyphs {
                let key = (
                    glyph.font_id,
                    glyph.glyph_id,
                    glyph.font_weight,
                    glyph.cache_key_flags,
                );
                if let Some(letter) = self.letter(key)? {
                    let at = [glyph.x + glyph.x_offset, glyph.y - glyph.y_offset];
                    line.letters.push((letter, at));
                }
            }
            line.width += own.w;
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
    fn letter(&mut self, key: LetterKey) -> Option<Option<Letter>> {
        if let Some(known) = self.known.get(&key) {
            return Some(*known);
        }
        let (font, glyph, weight, flags) = key;
        let flags = flags | CacheKeyFlags::DISABLE_HINTING;
        let (own, ..) = CacheKey::new(font, glyph, EM, (0.0, 0.0), weight, flags);
        let commands = (self.outlines).get_outline_commands_uncached(&mut self.fonts, own);
        let drawn = commands.and_then(|commands| draw(&commands));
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
        self.known.insert(key, letter);
        Some(letter)
    }
}

fn stretch(width: u16) -> Stretch {
    match width {
        1 => Stretch::UltraCondensed,
        2 => Stretch::ExtraCondensed,
        3 => Stretch::Condensed,
        4 => Stretch::SemiCondensed,
        6 => Stretch::SemiExpanded,
        7 => Stretch::Expanded,
        8 => Stretch::ExtraExpanded,
        9 => Stretch::UltraExpanded,
        _ => Stretch::Normal,
    }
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

/// Dessine un contour. `None` : il est vide.
fn draw(commands: &[Command]) -> Option<Drawn> {
    let edges = flatten(commands);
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
fn flatten(commands: &[Command]) -> Vec<[Point; 2]> {
    let mut edges = Vec::new();
    let (mut start, mut last) = ([0.0; 2], [0.0; 2]);
    // Dans une police, la hauteur se compte vers le haut.
    macro_rules! place {
        ($p:expr) => {
            [$p.x, -$p.y]
        };
    }
    let mut line = |last: &mut Point, to: Point| {
        if *last != to {
            edges.push([*last, to]);
        }
        *last = to;
    };
    for command in commands {
        match command {
            Command::MoveTo(to) => {
                line(&mut last, start);
                (start, last) = (place!(to), place!(to));
            }
            Command::LineTo(to) => line(&mut last, place!(to)),
            Command::QuadTo(control, to) => {
                let (from, control, to) = (last, place!(control), place!(to));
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
            Command::CurveTo(first, second, to) => {
                let points = [last, place!(first), place!(second), place!(to)];
                for step in 1..=CURVE {
                    let t = step as f32 / CURVE as f32;
                    let s = 1.0 - t;
                    let parts = [s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t];
                    let at = |k: usize| (0..4).map(|i| parts[i] * points[i][k]).sum();
                    line(&mut last, [at(0), at(1)]);
                }
            }
            Command::Close => line(&mut last, start),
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
