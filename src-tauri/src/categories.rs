//! Catégories : une couleur par valeur d'un champ. La couche retient les valeurs choisies et leur
//! aspect ; le rang de chaque entité se calcule à l'écart du fil principal.

use std::sync::{Arc, OnceLock, Weak};

use gisele_io::{
    Attributes, ColumnSummary, ColumnValues, Filter, Rule, Value, firsts, same_values,
};
use gisele_render::Classes;
use serde::ser::SerializeStruct;
use serde::{Deserialize, Serialize, Serializer};

use crate::filters::{Columns, VALUES, features};
use crate::layers::{LayerInfo, LayerList, LayerState};

/// Valeurs qui reçoivent une couleur d'elles-mêmes. Au-delà, l'œil ne les distingue plus.
const MOST: usize = 8;

/// Façon de représenter une couche.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    /// Le même aspect pour toutes les entités.
    #[default]
    Simple,
    Categories,
}

impl Look {
    pub fn is_simple(&self) -> bool {
        *self == Self::Simple
    }
}

/// Une ligne de la légende.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// Écrit par l'utilisateur. `None` : l'interface dit de quoi il s'agit.
    #[serde(default)]
    pub name: Option<String>,
    pub color: [u8; 3],
    #[serde(default)]
    pub hidden: bool,
}

impl Entry {
    fn new(color: [u8; 3]) -> Self {
        Self {
            name: None,
            color,
            hidden: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Category {
    pub value: Value,
    #[serde(flatten)]
    pub entry: Entry,
}

/// Réglages gardés par la couche, même quand elle est représentée autrement.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Categories {
    pub field: String,
    /// Titre de la légende. `None` : le nom du champ.
    #[serde(default)]
    pub title: Option<String>,
    /// Voir `design/palettes.json`.
    pub palette: String,
    #[serde(default)]
    pub reversed: bool,
    /// Dans l'ordre de la légende.
    pub items: Vec<Category>,
    /// Entités dont la valeur n'est pas dans la liste, et entités sans valeur.
    pub other: Entry,
    pub empty: Entry,
}

#[derive(Deserialize)]
struct Palettes {
    categories: Vec<Palette>,
    other: String,
    empty: String,
}

#[derive(Deserialize)]
struct Palette {
    id: String,
    colors: Vec<String>,
}

/// Palettes de `design/source/directions.mjs`, que l'interface lit aussi.
fn palettes() -> &'static Palettes {
    static PALETTES: OnceLock<Palettes> = OnceLock::new();
    PALETTES.get_or_init(|| {
        let text = include_str!("../../design/palettes.json");
        serde_json::from_str(text).expect("fichier écrit par design/source/tokens.mjs")
    })
}

/// Lit « #d59530 ».
fn rgb(code: &str) -> [u8; 3] {
    let code = u32::from_str_radix(code.trim_start_matches('#'), 16).unwrap_or_default();
    let [_, color @ ..] = code.to_be_bytes();
    color
}

/// Couleurs d'une palette. Un nom inconnu, dans un projet retouché, donne la première.
fn colors(palette: &str, reversed: bool) -> Vec<[u8; 3]> {
    let all = &palettes().categories;
    let found = all.iter().find(|one| one.id == palette).unwrap_or(&all[0]);
    let mut colors: Vec<_> = found.colors.iter().map(|code| rgb(code)).collect();
    if reversed {
        colors.reverse();
    }
    colors
}

impl Categories {
    fn new(field: &str) -> Self {
        Self {
            field: field.to_owned(),
            title: None,
            palette: palettes().categories[0].id.clone(),
            reversed: false,
            items: Vec::new(),
            other: Entry::new(rgb(&palettes().other)),
            empty: Entry::new(rgb(&palettes().empty)),
        }
    }

