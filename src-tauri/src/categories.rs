//! Catégories : une couleur par valeur d'un champ. La couche retient ses valeurs et leur aspect ; le
//! rang de chaque entité se calcule à l'écart du fil principal.
//!
//! Un champ peut avoir des milliers de valeurs. L'interface n'en reçoit que les premières avec la
//! couche, et demande les autres à mesure qu'elle les montre.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};

use gisele_io::{Attributes, ColumnValues, Filter, Rule, Value, firsts, fold, found, starts_with};
use gisele_render::Classes;
use serde::ser::SerializeStruct;
use serde::{Deserialize, Serialize, Serializer};

use crate::filters::{Columns, Facts};
use crate::layers::{LayerInfo, LayerList};
use crate::legend::{Entry, Legend, Look, colors, first_palette};

/// Valeurs que l'interface reçoit avec la couche.
const FIRST: usize = 8;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Category {
    pub value: Value,
    #[serde(flatten)]
    pub entry: Entry,
}

/// Toutes les valeurs d'un champ. Copier la liste ne coûte rien, même longue : l'historique en
/// garde beaucoup.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(from = "Vec<Category>", into = "Vec<Category>")]
pub struct Items {
    /// Leur rang ne change plus : c'est lui que la carte connaît.
    values: Arc<Vec<Value>>,
    /// Aspect de chacune, par rang.
    entries: Arc<Vec<Entry>>,
    /// Rangs, dans l'ordre de la légende.
    order: Arc<Vec<u32>>,
    /// Change avec le reste : l'interface sait que ce qu'elle a lu est à relire.
    turn: u64,
}

fn turn() -> u64 {
    static TURN: AtomicU64 = AtomicU64::new(0);
    TURN.fetch_add(1, Ordering::Relaxed)
}

impl PartialEq for Items {
    fn eq(&self, other: &Self) -> bool {
        let entries = Arc::ptr_eq(&self.entries, &other.entries) || self.entries == other.entries;
        entries && self.order == other.order && self.has_values_of(other)
    }
}

impl From<Vec<Category>> for Items {
    /// Une valeur en double est ignorée : un projet a pu être retouché.
    fn from(list: Vec<Category>) -> Self {
        let mut first = firsts(list.iter().map(|item| &item.value)).into_iter();
        let list = list.into_iter().filter(|_| first.next() == Some(true));
        let (values, entries): (Vec<_>, Vec<_>) =
            list.map(|item| (item.value, item.entry.settled())).unzip();
        Self {
            order: Arc::new((0..values.len() as u32).collect()),
            values: Arc::new(values),
            entries: Arc::new(entries),
            turn: turn(),
        }
    }
}

impl From<Items> for Vec<Category> {
    fn from(items: Items) -> Self {
        let ranks = items.order.iter().map(|rank| *rank as usize);
        ranks
            .map(|rank| Category {
                value: items.values[rank].clone(),
                entry: items.entries[rank].clone(),
            })
            .collect()
    }
}

impl Items {
    pub fn len(&self) -> usize {
        self.values.len()
    }

    fn has_values_of(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.values, &other.values)
            || self.len() == other.len() && starts_with(&self.values, &other.values)
    }

    fn entries_mut(&mut self) -> &mut Vec<Entry> {
        self.turn = turn();
        Arc::make_mut(&mut self.entries)
    }

    /// `rank` : celui de la valeur.
    fn row(&self, rank: u32) -> Row {
        Row {
            rank,
            category: Category {
                value: self.values[rank as usize].clone(),
                entry: self.entries[rank as usize].clone(),
            },
        }
    }
}

/// Réglages gardés par la couche, même quand elle est représentée autrement.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Categories {
    pub field: String,
    #[serde(flatten)]
    pub legend: Legend,
    pub items: Items,
}

/// Une ligne de la légende, telle que l'interface la reçoit.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Row {
    rank: u32,
    #[serde(flatten)]
    category: Category,
}

/// Partie de la légende. `total` : lignes en tout, ou trouvées par la recherche.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Page {
    rows: Vec<Row>,
    total: usize,
}

