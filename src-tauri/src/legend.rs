//! Ce que les représentations d'une couche ont en commun : le type choisi, l'aspect d'une ligne de
//! leur légende, et les palettes.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use gisele_core::layer::GeometryKind;
use gisele_core::style::{LayerStyle, shaded};
use gisele_render::{Classes, Sizes, Tint};
use serde::{Deserialize, Serialize};

use crate::bivariate::Crossing;
use crate::categories::Sorting;
use crate::choropleth::Grading;
use crate::filters::{Columns, Facts, Hidden};
use crate::layers::{LayerInfo, LayerList, LayerState};
use crate::size::Sizing;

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

/// Ce que la carte doit savoir des couleurs d'une couche.
#[derive(Debug, Clone, PartialEq)]
pub enum Paint {
    /// Celle de son style.
    Plain,
    Classes(Classes),
    /// Chaque entité a aussi sa taille.
    Sized(Classes, Sizes),
    /// On les calcule : elle garde l'aspect qu'elle a.
    Awaited,
}

/// Entités d'une couche, rangées comme le demande sa représentation.
pub enum Shading {
    Sorted(Arc<Sorting>),
    Graded(Arc<Grading>),
    Crossed(Arc<Crossing>),
    Sized(Arc<Sizing>),
}

impl Shading {
    /// Champ qui n'existe pas, ou plus.
    pub fn lost(&self) -> Option<&str> {
        match self {
            Self::Sorted(sorting) => sorting.lost(),
            Self::Graded(grading) => grading.lost(),
            Self::Crossed(crossing) => crossing.lost(),
            Self::Sized(sizing) => sizing.lost(),
        }
    }
}

impl Columns {
    /// Range les entités d'une couche. `facts` : ses données, qui peuvent venir d'être relues.
    /// `None` : elles ont toutes le même aspect.
    pub fn shading(
        &self,
        layer: &LayerInfo,
        facts: Facts,
    ) -> Result<Option<Shading>, &'static str> {
        Ok(if let Some(categories) = layer.shown_categories() {
            Some(Shading::Sorted(Arc::new(self.sorting(categories, facts)?)))
        } else if let Some(choropleth) = layer.shown_choropleth() {
            Some(Shading::Graded(Arc::new(self.grading(choropleth, facts)?)))
        } else if let Some(bivariate) = layer.shown_bivariate() {
            Some(Shading::Crossed(Arc::new(self.crossing(bivariate, facts)?)))
        } else if let Some(size) = layer.shown_size() {
            Some(Shading::Sized(Arc::new(self.sizing(layer, size, facts)?)))
        } else {
            None
        })
    }
}