    /// Les mêmes réglages, avec d'autres valeurs. Celles qui restent gardent leur nom.
    fn with(&self, values: Vec<Value>) -> Self {
        let name = |value: &Value| {
            let mut items = self.items.iter();
            items.find(|item| item.value == *value)?.entry.name.clone()
        };
        let items = values.into_iter().map(|value| Category {
            entry: Entry {
                name: name(&value),
                ..Entry::new([0; 3])
            },
            value,
        });
        let mut next = Self {
            items: items.collect(),
            ..self.clone()
        };
        (next.other.hidden, next.empty.hidden) = (false, false);
        next.paint();
        next
    }

    /// Redonne à chaque valeur sa couleur dans la palette, qui recommence si elle n'y suffit pas.
    fn paint(&mut self) {
        let colors = colors(&self.palette, self.reversed);
        for (item, color) in self.items.iter_mut().zip(colors.iter().cycle()) {
            item.entry.color = *color;
        }
    }

    /// Donne sa propre couleur à une valeur de plus : la première de la palette qui n'est pas prise.
    fn add(&mut self, value: Value) {
        let colors = colors(&self.palette, self.reversed);
        let mut free = colors.iter().filter(|color| {
            let mut items = self.items.iter();
            !items.any(|item| item.entry.color == **color)
        });
        let next = colors[self.items.len() % colors.len()];
        let entry = Entry::new(*free.next().unwrap_or(&next));
        self.items.push(Category { value, entry });
        self.settle();
    }

    /// Écarte ce qui n'a pas de sens : une valeur en double, une case vide, un nom fait d'espaces.
    pub fn settle(&mut self) {
        let mut first = firsts(self.items.iter().map(|item| &item.value)).into_iter();
        self.items.retain(|_| first.next() == Some(true));
        let items = self.items.iter_mut().map(|item| &mut item.entry.name);
        let rest = [&mut self.other.name, &mut self.empty.name, &mut self.title];
        for name in items.chain(rest) {
            *name = (name.take()).and_then(|name| match name.trim() {
                "" => None,
                name => Some(name.to_owned()),
            });
        }
    }

    fn values(&self) -> Vec<Value> {
        self.items.iter().map(|item| item.value.clone()).collect()
    }

    /// Ce que cachent les catégories cachées, écrit comme un filtre. `None` : rien.
    fn hidden(&self) -> Option<Filter> {
        let mut entries: Vec<(&Value, bool)> = (self.items.iter())
            .map(|item| (&item.value, item.entry.hidden))
            .collect();
        entries.push((&Value::Empty, self.empty.hidden));
        // « Autres » ne se dit qu'en creux : tout sauf les valeurs cachées, ou rien que les autres.
        let exclude = !self.other.hidden;
        let listed =
            |(value, hidden): &(&Value, bool)| (*hidden == exclude).then(|| (*value).clone());
        let values: Vec<_> = entries.iter().filter_map(listed).collect();
        let rule = Rule::Values { values, exclude };
        (!exclude || !rule.is_idle()).then(|| Filter {
            column: self.field.clone(),
            rule,
        })
    }

    fn show_all(&mut self) {
        let items = self.items.iter_mut().map(|item| &mut item.entry);
        for entry in items.chain([&mut self.other, &mut self.empty]) {
            entry.hidden = false;
        }
    }
}

/// Rang de chaque entité parmi les valeurs qui ont leur couleur.
#[derive(Debug)]
pub struct Sorting {
    field: String,
    /// Pas toujours dans l'ordre de la légende, qui peut changer sans rien recalculer.
    values: Vec<Value>,
    /// Attributs dont il vient.
    attributes: Weak<Attributes>,
    /// Rang de sa valeur, puis un pour « Autres » et un pour « Sans valeur ». `None` : le champ
    /// n'existe pas, ou plus.
    of: Option<Arc<Vec<u32>>>,
    others: usize,
    empty: bool,
}

/// L'interface a besoin de savoir quelles lignes montrer.
impl Serialize for Sorting {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut sorting = serializer.serialize_struct("Sorting", 3)?;
        sorting.serialize_field("found", &self.is_found())?;
        sorting.serialize_field("others", &self.others)?;
        sorting.serialize_field("empty", &self.empty)?;
        sorting.end()
    }
}

