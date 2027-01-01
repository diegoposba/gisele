//! Ce que les représentations d'une couche ont en commun : le type choisi, l'aspect d'une ligne de
//! leur légende, et les palettes.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use gisele_core::layer::GeometryKind;
use gisele_core::projection::Projection;
use gisele_core::style::{LayerStyle, shaded};
use gisele_render::{Classes, Heat, Sizes, Tint};
use serde::{Deserialize, Serialize};

use crate::bivariate::Crossing;
use crate::categories::Sorting;
use crate::choropleth::Grading;
use crate::filters::{Columns, Facts, Hidden, Kept};
use crate::h3::{Cells, Gathered, Hexagons, Locating};
use crate::heat::{Heatmap, Melted, Weighing};
use crate::layers::{LayerInfo, LayerList, LayerState};
use crate::size::{Arranged, Sizing};

/// Contour commun aux polygones, si on en demande un : il ne rappelle aucune des couleurs.
pub const NEUTRAL: [u8; 3] = [0x4d, 0x49, 0x43];

/// Façon de représenter une couche.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    /// Le même aspect pour toutes les entités.
    #[default]
    Simple,
    Categories,
    Choropleth,
    Bivariate,
    Size,
    Heatmap,
    /// Entités regroupées par hexagone.
    H3,
}

impl Look {
    pub fn is_simple(&self) -> bool {
        *self == Self::Simple
    }
}

/// Aspect d'une ligne de la légende : une catégorie, ou une classe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// Écrit par l'utilisateur. `None` : ce qu'elle contient.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub color: [u8; 3],
    /// Contour des polygones et des points. `None` : assorti à la couleur.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline: Option<[u8; 3]>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// Des hachures, de la couleur du contour, sur l'intérieur des polygones.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hatched: bool,
}

impl Entry {
    pub fn new(color: [u8; 3]) -> Self {
        Self {
            name: None,
            color,
            outline: None,
            hidden: false,
            hatched: false,
        }
    }

    /// Un nom fait d'espaces n'en est pas un.
    pub fn settled(mut self) -> Self {
        self.name = settled(self.name);
        self
    }
}

/// Un nom écrit à la main, sans les espaces autour. Vide, il redevient celui d'origine.
pub fn settled(name: Option<String>) -> Option<String> {
    let name = name?.trim().to_owned();
    (!name.is_empty()).then_some(name)
}

/// Réglages de la légende entière.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Legend {
    /// Son titre. `None` : le nom du champ.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Voir `design/palettes.json`. Vide si les couleurs n'en viennent pas.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub palette: String,
    #[serde(default)]
    pub reversed: bool,
    /// Entités sans valeur.
    pub empty: Entry,
    /// Toutes les entités ont le même contour, `outline`, au lieu du leur.
    #[serde(default)]
    pub same_outline: bool,
    #[serde(default = "neutral")]
    pub outline: [u8; 3],
}

fn neutral() -> [u8; 3] {
    NEUTRAL
}

impl Legend {
    /// `kind`, `style` : ceux de la couche.
    pub fn new(palette: &str, kind: Option<GeometryKind>, style: &LayerStyle) -> Self {
        Self {
            title: None,
            palette: palette.to_owned(),
            reversed: false,
            empty: Entry::new(rgb(&palettes().empty)),
            same_outline: false,
            outline: match kind {
                Some(GeometryKind::Points) => style.ring,
                _ => NEUTRAL,
            },
        }
    }

    /// Celle d'un autre champ : seuls la palette, le contour et les hachures restent.
    pub fn renewed(&self) -> Self {
        Self {
            title: None,
            empty: Entry {
                hatched: self.empty.hatched,
                ..Entry::new(rgb(&palettes().empty))
            },
            ..self.clone()
        }
    }

    /// Écarte ce qui n'a pas de sens, dans un projet retouché.
    pub fn settled(mut self) -> Self {
        self.set_title(self.title.clone());
        self.empty = self.empty.settled();
        self
    }

    pub fn set_title(&mut self, title: Option<String>) {
        self.title = settled(title);
    }