/// Ce que l'interface sait des catégories sans rien demander.
pub fn brief<S: Serializer>(
    categories: &Option<Categories>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Brief<'a> {
        field: &'a str,
        title: Option<&'a str>,
        palette: &'a str,
        reversed: bool,
        /// Les premières lignes.
        first: Vec<Row>,
        count: usize,
        turn: u64,
        empty: &'a Entry,
        same_outline: bool,
        outline: [u8; 3],
    }
    let brief = categories.as_ref().map(|categories| Brief {
        field: &categories.field,
        title: categories.legend.title.as_deref(),
        palette: &categories.legend.palette,
        reversed: categories.legend.reversed,
        first: (categories.items.order.iter().take(FIRST))
            .map(|rank| categories.items.row(*rank))
            .collect(),
        count: categories.items.len(),
        turn: categories.items.turn,
        empty: &categories.legend.empty,
        same_outline: categories.legend.same_outline,
        outline: categories.legend.outline,
    });
    brief.serialize(serializer)
}

impl Categories {
    fn new(field: &str, legend: Legend) -> Self {
        Self {
            field: field.to_owned(),
            legend,
            items: Vec::new().into(),
        }
    }

    pub fn set_palette(&mut self, palette: String, reversed: bool) {
        (self.legend.palette, self.legend.reversed) = (palette, reversed);
        self.paint();
    }

    /// Ligne de la légende. `rank` : celui d'une valeur. `None` : « Sans valeur ».
    pub fn entry(&mut self, rank: Option<u32>) -> Option<&mut Entry> {
        match rank {
            Some(rank) if rank as usize >= self.items.len() => None,
            Some(rank) => self.items.entries_mut().get_mut(rank as usize),
            None => Some(&mut self.legend.empty),
        }
    }

    /// Redonne à chaque valeur sa couleur dans la palette, qui recommence si elle n'y suffit pas.
    fn paint(&mut self) {
        let colors = colors(&self.legend.palette, self.legend.reversed);
        let entries = self.items.entries_mut().iter_mut();
        for (entry, color) in entries.zip(colors.iter().cycle()) {
            entry.color = *color;
        }
    }

    /// Accueille les valeurs qui lui manquent, à la suite. `values` : les siennes, puis celles-là.
    fn complete(&mut self, values: &Arc<Vec<Value>>) {
        let (known, count) = (self.items.len(), values.len());
        // La même liste que le classement : les comparer ne coûtera plus rien.
        self.items.values = values.clone();
        if count == known {
            return;
        }
        let colors = colors(&self.legend.palette, self.legend.reversed);
        let next = colors.iter().cycle().skip(known % colors.len());
        let next = next.take(count - known).map(|color| Entry::new(*color));
        self.items.entries_mut().extend(next);
        Arc::make_mut(&mut self.items.order).extend(known as u32..count as u32);
    }

    /// Écarte ce qui n'a pas de sens, dans un projet retouché.
    pub fn settled(mut self) -> Self {
        self.legend = self.legend.settled();
        self
    }

    /// Ce que cachent les catégories cachées, écrit comme un filtre. `None` : rien.
    pub fn hidden(&self) -> Option<Filter> {
        let entries = self.items.values.iter().zip(self.items.entries.iter());
        let entries = entries.chain([(&Value::Empty, &self.legend.empty)]);
        let hidden = entries.filter(|(_, entry)| entry.hidden);
        let values: Vec<_> = hidden.map(|(value, _)| value.clone()).collect();
        (!values.is_empty()).then(|| Filter {
            column: self.field.clone(),
            rule: Rule::Values {
                values,
                exclude: true,
            },
        })
    }

    pub fn show_all(&mut self) {
        if self.items.entries.iter().any(|entry| entry.hidden) {
            let entries = self.items.entries_mut().iter_mut();
            entries.for_each(|entry| entry.hidden = false);
        }
        self.legend.empty.hidden = false;
    }