impl Sorting {
    /// `column` : le champ. `None` : il n'existe pas.
    pub fn new(
        categories: &Categories,
        attributes: &Arc<Attributes>,
        column: Option<&ColumnValues>,
    ) -> Self {
        let values = categories.values();
        let ranked = column.map(|column| column.ranked(&values));
        let (others, empty) = (ranked.as_ref()).map_or((0, false), |r| (r.others, r.empty));
        Self {
            field: categories.field.clone(),
            values,
            attributes: Arc::downgrade(attributes),
            of: ranked.map(|ranked| Arc::new(ranked.of)),
            others,
            empty,
        }
    }

    /// Le champ existe.
    pub fn is_found(&self) -> bool {
        self.of.is_some()
    }

    fn suits(&self, categories: &Categories) -> bool {
        self.field == categories.field && same_values(&self.values, &categories.values())
    }

    fn classes(&self, categories: &Categories) -> Option<Classes> {
        let color = |value: &Value| {
            let mut items = categories.items.iter();
            let item = items.find(|item| item.value == *value);
            item.map_or(categories.other.color, |item| item.entry.color)
        };
        let colors = self.values.iter().map(color);
        Some(Classes {
            of: self.of.clone()?,
            colors: colors
                .chain([categories.other.color, categories.empty.color])
                .collect(),
        })
    }
}

/// Ce que la carte doit savoir des couleurs d'une couche.
#[derive(Debug, Clone, PartialEq)]
pub enum Paint {
    /// Celle de son style.
    Plain,
    Classes(Classes),
    /// On les calcule : elle garde celles qu'elle a.
    Awaited,
}

impl LayerInfo {
    /// Catégories qu'elle montre, si elle est représentée ainsi.
    pub fn shown_categories(&self) -> Option<&Categories> {
        let shown = self.categories.as_ref();
        shown.filter(|_| self.look == Look::Categories)
    }

    /// Ce que ses catégories cachées retirent de la carte. La table garde ces entités.
    pub fn hidden(&self) -> Option<Filter> {
        self.shown_categories()?.hidden()
    }

    /// Ce classement est bien celui de ses catégories, d'après ses attributs actuels.
    pub fn suits(&self, sorting: &Sorting) -> bool {
        let current = sorting.attributes.as_ptr() == Arc::as_ptr(&self.attributes);
        current && (self.shown_categories()).is_some_and(|categories| sorting.suits(categories))
    }

    /// Ses entités attendent d'être rangées.
    pub fn is_unsorted(&self) -> bool {
        let sorted = self.sorting.as_ref().is_some_and(|s| self.suits(s));
        let ready = self.state == LayerState::Ready && self.is_drawn();
        ready && self.shown_categories().is_some() && !sorted
    }

    pub fn paint(&self) -> Paint {
        let Some(categories) = self.shown_categories() else {
            return Paint::Plain;
        };
        match &self.sorting {
            Some(sorting) if sorting.suits(categories) => sorting
                .classes(categories)
                .map_or(Paint::Plain, Paint::Classes),
            _ => Paint::Awaited,
        }
    }

    /// Montre de nouveau toutes ses catégories.
    pub fn show_categories(&mut self) {
        if let Some(categories) = &mut self.categories {
            categories.show_all();
        }
    }

    pub fn forget_categories(&mut self) {
        (self.look, self.categories, self.sorting) = (Look::Simple, None, None);
    }
}

impl LayerList {
    pub fn set_look(&mut self, id: u32, look: Look) {
        if let Some(rank) = self.rank(id) {
            self.layers[rank].look = look;
        }
    }