impl LayerInfo {
    /// Ce que sa légende retire de la carte. La table garde ces entités.
    pub fn hidden(&self) -> Option<Hidden> {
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
        }
    }

    /// Ses entités attendent d'être rangées.
    pub fn is_unshaded(&self) -> bool {
        let ready = self.state == LayerState::Ready && self.is_drawn();
        ready
            && (self.shown_categories().is_some() && !self.is_sorted()
                || self.shown_choropleth().is_some() && !self.is_graded()
                || self.shown_bivariate().is_some() && !self.is_crossed()
                || self.shown_size().is_some() && !self.is_sized())
    }

    pub fn paint(&self) -> Paint {
        let (ready, classes) = if self.shown_categories().is_some() {
            (self.is_sorted(), self.sorted())
        } else if self.shown_choropleth().is_some() {
            (self.is_graded(), self.graded())
        } else if self.shown_bivariate().is_some() {
            (self.is_crossed(), self.crossed())
        } else if self.shown_size().is_some() {
            return self.sized();
        } else {
            return Paint::Plain;
        };
        match classes {
            _ if !ready => Paint::Awaited,
            Some(classes) => Paint::Classes(classes),
            None => Paint::Plain,
        }
    }

    /// Montre de nouveau toutes les lignes de sa légende.
    pub fn show_all(&mut self) {
        if let Some(categories) = &mut self.categories {
            categories.show_all();
        }
        if let Some(choropleth) = &mut self.choropleth {
            choropleth.show_all();
        }
        if let Some(bivariate) = &mut self.bivariate {
            bivariate.show_all();
        }
    }

    /// Des champs vont disparaître : les représentations qui en dépendent aussi.
    pub fn forget_fields(&mut self, stays: impl Fn(&str) -> bool) {
        if self.categories.as_ref().is_some_and(|c| !stays(&c.field)) {
            (self.categories, self.sorting) = (None, None);
            if self.look == Look::Categories {
                self.look = Look::Simple;
            }
        }
        let choropleth = self.choropleth.as_ref();
        if choropleth.is_some_and(|c| !c.measure.fields().all(&stays)) {
            (self.choropleth, self.grading) = (None, None);
            if self.look == Look::Choropleth {
                self.look = Look::Simple;
            }
        }
        let bivariate = self.bivariate.as_ref();
        let mut fields = bivariate.iter().flat_map(|b| &b.axes);
        if !fields.all(|axis| axis.measure.fields().all(&stays)) {
            (self.bivariate, self.crossing) = (None, None);
            if self.look == Look::Bivariate {
                self.look = Look::Simple;
            }
        }
        let size = self.size.as_ref();
        if size.is_some_and(|s| !s.measure.fields().all(&stays)) {
            (self.size, self.sizing, self.arranged) = (None, None, None);
            if self.look == Look::Size {
                self.look = Look::Simple;
            }
        }
    }

    /// Légende du type choisi.
    fn legend(&mut self) -> Option<&mut Legend> {
        match self.look {
            Look::Simple => None,
            Look::Categories => self.categories.as_mut().map(|c| &mut c.legend),
            Look::Choropleth => self.choropleth.as_mut().map(|c| &mut c.legend),
            Look::Bivariate => self.bivariate.as_mut().map(|b| &mut b.legend),
            Look::Size => self.size.as_mut().map(|s| &mut s.legend),
        }
    }
}

impl LayerList {
    pub fn set_look(&mut self, id: u32, look: Look) {
        if let Some(rank) = self.rank(id) {
            self.layers[rank].look = look;
        }
    }

    /// Change une ligne de la légende. `rank` : celui d'une valeur ou d'une classe. `None` :
    /// « Sans valeur ».
    pub fn set_entry(&mut self, id: u32, rank: Option<u32>, entry: Entry) {
        let Some(place) = self.rank(id) else {
            return;
        };
        let layer = &mut self.layers[place];
        let known = match layer.look {
            Look::Simple => None,
            Look::Categories => layer.categories.as_mut().and_then(|c| c.entry(rank)),
            Look::Choropleth => layer.choropleth.as_mut().and_then(|c| c.entry(rank)),
            Look::Bivariate => layer.bivariate.as_mut().and_then(|b| b.entry(rank)),
            Look::Size => layer.size.as_mut().and_then(|s| s.entry(rank)),
        };
        if let Some(known) = known {
            *known = entry.settled();
        }
    }

    pub fn set_legend_title(&mut self, id: u32, title: Option<String>) {
        if let Some(legend) = self.legend(id) {
            legend.set_title(title);
        }
    }

    pub fn set_palette(&mut self, id: u32, palette: String, reversed: bool) {
        let Some(rank) = self.rank(id) else {
            return;
        };
        let layer = &mut self.layers[rank];
        match layer.look {
            Look::Simple | Look::Size => {}
            Look::Categories => {
                if let Some(categories) = &mut layer.categories {
                    categories.set_palette(palette, reversed);
                }
            }
            Look::Choropleth => {
                if let Some(choropleth) = &mut layer.choropleth {
                    choropleth.set_palette(palette, reversed);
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
    pub fn set_outline(&mut self, id: u32, same: bool, color: [u8; 3]) {
        if let Some(legend) = self.legend(id) {
            (legend.same_outline, legend.outline) = (same, color);
        }
    }

    fn legend(&mut self, id: u32) -> Option<&mut Legend> {
        let rank = self.rank(id)?;
        self.layers[rank].legend()
    }
}

#[derive(Deserialize)]
pub struct Palettes {
    pub categories: Vec<Palette>,
    ramps: Vec<Codes>,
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

/// Un nom inconnu donne la première, comme pour les catégories.
pub fn ramp(palette: &str) -> &'static Ramp {
    let all = ramps();
    all.iter().find(|one| one.id == palette).unwrap_or(&all[0])
}

impl Ramp {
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