    pub fn tint(&self, entry: &Entry) -> Tint {
        Tint {
            fill: entry.color,
            outline: match entry.outline {
                _ if self.same_outline => self.outline,
                Some(own) => own,
                None => shaded(entry.color),
            },
            hatched: entry.hatched,
        }
    }
}

/// Couleurs que donnent des catégories ou des classes.
#[derive(Debug, Clone)]
pub struct Colors {
    pub classes: Classes,
    /// Pour chaque teinte, vrai si sa ligne est cachée.
    pub hidden: Vec<bool>,
}

impl Colors {
    /// `of` : rang de chaque entité parmi `entries`. `outline` : légende dont viennent les contours.
    pub fn new<'a>(
        of: &Arc<Vec<u32>>,
        entries: impl IntoIterator<Item = &'a Entry>,
        outline: &Legend,
    ) -> Self {
        let entries = entries.into_iter();
        let entries = entries.map(|entry| (outline.tint(entry), entry.hidden));
        let (tints, hidden) = entries.unzip();
        Self {
            classes: Classes {
                of: of.clone(),
                tints: Arc::new(tints),
            },
            hidden,
        }
    }
}

/// Ce que la carte doit savoir des couleurs d'une couche.
#[derive(Debug, Clone, PartialEq)]
pub enum Paint {
    /// Celle de son style.
    Plain,
    Classes(Classes),
    /// Chaque entité a aussi sa taille.
    Sized(Classes, Sizes),
    Heat(Heat),
    /// Des hexagones, à la place de ses entités ou dessous.
    Hexagons(Cells),
    /// On les calcule : elle garde l'aspect qu'elle a.
    Awaited,
}

/// Entités d'une couche, rangées comme le demande sa représentation.
pub enum Shading {
    Sorted(Arc<Sorting>),
    Graded(Arc<Grading>),
    Crossed(Arc<Crossing>),
    Sized(Arc<Sizing>),
    Weighed(Arc<Weighing>),
    Located(Arc<Locating>),
}

impl Shading {
    /// Champ qui n'existe pas, ou plus.
    pub fn lost(&self) -> Option<&str> {
        match self {
            Self::Sorted(sorting) => sorting.lost(),
            Self::Graded(grading) => grading.lost(),
            Self::Crossed(crossing) => crossing.lost(),
            Self::Sized(sizing) => sizing.lost(),
            Self::Weighed(weighing) => weighing.lost(),
            Self::Located(locating) => locating.lost(),
        }
    }
}

/// Ce qu'une couche montre d'après ses entités gardées, une fois placées sur la carte. C'est long :
/// tout se prépare à l'écart du fil principal.
#[derive(Debug, Clone)]
pub enum Arrangement {
    Circles(Arc<Arranged>),
    Density(Arc<Melted>),
    Hexagons(Arc<Gathered>),
}

impl Arrangement {
    /// C'est celui de cette couche, si elle garde ces entités dans cette projection.
    pub fn answers(&self, layer: &LayerInfo, kept: &Option<Arc<Kept>>, map: Projection) -> bool {
        match self {
            Self::Circles(arranged) => {
                let sizing = layer.sizing.as_ref().filter(|_| layer.is_sized());
                sizing.is_some_and(|sizing| arranged.answers(sizing, &layer.veil(), kept, map))
            }
            Self::Density(melted) => layer.is_weighed() && layer.melts_into(melted, kept, map),
            Self::Hexagons(gathered) => layer.gathers_into(gathered, kept, map),
        }
    }
}