    /// Lignes de la légende dont la valeur ou le nom contient `search`.
    pub fn page(&self, search: &str, skip: usize, count: usize) -> Page {
        let search = fold(search.trim());
        let wanted = |rank: &&u32| {
            let rank = **rank as usize;
            let (value, entry) = (&self.items.values[rank], &self.items.entries[rank]);
            let name = entry.name.as_deref();
            found(value, &search) || name.is_some_and(|name| fold(name).contains(&search))
        };
        let order = self.items.order.iter();
        let ranks: Vec<u32> = order.filter(wanted).copied().collect();
        let rows = ranks.iter().skip(skip).take(count);
        Page {
            rows: rows.map(|rank| self.items.row(*rank)).collect(),
            total: ranks.len(),
        }
    }
}

/// Rang de chaque entité parmi les valeurs de son champ.
#[derive(Debug)]
pub struct Sorting {
    field: String,
    /// Celles que les catégories connaissaient, puis celles qu'il a trouvées en plus.
    values: Arc<Vec<Value>>,
    /// Attributs dont il vient.
    attributes: Weak<Attributes>,
    /// Après les valeurs, un dernier rang pour « Sans valeur ». `None` : le champ n'existe pas, ou
    /// plus.
    of: Option<Arc<Vec<u32>>>,
    empty: bool,
}

/// L'interface a besoin de savoir quelles lignes montrer.
impl Serialize for Sorting {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut sorting = serializer.serialize_struct("Sorting", 2)?;
        sorting.serialize_field("found", &self.lost().is_none())?;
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
        let mut values = categories.items.values.clone();
        let ranked = column.map(|column| column.ranked(&values));
        let empty = ranked.as_ref().is_some_and(|ranked| ranked.empty);
        let of = ranked.map(|ranked| {
            if !ranked.missing.is_empty() {
                Arc::make_mut(&mut values).extend(ranked.missing);
            }
            Arc::new(ranked.of)
        });
        Self {
            field: categories.field.clone(),
            values,
            attributes: Arc::downgrade(attributes),
            of,
            empty,
        }
    }

    /// Champ qui n'existe pas, ou plus.
    pub fn lost(&self) -> Option<&str> {
        self.of.is_none().then_some(&self.field)
    }

    /// Les valeurs sont celles des catégories, une par une.
    fn suits(&self, categories: &Categories) -> bool {
        let (own, known) = (&self.values, &categories.items.values);
        let same = Arc::ptr_eq(own, known) || own.len() == known.len() && starts_with(own, known);
        self.field == categories.field && same
    }

    fn classes(&self, categories: &Categories) -> Option<Classes> {
        let entries = categories
            .items
            .entries
            .iter()
            .chain([&categories.legend.empty]);
        Some(Classes {
            of: self.of.clone()?,
            tints: Arc::new(entries.map(|entry| categories.legend.tint(entry)).collect()),
        })
    }
}

impl LayerInfo {
    /// Catégories qu'elle montre, si elle est représentée ainsi.
    pub fn shown_categories(&self) -> Option<&Categories> {
        let shown = self.categories.as_ref();
        shown.filter(|_| self.look == Look::Categories)
    }

    /// Ce classement est bien celui de ses catégories, d'après ses attributs actuels.
    fn suits(&self, sorting: &Sorting) -> bool {
        let current = sorting.attributes.as_ptr() == Arc::as_ptr(&self.attributes);
        current && (self.shown_categories()).is_some_and(|categories| sorting.suits(categories))
    }

    /// Prend ce classement s'il est encore d'actualité, avec les valeurs qu'il a trouvées en plus.
    pub fn sorted_by(&mut self, sorting: &Arc<Sorting>) {
        let current = sorting.attributes.as_ptr() == Arc::as_ptr(&self.attributes);
        let shown = current && self.look == Look::Categories;
        let Some(categories) = self.categories.as_mut().filter(|_| shown) else {
            return;
        };
        let known = &categories.items.values;
        let follows = Arc::ptr_eq(&sorting.values, known) || starts_with(&sorting.values, known);
        if categories.field == sorting.field && follows {
            categories.complete(&sorting.values);
            self.sorting = Some(sorting.clone());
        }
    }

    /// Son classement est celui de ses catégories.
    pub fn is_sorted(&self) -> bool {
        self.sorting.as_ref().is_some_and(|s| self.suits(s))
    }