    pub fn set_categories(&mut self, id: u32, mut categories: Categories) {
        if let Some(rank) = self.rank(id) {
            categories.settle();
            self.layers[rank].categories = Some(categories);
        }
    }

    pub fn set_palette(&mut self, id: u32, palette: String, reversed: bool) {
        self.with_categories(id, |categories| {
            (categories.palette, categories.reversed) = (palette, reversed);
            categories.paint();
        });
    }

    /// Sort une valeur d'« Autres ».
    pub fn add_category(&mut self, id: u32, value: Value) {
        self.with_categories(id, |categories| categories.add(value));
    }

    fn with_categories(&mut self, id: u32, change: impl FnOnce(&mut Categories)) {
        let rank = self.rank(id);
        if let Some(categories) = rank.and_then(|rank| self.layers[rank].categories.as_mut()) {
            change(categories);
        }
    }
}

impl Columns {
    /// Catégories d'un champ : ses valeurs les plus fréquentes, parmi les entités que gardent les
    /// filtres de la couche. Refaites sur le même champ, elles gardent leurs réglages.
    pub fn categories(
        &self,
        layer: &LayerInfo,
        field: &str,
    ) -> Result<(Categories, Sorting), &'static str> {
        let (attributes, count) = (&layer.attributes, layer.data.features);
        let column = self.get(attributes, count, field)?.ok_or("content")?;
        let before = layer.categories.as_ref();
        let settings = match before {
            Some(before) if before.field == field => before.clone(),
            Some(before) => Categories {
                palette: before.palette.clone(),
                reversed: before.reversed,
                ..Categories::new(field)
            },
            None => Categories::new(field),
        };
        let categories = settings.with(column.frequent(features(&layer.kept), MOST));
        let sorting = Sorting::new(&categories, attributes, Some(&column));
        Ok((categories, sorting))
    }

    /// Valeurs d'« Autres », parmi les entités que gardent les filtres. Voir [`Self::summary`].
    pub fn others(
        &self,
        layer: &LayerInfo,
        search: &str,
        skip: usize,
    ) -> Result<ColumnSummary, &'static str> {
        let categories = layer.categories.as_ref().ok_or("content")?;
        let (attributes, count) = (&layer.attributes, layer.data.features);
        let column = self.get(attributes, count, &categories.field)?;
        let page = skip..skip.saturating_add(VALUES);
        let kept = features(&layer.kept);
        Ok(column
            .ok_or("content")?
            .rest(&categories.values(), kept, search, page))
    }

    /// Range les entités d'une couche dans ses catégories.
    pub fn sorting(
        &self,
        categories: &Categories,
        attributes: &Arc<Attributes>,
        count: usize,
    ) -> Result<Sorting, &'static str> {
        let column = self.get(attributes, count, &categories.field)?;
        Ok(Sorting::new(categories, attributes, column.as_deref()))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::filters::tests::towns;
    use crate::history::History;
    use crate::joins::tests::{desk, how, settle};
    use crate::project::Project;

    /// Cinq entités, de trois communes : voir `towns`.
    const TOWN: u32 = 0;

    fn text(text: &str) -> Value {
        Value::Text(text.into())
    }

    fn sort_by(columns: &Columns, list: &mut LayerList, field: &str) {
        let (categories, sorting) = columns.categories(&list.layers[0], field).unwrap();
        let layer = &mut list.layers[0];
        (layer.look, layer.categories) = (Look::Categories, Some(categories));
        assert!(layer.suits(&sorting));
        layer.sorting = Some(Arc::new(sorting));
    }

    fn change(list: &mut LayerList, change: impl FnOnce(&mut Categories)) {
        let mut categories = list.layers[0].categories.clone().unwrap();
        change(&mut categories);
        list.set_categories(TOWN, categories);
    }

    fn values(list: &LayerList) -> Vec<Value> {
        list.layers[0].categories.as_ref().unwrap().values()
    }

    /// Couleur de chaque entité sur la carte.
    fn painted(list: &LayerList) -> Vec<[u8; 3]> {
        let Paint::Classes(classes) = list.layers[0].paint() else {
            panic!("chaque entité a sa couleur");
        };
        let color = |rank: &u32| classes.colors[*rank as usize];
        classes.of.iter().map(color).collect()
    }

    fn follow(columns: &Columns, list: &mut LayerList) -> usize {
        settle(columns, list, &mut Vec::new())
    }

    #[test]
    fn palettes_are_the_ones_of_the_design() {
        assert_eq!(rgb("#d59530"), [0xd5, 0x95, 0x30]);
        for palette in &palettes().categories {
            let colors = colors(&palette.id, false);
            assert_eq!(colors.len(), MOST, "{}", palette.id);
            assert!((1..MOST).all(|i| !colors[..i].contains(&colors[i])));
            let mut back = super::colors(&palette.id, true);
            back.reverse();
            assert_eq!(back, colors);
        }
        assert_eq!(colors("inconnue", false), colors("terroir", false));
    }

    #[test]
    fn each_value_has_its_color() {
        let (columns, mut list) = (Columns::default(), towns());
        assert_eq!(list.layers[0].paint(), Paint::Plain);
        sort_by(&columns, &mut list, "commune");
        assert_eq!(values(&list), ["Bourges", "Apt", "Eu"].map(text));
        let [a, b, c, ..] = colors("terroir", false)[..] else {
            panic!("huit couleurs");
        };
        assert_eq!(painted(&list), [a, b, a, c, a]);

        // Une couleur, l'ordre et la palette changent sans rien recalculer.
        change(&mut list, |categories| {
            categories.items.swap(0, 2);
            categories.items[0].entry.color = [1, 2, 3];
        });
        assert_eq!(follow(&columns, &mut list), 0);
        assert_eq!(painted(&list), [a, b, a, [1, 2, 3], a]);
        list.set_palette(TOWN, "vitrail".into(), true);
        let [d, e, f, ..] = colors("vitrail", true)[..] else {
            panic!("huit couleurs");
        };
        assert_eq!(painted(&list), [f, e, f, d, f]);
        assert_eq!(follow(&columns, &mut list), 0);

        // Revenir à « Simple » garde ces réglages.
        list.set_look(TOWN, Look::Simple);
        assert_eq!(list.layers[0].paint(), Paint::Plain);
        list.set_look(TOWN, Look::Categories);
        assert_eq!(painted(&list), [f, e, f, d, f]);
    }

    #[test]
    fn a_value_leaves_the_others_and_comes_back() {
        let (columns, mut list) = (Columns::default(), towns());
        sort_by(&columns, &mut list, "commune");
        change(&mut list, |categories| drop(categories.items.remove(1)));
        assert_eq!(list.layers[0].paint(), Paint::Awaited);
        assert_eq!(follow(&columns, &mut list), 1);
        let gray = rgb(&palettes().other);
        assert_eq!(painted(&list)[1], gray);
        assert_eq!(list.layers[0].sorting.as_ref().unwrap().others, 1);
        let others = columns.others(&list.layers[0], "ap", 0).unwrap().values;
        assert_eq!((others.len(), &others[0].value), (1, &text("Apt")));
        list.add_category(TOWN, text("Apt"));
        list.add_category(TOWN, text("Apt"));
        assert_eq!(values(&list), ["Bourges", "Eu", "Apt"].map(text));
        follow(&columns, &mut list);
        let palette = colors("terroir", false);
        assert_eq!(painted(&list)[1], palette[1], "la couleur laissée libre");
        assert_eq!(list.layers[0].sorting.as_ref().unwrap().others, 0);
    }

    #[test]
    fn a_hidden_category_leaves_the_map_and_stays_in_the_table() {
        let (columns, mut list) = (Columns::default(), towns());
        sort_by(&columns, &mut list, "surface");
        let sorting = list.layers[0].sorting.clone().unwrap();
        assert_eq!((sorting.others, sorting.empty), (0, true));
        let drawn = |list: &mut LayerList| {
            follow(&columns, list);
            let layer = &list.layers[0];
            assert!(features(&layer.kept).is_none(), "la table garde tout");
            features(&layer.shown).map(<[u32]>::to_vec)
        };
        assert_eq!(drawn(&mut list), None);
        // Les surfaces : 500, 20, rien, 7 et 90.
        change(&mut list, |categories| categories.empty.hidden = true);
        assert_eq!(drawn(&mut list), Some(vec![0, 1, 3, 4]));
        change(&mut list, |categories| {
            categories
                .items
                .retain(|item| item.value != Value::Number(90.0));
            let mut items = categories.items.iter_mut();
            let item = items.find(|item| item.value == Value::Number(20.0));
            item.unwrap().entry.hidden = true;
        });
        assert_eq!(drawn(&mut list), Some(vec![0, 3, 4]));
        change(&mut list, |categories| categories.other.hidden = true);
        assert_eq!(drawn(&mut list), Some(vec![0, 3]));
        // Changer l'ordre ne redessine rien.
        change(&mut list, |categories| categories.items.reverse());
        assert_eq!(follow(&columns, &mut list), 0);
        list.set_look(TOWN, Look::Simple);
        assert_eq!(drawn(&mut list), None);
        list.set_look(TOWN, Look::Categories);
        assert_eq!(drawn(&mut list), Some(vec![0, 3]));
        change(&mut list, Categories::show_all);
        assert_eq!(drawn(&mut list), None);
    }

    #[test]
    fn filters_change_neither_colors_nor_legend_until_asked() {
        let (columns, mut list) = (Columns::default(), towns());
        sort_by(&columns, &mut list, "commune");
        let before = painted(&list);
        change(&mut list, |categories| {
            categories.title = Some(" Communes ".into());
            categories.items[0].entry.name = Some("  ".into());
            categories.items[2].entry.name = Some("Ville d'Eu".into());
            categories.items[0].entry.hidden = true;
        });
        list.set_query(TOWN, Some("surface < 100".into()));
        follow(&columns, &mut list);
        assert_eq!(painted(&list), before);
        let layer = &list.layers[0];
        assert_eq!(features(&layer.kept), Some(&[1, 3, 4][..]));
        assert_eq!(features(&layer.shown), Some(&[1, 3][..]), "sans Bourges");

        list.set_query(TOWN, Some("surface < 50".into()));
        follow(&columns, &mut list);
        sort_by(&columns, &mut list, "commune");
        assert_eq!(values(&list), ["Apt", "Eu"].map(text));
        let categories = list.layers[0].categories.as_ref().unwrap();
        assert_eq!(categories.title.as_deref(), Some("Communes"));
        assert_eq!(
            categories.items[1].entry.name.as_deref(),
            Some("Ville d'Eu")
        );
        // Un autre champ ne garde que la palette.
        list.set_palette(TOWN, "lavis".into(), true);
        sort_by(&columns, &mut list, "surface");
        let categories = list.layers[0].categories.as_ref().unwrap();
        assert_eq!(
            (categories.palette.as_str(), categories.reversed),
            ("lavis", true)
        );
        assert_eq!(categories.title, None);
    }

    #[test]
    fn a_field_can_come_from_a_table_and_leave_with_it() {
        let (_folder, mut list) = desk();
        let columns = Columns::default();
        list.set_join(TOWN, 7, Some(how(None)));
        follow(&columns, &mut list);
        sort_by(&columns, &mut list, "pop");
        assert_eq!(values(&list), [Value::Number(64.0), Value::Number(6.0)]);
        // Le tableau est filtré : les entités se rangent de nouveau, sans changer la légende.
        list.set_query(7, Some("an = 2010".into()));
        assert!(follow(&columns, &mut list) > 0);
        let gray = |rest: &str| rgb(rest);
        let (other, empty) = (gray(&palettes().other), gray(&palettes().empty));
        assert_eq!(painted(&list), [other, empty, other, empty, other]);
        list.set_join(TOWN, 7, None);
        // Le tableau a repris sa rangée, sous la couche.
        list.move_layer(7, None, usize::MAX);
        let layer = &list.layers[0];
        assert_eq!((layer.look, &layer.categories), (Look::Simple, &None));

        // Un champ disparu du fichier : la couche reprend sa couleur, et garde ses réglages.
        sort_by(&columns, &mut list, "commune");
        change(&mut list, |categories| {
            categories.field = "ancien".into();
            categories.other.hidden = true;
        });
        follow(&columns, &mut list);
        assert_eq!(list.layers[0].paint(), Paint::Plain);
        assert!(!list.layers[0].sorting.as_ref().unwrap().is_found());
    }

    #[test]
    fn categories_are_saved_and_undone() {
        let (columns, mut list) = (Columns::default(), towns());
        let mut history = History::default();
        let before = Project::content(&list);
        history.record(&mut list, None, Instant::now(), |list| {
            sort_by(&columns, list, "commune");
        });
        list.set_open(TOWN, false);
        let saved = Project::new(&list, None, None);
        let written = serde_json::to_string(&saved).unwrap();
        assert!(written.contains(r#""look":"categories""#) && written.contains(r#""folded":true"#));
        let read: Project = serde_json::from_str(&written).unwrap();
        assert_eq!(read, saved);
        let mut ids = 100..;
        let (opened, _) = read.open(std::path::Path::new("/"), || ids.next().unwrap());
        assert!(!opened.layers[0].open);
        assert_eq!(opened.layers[0].categories, list.layers[0].categories);
        // Un projet sans catégories n'en dit rien.
        let without = serde_json::to_string(&before).unwrap();
        assert!(
            !["look", "categories", "folded"]
                .iter()
                .any(|word| without.contains(word))
        );

        let then = history.step(true, &list).unwrap();
        list.restore(then);
        assert_eq!(Project::content(&list), before);
        assert!(!list.layers[0].open, "replier ne s'annule pas");
        let then = history.step(false, &list).unwrap();
        list.restore(then);
        assert!(matches!(list.layers[0].paint(), Paint::Classes(_)));
    }

    /// L'interface lit ces champs par leur nom : ce test fige le contrat.
    #[test]
    fn categories_match_what_the_interface_reads() {
        let (columns, mut list) = (Columns::default(), towns());
        sort_by(&columns, &mut list, "surface");
        change(&mut list, |categories| categories.items.truncate(1));
        follow(&columns, &mut list);
        let layer = &list.layers[0];
        let expected = r##"{"field":"surface","title":null,"palette":"terroir","reversed":false,"items":[{"value":7.0,"name":null,"color":[213,149,48],"hidden":false}],"other":{"name":null,"color":[168,164,155],"hidden":false},"empty":{"name":null,"color":[214,210,200],"hidden":false}}"##;
        let written = serde_json::to_string(&layer.categories).unwrap();
        assert_eq!(written, expected);
        let read: Categories = serde_json::from_str(&written).unwrap();
        assert_eq!(Some(read), layer.categories);
        // Ce que renvoie JavaScript : un nombre rond n'a pas de virgule.
        let sent = written.replace("7.0", "7");
        let read: Categories = serde_json::from_str(&sent).unwrap();
        assert_eq!(Some(read), layer.categories);
        assert_eq!(
            serde_json::to_string(layer.sorting.as_deref().unwrap()).unwrap(),
            r#"{"found":true,"others":3,"empty":true}"#
        );
    }
}