impl Columns {
    /// Range les entités d'une couche, d'après leur couleur puis d'après leur taille. `facts` : ses
    /// données, qui peuvent venir d'être relues. Rien, si elles ont toutes le même aspect.
    pub fn shadings(&self, layer: &LayerInfo, facts: Facts) -> Result<Vec<Shading>, &'static str> {
        let colors = self.coloring(layer, facts)?;
        let sizes = layer
            .shown_size()
            .map(|size| self.sizing(layer, size, facts));
        let sizes = sizes
            .transpose()?
            .map(|sizing| Shading::Sized(Arc::new(sizing)));
        let weights = self.weights(layer, facts)?;
        Ok((colors.into_iter().chain(sizes).chain(weights)).collect())
    }

    /// Premier rangement que la couche attend.
    pub fn missing(&self, layer: &LayerInfo) -> Result<Option<Shading>, &'static str> {
        if !layer.is_colored() {
            return self.coloring(layer, layer.facts());
        }
        if layer.is_uncounted() {
            return self.weights(layer, layer.facts());
        }
        let size = layer.shown_size().filter(|_| !layer.is_sized());
        let sizing = size.map(|size| self.sizing(layer, size, layer.facts()));
        Ok(sizing
            .transpose()?
            .map(|sizing| Shading::Sized(Arc::new(sizing))))
    }

    /// Ce que compte chaque entité d'une densité, ou d'un hexagone.
    fn weights(&self, layer: &LayerInfo, facts: Facts) -> Result<Option<Shading>, &'static str> {
        if let Some(hexagons) = layer.shown_hexagons() {
            let locating = self.locating(layer, hexagons, facts)?;
            return Ok(Some(Shading::Located(Arc::new(locating))));
        }
        let weighing = layer.shown_heatmap().map(|map| self.weighing(map, facts));
        Ok(weighing
            .transpose()?
            .map(|weighing| Shading::Weighed(Arc::new(weighing))))
    }

    fn coloring(&self, layer: &LayerInfo, facts: Facts) -> Result<Option<Shading>, &'static str> {
        Ok(if let Some(categories) = layer.shown_categories() {
            Some(Shading::Sorted(Arc::new(self.sorting(categories, facts)?)))
        } else if let Some(choropleth) = layer.shown_choropleth() {
            Some(Shading::Graded(Arc::new(self.grading(choropleth, facts)?)))
        } else if let Some(bivariate) = layer.shown_bivariate() {
            Some(Shading::Crossed(Arc::new(self.crossing(bivariate, facts)?)))
        } else {
            None
        })
    }
}

impl LayerInfo {
    /// Type d'où viennent ses couleurs : le sien, ou celui que suivent ses tailles.
    pub fn hue(&self) -> Look {
        match &self.size {
            Some(size) if self.look == Look::Size => size.color,
            _ => self.look,
        }
    }

    /// Montre les couleurs de ce type : elles sont déjà celles de ses tailles, ou il devient le sien.
    pub fn turn_to(&mut self, look: Look) {
        if self.hue() != look {
            self.look = look;
        }
    }

    /// Légende dont viennent ses contours. `own` : celle de ses couleurs.
    pub fn outlines<'a>(&'a self, own: &'a Legend) -> &'a Legend {
        self.shown_size().map_or(own, |size| &size.legend)
    }

    /// Ce que sa légende retire de la carte. La table garde ces entités.
    pub fn hidden(&self) -> Option<Hidden> {
        // Des tailles ne perdent que leurs cercles et leurs traits : voir `size.rs`.
        if self.look == Look::Size {
            return None;
        }
        let categories = self.shown_categories().and_then(|c| c.hidden());
        let classes = self.shown_choropleth().and_then(|c| c.hidden());
        let cells = self.shown_bivariate().and_then(|b| b.hidden());
        (categories.map(Hidden::Values))
            .or(classes.map(Hidden::Classes))
            .or(cells.map(Hidden::Cells))
    }

    /// Prend ce rangement, s'il est encore d'actualité.
    pub fn shaded_by(&mut self, shading: &Shading) {
        match shading {
            Shading::Sorted(sorting) => self.sorted_by(sorting),
            Shading::Graded(grading) => self.graded_by(grading),
            Shading::Crossed(crossing) => self.crossed_by(crossing),
            Shading::Sized(sizing) => self.sized_by(sizing),
            Shading::Weighed(weighing) => self.weighed_by(weighing),
            Shading::Located(locating) => self.located_by(locating),
        }
    }