    /// Couleurs de ses entités. `None` : son champ n'existe plus.
    pub fn sorted(&self) -> Option<Classes> {
        self.sorting.as_ref()?.classes(self.shown_categories()?)
    }
}

impl LayerList {
    /// Change une catégorie de place dans la légende.
    pub fn move_category(&mut self, id: u32, from: usize, to: usize) {
        let place = self.rank(id);
        let categories = place.and_then(|place| self.layers[place].categories.as_mut());
        let Some(items) = categories.map(|categories| &mut categories.items) else {
            return;
        };
        if from.max(to) < items.len() {
            items.turn = turn();
            let order = Arc::make_mut(&mut items.order);
            let rank = order.remove(from);
            order.insert(to, rank);
        }
    }
}

impl Columns {
    /// Catégories d'un champ : toutes ses valeurs, de la plus fréquente à la plus rare. Les filtres
    /// n'y changent rien. La palette et le contour restent ceux de la couche.
    pub fn categories(
        &self,
        layer: &LayerInfo,
        field: &str,
    ) -> Result<(Categories, Sorting), &'static str> {
        let legend = match &layer.categories {
            Some(before) => before.legend.renewed(),
            None => Legend::new(first_palette(), layer.kind, &layer.style),
        };
        let mut categories = Categories::new(field, legend);
        let sorting = self.sorting(&categories, layer.facts())?;
        if sorting.lost().is_some() {
            return Err("content");
        }
        categories.complete(&sorting.values);
        Ok((categories, sorting))
    }

    /// Range les entités d'une couche dans ses catégories.
    pub fn sorting(&self, categories: &Categories, facts: Facts) -> Result<Sorting, &'static str> {
        let count = facts.data.features;
        let column = self.get(facts.attributes, count, &categories.field)?;
        Ok(Sorting::new(
            categories,
            facts.attributes,
            column.as_deref(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::time::Instant;

    use gisele_core::style::{LayerStyle, shaded};
    use gisele_render::Tint;

    use super::*;
    use crate::filters::features;
    use crate::filters::tests::towns;
    use crate::history::History;
    use crate::joins::tests::{desk, how, settle};
    use crate::legend::{NEUTRAL, Paint, palettes, rgb};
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
        layer.sorted_by(&Arc::new(sorting));
    }

    fn known(list: &LayerList) -> &Categories {
        list.layers[0].categories.as_ref().unwrap()
    }

    /// Valeurs, dans l'ordre de la légende.
    fn values(list: &LayerList) -> Vec<Value> {
        let rows = known(list).page("", 0, 99).rows.into_iter();
        rows.map(|row| row.category.value).collect()
    }

    /// Change l'aspect d'une valeur. `None` : les entités sans valeur.
    fn change(list: &mut LayerList, value: Option<Value>, change: impl FnOnce(&mut Entry)) {
        let items = &known(list).items;
        let rank = value.map(|value| items.values.iter().position(|v| *v == value).unwrap());
        let mut entry = rank
            .map_or(&known(list).legend.empty, |rank| &items.entries[rank])
            .clone();
        change(&mut entry);
        list.set_entry(TOWN, rank.map(|rank| rank as u32), entry);
    }

    fn tints(list: &LayerList) -> Vec<Tint> {
        let Paint::Classes(classes) = list.layers[0].paint() else {
            panic!("chaque entité a sa couleur");
        };
        let tint = |rank: &u32| classes.tints[*rank as usize];
        classes.of.iter().map(tint).collect()
    }

    /// Couleur de chaque entité sur la carte.
    fn painted(list: &LayerList) -> Vec<[u8; 3]> {
        tints(list).into_iter().map(|tint| tint.fill).collect()
    }

    fn follow(columns: &Columns, list: &mut LayerList) -> usize {
        settle(columns, list, &mut Vec::new())
    }

    #[test]
    fn palettes_go_on_without_repeating() {
        assert_eq!(rgb("#d59530"), [0xd5, 0x95, 0x30]);
        for palette in &palettes().categories {
            let [there, mut back] = [false, true].map(|reversed| colors(&palette.id, reversed));
            let different: HashSet<_> = there.iter().collect();
            assert_eq!(
                (there.len(), different.len()),
                (1024, 1024),
                "{}",
                palette.id
            );
            assert!(!different.contains(&rgb(&palettes().empty)));
            // Inverser ne touche que les couleurs que la palette montre.
            back[..palette.colors.len()].reverse();
            assert_eq!(back, there);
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
        list.move_category(TOWN, 2, 0);
        list.move_category(TOWN, 0, 3);
        assert_eq!(values(&list), ["Eu", "Bourges", "Apt"].map(text));
        change(&mut list, Some(text("Eu")), |entry| entry.color = [1, 2, 3]);
        assert_eq!(follow(&columns, &mut list), 0);
        assert_eq!(painted(&list), [a, b, a, [1, 2, 3], a]);
        list.set_palette(TOWN, "vitrail".into(), true);
        let [d, e, f, ..] = colors("vitrail", true)[..] else {
            panic!("huit couleurs");
        };
        assert_eq!(painted(&list), [d, e, d, f, d]);
        assert_eq!(follow(&columns, &mut list), 0);

        // Revenir à « Simple » garde ces réglages.
        list.set_look(TOWN, Look::Simple);
        assert_eq!(list.layers[0].paint(), Paint::Plain);
        list.set_look(TOWN, Look::Categories);
        assert_eq!(painted(&list), [d, e, d, f, d]);
    }

    #[test]
    fn each_value_has_its_outline_unless_they_share_one() {
        let (columns, mut list) = (Columns::default(), towns());
        sort_by(&columns, &mut list, "commune");
        let outlines = |list: &LayerList| {
            let tints = tints(list).into_iter();
            tints.map(|tint| tint.outline).collect::<Vec<_>>()
        };
        let [a, b, c, ..] = colors("terroir", false)[..] else {
            panic!("huit couleurs");
        };
        let [a, b, c] = [a, b, c].map(shaded);
        assert_eq!(outlines(&list), [a, b, a, c, a]);
        let own = [4, 5, 6];
        change(&mut list, Some(text("Apt")), |entry| {
            entry.outline = Some(own)
        });
        assert_eq!(outlines(&list), [a, own, a, c, a]);
        list.set_outline(TOWN, true, NEUTRAL);
        assert_eq!(outlines(&list), [NEUTRAL; 5]);
        // Un autre champ garde ce choix. En changer rend à chaque valeur son contour.
        sort_by(&columns, &mut list, "surface");
        assert_eq!(outlines(&list), [NEUTRAL; 5]);
        list.set_outline(TOWN, false, NEUTRAL);
        assert_eq!(outlines(&list)[0], shaded(painted(&list)[0]));
    }

    #[test]
    fn new_values_follow_the_known_ones() {
        let (columns, mut list) = (Columns::default(), towns());
        sort_by(&columns, &mut list, "commune");
        let palette = colors("terroir", false);
        // Comme un projet dont le fichier a changé depuis : une valeur en moins, une inconnue.
        let mut before: Vec<Category> = known(&list).items.clone().into();
        before.remove(1);
        before.push(Category {
            value: text("Gap"),
            entry: Entry::new([7; 3]),
        });
        list.layers[0].categories.as_mut().unwrap().items = before.into();
        assert_eq!(list.layers[0].paint(), Paint::Awaited);
        assert_eq!(follow(&columns, &mut list), 1);
        assert_eq!(values(&list), ["Bourges", "Eu", "Gap", "Apt"].map(text));
        assert_eq!(painted(&list)[1], palette[3], "la couleur de son rang");
        assert_eq!(painted(&list)[0], palette[0], "les autres gardent la leur");
        assert_eq!(follow(&columns, &mut list), 0);
    }

    #[test]
    fn a_long_legend_is_read_in_parts() {
        let values = (0..3000).map(|rank| Category {
            value: text(&format!("Zone {rank}")),
            entry: Entry::new([0; 3]),
        });
        let mut categories = Categories::new(
            "zone",
            Legend::new("terroir", None, &LayerStyle::new([0; 3])),
        );
        categories.items = values.collect::<Vec<_>>().into();
        categories.paint();
        let entries = &categories.items.entries;
        assert_eq!(
            entries[1024].color, entries[0].color,
            "la palette recommence"
        );
        categories.items.entries_mut()[7].name = Some("Forêt".into());
        let page = categories.page("", 2990, 200);
        assert_eq!((page.rows.len(), page.total), (10, 3000));
        // Dans la valeur, ou dans le nom qui la remplace.
        assert_eq!(categories.page(" zone 299", 0, 5).total, 11);
        assert_eq!(categories.page("foret", 0, 5).rows[0].rank, 7);
        assert_eq!(categories.page("Lure", 0, 5).total, 0);
        // Un nombre se cherche tel qu'il s'écrit, et un vrai ou faux n'a que son nom.
        let mut list = towns();
        sort_by(&Columns::default(), &mut list, "surface");
        assert_eq!(known(&list).page("9", 0, 5).total, 1);
    }

    #[test]
    fn a_hidden_category_leaves_the_map_and_stays_in_the_table() {
        let (columns, mut list) = (Columns::default(), towns());
        sort_by(&columns, &mut list, "surface");
        assert!(list.layers[0].sorting.as_ref().unwrap().empty);
        let drawn = |list: &mut LayerList| {
            follow(&columns, list);
            let layer = &list.layers[0];
            assert!(features(&layer.kept).is_none(), "la table garde tout");
            features(&layer.shown).map(<[u32]>::to_vec)
        };
        assert_eq!(drawn(&mut list), None);
        // Les surfaces : 500, 20, rien, 7 et 90.
        change(&mut list, None, |entry| entry.hidden = true);
        assert_eq!(drawn(&mut list), Some(vec![0, 1, 3, 4]));
        change(&mut list, Some(Value::Number(20.0)), |entry| {
            entry.hidden = true
        });
        assert_eq!(drawn(&mut list), Some(vec![0, 3, 4]));
        // Changer l'ordre ne redessine rien.
        list.move_category(TOWN, 0, 2);
        assert_eq!(follow(&columns, &mut list), 0);
        list.set_look(TOWN, Look::Simple);
        assert_eq!(drawn(&mut list), None);
        list.set_look(TOWN, Look::Categories);
        assert_eq!(drawn(&mut list), Some(vec![0, 3, 4]));
        list.layers[0].categories.as_mut().unwrap().show_all();
        assert_eq!(drawn(&mut list), None);
    }

    #[test]
    fn filters_change_neither_colors_nor_legend() {
        let (columns, mut list) = (Columns::default(), towns());
        sort_by(&columns, &mut list, "commune");
        let before = painted(&list);
        list.set_legend_title(TOWN, Some(" Communes ".into()));
        change(&mut list, Some(text("Bourges")), |entry| {
            (entry.name, entry.hidden) = (Some("  ".into()), true);
        });
        assert_eq!(known(&list).legend.title.as_deref(), Some("Communes"));
        assert_eq!(known(&list).items.entries[0].name, None);
        list.set_query(TOWN, Some("surface < 100".into()));
        follow(&columns, &mut list);
        assert_eq!(painted(&list), before);
        let layer = &list.layers[0];
        assert_eq!(features(&layer.kept), Some(&[1, 3, 4][..]));
        assert_eq!(features(&layer.shown), Some(&[1, 3][..]), "sans Bourges");

        // Un autre champ compte toutes les entités, et ne garde que la palette.
        list.set_palette(TOWN, "lavis".into(), true);
        sort_by(&columns, &mut list, "surface");
        assert_eq!(values(&list).len(), 4);
        let categories = known(&list);
        assert_eq!(
            (
                categories.legend.palette.as_str(),
                categories.legend.reversed
            ),
            ("lavis", true)
        );
        assert_eq!(categories.legend.title, None);
    }

    #[test]
    fn a_field_can_come_from_a_table_and_leave_with_it() {
        let (_folder, mut list) = desk();
        let columns = Columns::default();
        list.set_join(TOWN, 7, Some(how(None)));
        follow(&columns, &mut list);
        sort_by(&columns, &mut list, "pop");
        assert_eq!(values(&list), [Value::Number(64.0), Value::Number(6.0)]);
        // Le tableau est filtré : ses nouvelles valeurs s'ajoutent à la légende.
        list.set_query(7, Some("an = 2010".into()));
        assert!(follow(&columns, &mut list) > 0);
        assert_eq!(values(&list).len(), 3);
        let (third, empty) = (colors("terroir", false)[2], rgb(&palettes().empty));
        assert_eq!(painted(&list), [third, empty, third, empty, third]);
        list.set_join(TOWN, 7, None);
        // Le tableau a repris sa rangée, sous la couche.
        list.move_layer(7, None, usize::MAX);
        let layer = &list.layers[0];
        assert_eq!((layer.look, &layer.categories), (Look::Simple, &None));

        // Un champ disparu du fichier : la couche reprend sa couleur, et garde ses réglages.
        sort_by(&columns, &mut list, "commune");
        list.layers[0].categories.as_mut().unwrap().field = "ancien".into();
        follow(&columns, &mut list);
        assert_eq!(list.layers[0].paint(), Paint::Plain);
        assert_eq!(
            list.layers[0].sorting.as_ref().unwrap().lost(),
            Some("ancien")
        );
        assert_eq!(values(&list).len(), 3);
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
        list.move_category(TOWN, 0, 1);
        let saved = Project::new(&list, None, None);
        let written = serde_json::to_string(&saved).unwrap();
        assert!(written.contains(r#""look":"categories""#) && written.contains(r#""folded":true"#));
        let read: Project = serde_json::from_str(&written).unwrap();
        assert_eq!(serde_json::to_string(&read).unwrap(), written);
        let mut opened = open(read);
        assert!(!opened.layers[0].open);
        assert_eq!(values(&opened), ["Apt", "Bourges", "Eu"].map(text));
        // Chaque valeur a gardé sa couleur, même déplacée.
        opened.layers[0] = LayerInfo {
            categories: opened.layers[0].categories.clone(),
            sorting: None,
            ..list.layers[0].clone()
        };
        follow(&columns, &mut opened);
        assert_eq!(painted(&opened), painted(&list));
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

    fn open(project: Project) -> LayerList {
        let mut ids = 0..;
        project
            .open(std::path::Path::new("/"), || ids.next().unwrap())
            .0
    }

    /// L'interface lit ces champs par leur nom : ce test fige le contrat.
    #[test]
    fn categories_match_what_the_interface_reads() {
        let (columns, mut list) = (Columns::default(), towns());
        sort_by(&columns, &mut list, "surface");
        change(&mut list, Some(Value::Number(7.0)), |entry| {
            (entry.name, entry.outline) = (Some("Petite".into()), Some([1, 2, 3]));
        });
        let written = serde_json::to_value(&list.layers[0]).unwrap();
        let mut categories = written["categories"].clone();
        assert!(categories["turn"].take().is_u64());
        assert_eq!(
            categories["first"].as_array_mut().unwrap().drain(2..).len(),
            2
        );
        let expected = r##"{"field":"surface","title":null,"palette":"terroir","reversed":false,"first":[{"rank":0,"value":7.0,"name":"Petite","color":[213,149,48],"outline":[1,2,3]},{"rank":1,"value":20.0,"color":[148,66,45]}],"count":4,"turn":null,"empty":{"color":[214,210,200]},"sameOutline":false,"outline":[77,73,67]}"##;
        let expected: serde_json::Value = serde_json::from_str(expected).unwrap();
        assert_eq!(categories, expected);
        assert_eq!(
            written["sorting"].to_string(),
            r#"{"found":true,"empty":true}"#
        );
        let page = serde_json::to_value(known(&list).page("7", 0, 1)).unwrap();
        assert_eq!(
            (&page["total"], &page["rows"][0]),
            (&1.into(), &expected["first"][0])
        );
        // Ce que renvoie l'interface.
        let entry = r#"{"name":null,"color":[1,2,3],"outline":null}"#;
        let entry: Entry = serde_json::from_str(entry).unwrap();
        assert_eq!(entry, Entry::new([1, 2, 3]));
    }
}