    /// Prépare ses cercles, sa densité ou ses hexagones, pour ces entités et cette projection. `None` : elle n'en
    /// montre pas, ou son champ manque.
    pub fn arrange(
        &self,
        kept: &Option<Arc<Kept>>,
        map: Projection,
    ) -> Result<Option<Arrangement>, &'static str> {
        if let Some(sizing) = self.sizing.as_ref().filter(|_| self.is_sized()) {
            let arranged = Arranged::new(sizing, self.veil(), kept, map)?;
            return Ok(Some(Arrangement::Circles(arranged)));
        }
        let gathered = self.gather(kept, map).transpose()?;
        let melted = self.melt(kept, map).transpose()?;
        Ok((gathered.map(Arrangement::Hexagons)).or(melted.map(Arrangement::Density)))
    }

    /// Prend ces cercles, cette densité ou ces hexagones, s'ils sont encore d'actualité.
    pub fn arranged_by(&mut self, arrangement: &Arrangement) {
        match arrangement {
            Arrangement::Circles(arranged) => self.circled_by(arranged),
            Arrangement::Density(melted) => self.melted_by(melted),
            Arrangement::Hexagons(gathered) => self.gathered_by(gathered),
        }
    }

    /// Ses cercles, sa densité ou ses hexagones sont à refaire.
    pub fn is_unarranged(&self) -> bool {
        self.is_uncircled() || self.is_unmelted() || self.is_ungathered()
    }

    /// Ses entités attendent d'être rangées.
    pub fn is_unshaded(&self) -> bool {
        let ready = self.state == LayerState::Ready && self.is_drawn();
        let unsized_yet = self.shown_size().is_some() && !self.is_sized();
        ready && (!self.is_colored() || unsized_yet || self.is_uncounted())
    }

    /// On ne sait pas encore ce que compte chacune de ses entités.
    fn is_uncounted(&self) -> bool {
        self.shown_heatmap().is_some() && !self.is_weighed()
            || self.shown_hexagons().is_some() && !self.is_located()
    }

    /// Ses couleurs sont celles de ses réglages, ou elle n'en demande pas.
    pub fn is_colored(&self) -> bool {
        (self.shown_categories().is_none() || self.is_sorted())
            && (self.shown_choropleth().is_none() || self.is_graded())
            && (self.shown_bivariate().is_none() || self.is_crossed())
    }

    /// Couleurs de ses entités. `None` : elles n'en ont pas à elles, ou leur champ n'existe plus.
    pub fn colors(&self) -> Option<Colors> {
        (self.sorted())
            .or_else(|| self.graded())
            .or_else(|| self.crossed())
    }

    pub fn paint(&self) -> Paint {
        if !self.is_colored() {
            return Paint::Awaited;
        }
        if let Some(map) = self.shown_heatmap() {
            return self.heated(map);
        }
        if self.shown_hexagons().is_some() {
            return self.hexed();
        }
        match (self.shown_size(), self.colors()) {
            (Some(size), colors) => self.sized(size, colors),
            (None, Some(colors)) => Paint::Classes(colors.classes),
            (None, None) => Paint::Plain,
        }
    }

    /// Montre de nouveau toutes les lignes de sa légende.
    pub fn show_all(&mut self) {
        if let Some(categories) = &mut self.categories {
            categories.show_all();
        }
        if let Some(choropleth) = &mut self.choropleth {
            choropleth.shades.show_all();
        }
        if let Some(hexagons) = &mut self.hexagons {
            hexagons.shades.show_all();
        }
        if let Some(bivariate) = &mut self.bivariate {
            bivariate.show_all();
        }
    }

    /// Des champs vont disparaître : les représentations qui en dépendent aussi.
    pub fn forget_fields(&mut self, stays: impl Fn(&str) -> bool) {
        if self.categories.as_ref().is_some_and(|c| !stays(&c.field)) {
            (self.categories, self.sorting) = (None, None);
            self.leave(Look::Categories);
        }
        let choropleth = self.choropleth.as_ref();
        if choropleth.is_some_and(|c| !c.measure.fields().all(&stays)) {
            (self.choropleth, self.grading) = (None, None);
            self.leave(Look::Choropleth);
        }
        let bivariate = self.bivariate.as_ref();
        let mut fields = bivariate.iter().flat_map(|b| &b.axes);
        if !fields.all(|axis| axis.measure.fields().all(&stays)) {
            (self.bivariate, self.crossing) = (None, None);
            self.leave(Look::Bivariate);
        }
        let size = self.size.as_ref();
        if size.is_some_and(|s| !s.measure.fields().all(&stays)) {
            (self.size, self.sizing, self.arranged) = (None, None, None);
            self.leave(Look::Size);
        }
        let field = self.heatmap.as_ref().and_then(Heatmap::field);
        if field.is_some_and(|field| !stays(field)) {
            (self.heatmap, self.weighing, self.melted) = (None, None, None);
            self.leave(Look::Heatmap);
        }
        let field = self.hexagons.as_ref().and_then(Hexagons::field);
        if field.is_some_and(|field| !stays(field)) {
            (self.hexagons, self.locating, self.gathered) = (None, None, None);
            self.leave(Look::H3);
        }
        if self.labels.as_ref().is_some_and(|l| !stays(&l.field)) {
            (self.labels, self.lettering, self.anchored) = (None, None, None);
        }
        if let Some(labels) = &mut self.labels
            && labels.priority.as_ref().is_some_and(|p| !stays(&p.field))
        {
            labels.priority = None;
        }
    }

    /// Ce type n'a plus de réglages : elle et ses tailles reprennent une seule couleur.
    fn leave(&mut self, look: Look) {
        if self.look == look {
            self.look = Look::Simple;
        }
        if let Some(size) = self.size.as_mut().filter(|size| size.color == look) {
            size.colored_by(Look::Simple, self.style.ring);
        }
    }

    /// Légende d'un type.
    fn legend(&mut self, look: Look) -> Option<&mut Legend> {
        match look {
            Look::Simple => None,
            Look::Categories => self.categories.as_mut().map(|c| &mut c.legend),
            Look::Choropleth => self.choropleth.as_mut().map(|c| &mut c.shades.legend),
            Look::Bivariate => self.bivariate.as_mut().map(|b| &mut b.legend),
            Look::Size => self.size.as_mut().map(|s| &mut s.legend),
            Look::Heatmap => self.heatmap.as_mut().map(|h| &mut h.legend),
            Look::H3 => self.hexagons.as_mut().map(|h| &mut h.shades.legend),
        }
    }
}

impl LayerList {
    pub fn set_look(&mut self, id: u32, look: Look) {
        if let Some(rank) = self.rank(id) {
            let layer = &mut self.layers[rank];
            layer.look = look;
            // Ces deux-là n'ont pas de champ à attendre.
            if look == Look::Heatmap && layer.heatmap.is_none() {
                layer.heatmap = Some(Heatmap::new(layer));
            }
            if look == Look::H3 && layer.hexagons.is_none() {
                layer.hexagons = Some(Hexagons::new(layer));
            }
        }
    }

    /// Change une ligne d'une légende. `look` : son type, car une couche peut en montrer deux, celle
    /// des tailles et celle des couleurs. `rank` : celui d'une valeur ou d'une classe. `None` :
    /// « Sans valeur ».
    pub fn set_entry(&mut self, id: u32, look: Look, rank: Option<u32>, entry: Entry) {
        let Some(place) = self.rank(id) else {
            return;
        };
        let layer = &mut self.layers[place];
        let known = match look {
            Look::Simple | Look::Heatmap => None,
            Look::Categories => layer.categories.as_mut().and_then(|c| c.entry(rank)),
            Look::Choropleth => layer.choropleth.as_mut().and_then(|c| c.shades.entry(rank)),
            Look::Bivariate => layer.bivariate.as_mut().and_then(|b| b.entry(rank)),
            Look::Size => layer.size.as_mut().and_then(|s| s.entry(rank)),
            Look::H3 => layer.hexagons.as_mut().and_then(|h| h.shades.entry(rank)),
        };
        if let Some(known) = known {
            *known = entry.settled();
        }
    }

    pub fn set_legend_title(&mut self, id: u32, look: Look, title: Option<String>) {
        if let Some(legend) = self.legend(id, look) {
            legend.set_title(title);
        }
    }

    pub fn set_palette(&mut self, id: u32, look: Look, palette: String, reversed: bool) {
        let Some(rank) = self.rank(id) else {
            return;
        };
        let layer = &mut self.layers[rank];
        match look {
            Look::Simple | Look::Size => {}
            Look::Categories => {
                if let Some(categories) = &mut layer.categories {
                    categories.set_palette(palette, reversed);
                }
            }
            Look::Choropleth => {
                if let Some(choropleth) = &mut layer.choropleth {
                    choropleth.shades.set_palette(palette, reversed);
                }
            }
            Look::H3 => {
                if let Some(hexagons) = &mut layer.hexagons {
                    hexagons.shades.set_palette(palette, reversed);
                }
            }
            Look::Heatmap => {
                if let Some(map) = &mut layer.heatmap {
                    (map.legend.palette, map.legend.reversed) = (palette, reversed);
                }
            }
            // Chacun de ses deux nombres s'inverse à part.
            Look::Bivariate => {
                if let Some(bivariate) = &mut layer.bivariate {
                    bivariate.set_palette(palette);
                }
            }
        }
    }

    /// `same` : `color` pour toutes les entités, au lieu du contour de chaque ligne.
    pub fn set_outline(&mut self, id: u32, look: Look, same: bool, color: [u8; 3]) {
        if let Some(legend) = self.legend(id, look) {
            (legend.same_outline, legend.outline) = (same, color);
        }
    }

    fn legend(&mut self, id: u32, look: Look) -> Option<&mut Legend> {
        let rank = self.rank(id)?;
        self.layers[rank].legend(look)
    }
}

#[derive(Deserialize)]
pub struct Palettes {
    pub categories: Vec<Palette>,
    ramps: Vec<Codes>,
    heats: Vec<Palette>,
    grids: Vec<Palette>,
    pub empty: String,
}

#[derive(Deserialize)]
pub struct Palette {
    pub id: String,
    pub colors: Vec<String>,
}

#[derive(Deserialize)]
struct Codes {
    id: String,
    diverging: bool,
    colors: Vec<String>,
}

/// Palettes de `design/source/directions.mjs`, que l'interface lit aussi.
pub fn palettes() -> &'static Palettes {
    static PALETTES: OnceLock<Palettes> = OnceLock::new();
    PALETTES.get_or_init(|| {
        let text = include_str!("../../design/palettes.json");
        serde_json::from_str(text).expect("fichier écrit par design/source/tokens.mjs")
    })
}

/// Couleurs qui suivent celles de chaque palette, pour un champ qui a beaucoup de valeurs. Toutes
/// différentes.
fn sequels() -> &'static HashMap<String, Vec<[u8; 3]>> {
    static SEQUELS: OnceLock<HashMap<String, Vec<[u8; 3]>>> = OnceLock::new();
    SEQUELS.get_or_init(|| {
        let text = include_str!("../../design/suites.json");
        let codes: HashMap<String, Vec<String>> =
            serde_json::from_str(text).expect("fichier écrit par design/source/tokens.mjs");
        let read = |codes: Vec<String>| codes.iter().map(|code| rgb(code)).collect();
        (codes.into_iter().map(|(id, codes)| (id, read(codes)))).collect()
    })
}

/// Lit « #d59530 ».
pub fn rgb(code: &str) -> [u8; 3] {
    let code = u32::from_str_radix(code.trim_start_matches('#'), 16).unwrap_or_default();
    let [_, color @ ..] = code.to_be_bytes();
    color
}

/// Première palette de catégories.
pub fn first_palette() -> &'static str {
    &palettes().categories[0].id
}

/// Couleurs d'une palette, puis leur suite. Un nom inconnu, dans un projet retouché, donne la
/// première. Inverser ne change que l'ordre des couleurs que montre la palette.
pub fn colors(palette: &str, reversed: bool) -> Vec<[u8; 3]> {
    let all = &palettes().categories;
    let found = all.iter().find(|one| one.id == palette).unwrap_or(&all[0]);
    let mut colors: Vec<_> = found.colors.iter().map(|code| rgb(code)).collect();
    if reversed {
        colors.reverse();
    }
    colors.extend(sequels().get(&found.id).into_iter().flatten());
    colors
}

/// Première palette de choroplèthes bivariées.
pub fn first_grid() -> &'static str {
    &palettes().grids[0].id
}

/// Les neuf couleurs d'une grille, trois par trois. Un nom inconnu donne la première.
pub fn grid(palette: &str) -> Vec<[u8; 3]> {
    let all = &palettes().grids;
    let found = all.iter().find(|one| one.id == palette).unwrap_or(&all[0]);
    found.colors.iter().map(|code| rgb(code)).collect()
}

/// Palette en dégradé, pour un nombre.
pub struct Ramp {
    pub id: String,
    /// Deux teintes, de part et d'autre d'un milieu clair. Sinon, du clair au foncé.
    pub diverging: bool,
    /// À pas égaux.
    colors: Vec<[u8; 3]>,
}

/// Première palette de choroplèthes.
pub fn first_ramp() -> &'static str {
    &ramps()[0].id
}

fn ramps() -> &'static [Ramp] {
    static RAMPS: OnceLock<Vec<Ramp>> = OnceLock::new();
    RAMPS.get_or_init(|| {
        let ramps = palettes().ramps.iter().map(|codes| Ramp {
            id: codes.id.clone(),
            diverging: codes.diverging,
            colors: codes.colors.iter().map(|code| rgb(code)).collect(),
        });
        ramps.collect()
    })
}

/// Première palette de densités.
pub fn first_heat() -> &'static str {
    &palettes().heats[0].id
}

/// Dégradé d'une densité : l'un des siens, ou celui d'une choroplèthe qui n'a qu'une teinte. Un nom
/// inconnu donne le premier des siens.
pub fn heat(palette: &str) -> &'static Ramp {
    static HEATS: OnceLock<Vec<Ramp>> = OnceLock::new();
    let own = HEATS.get_or_init(|| {
        let heats = palettes().heats.iter().map(|palette| Ramp {
            id: palette.id.clone(),
            diverging: false,
            colors: palette.colors.iter().map(|code| rgb(code)).collect(),
        });
        heats.collect()
    });
    let shared = ramps().iter().filter(|ramp| !ramp.diverging);
    let mut all = own.iter().chain(shared);
    all.find(|one| one.id == palette).unwrap_or(&own[0])
}

/// Un nom inconnu donne la première, comme pour les catégories.
pub fn ramp(palette: &str) -> &'static Ramp {
    let all = ramps();
    all.iter().find(|one| one.id == palette).unwrap_or(&all[0])
}

impl Ramp {
    pub fn colors(&self, reversed: bool) -> Vec<[u8; 3]> {
        let mut colors = self.colors.clone();
        if reversed {
            colors.reverse();
        }
        colors
    }

    /// Couleur à un endroit du dégradé, de 0 à 1.
    pub fn at(&self, place: f64, reversed: bool) -> [u8; 3] {
        let place = if reversed { 1.0 - place } else { place };
        let place = place.clamp(0.0, 1.0) * (self.colors.len() - 1) as f64;
        let (from, to) = (place as usize, place.ceil() as usize);
        let mix = |i: usize| {
            let [from, to] = [from, to].map(|rank| f64::from(self.colors[rank][i]));
            (from + (to - from) * place.fract()).round() as u8
        };
        [mix(0), mix(1), mix(2)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ramp_goes_from_end_to_end() {
        let ocre = ramp("ocre");
        assert_eq!(
            (ocre.at(0.0, false), ocre.at(1.0, true)),
            (ocre.colors[0], ocre.colors[0])
        );
        assert_eq!(ocre.at(1.0, false), *ocre.colors.last().unwrap());
        assert_eq!(ocre.at(0.5, false), ocre.colors[32]);
        assert_eq!(ramp("inconnue").id, first_ramp());
        assert!(ramp("terre-et-ardoise").diverging && !ocre.diverging);
        let light = |[r, g, b]: [u8; 3]| u32::from(r) + u32::from(g) + u32::from(b);
        for ramp in ramps().iter().filter(|ramp| !ramp.diverging) {
            let lights: Vec<_> = (0..=20)
                .map(|i| light(ramp.at(f64::from(i) / 20.0, false)))
                .collect();
            assert!(
                lights.is_sorted_by(|a, b| a > b),
                "{} : {lights:?}",
                ramp.id
            );
        }
    }
}
