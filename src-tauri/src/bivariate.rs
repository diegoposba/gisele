//! Choroplèthe bivariée : une couleur d'après deux nombres. Chacun a ses classes, comme une
//! choroplèthe ; une entité prend la couleur de la case où les siennes se croisent.
//!
//! Les cases se comptent du faible au fort : le premier nombre d'une case à la suivante, le second
//! d'une rangée à la suivante.

use std::sync::{Arc, Weak};

use gisele_core::classes::{Cut, Spread, class_of};
use gisele_io::Attributes;
use gisele_render::Classes;
use serde::{Deserialize, Serialize, Serializer};

use crate::choropleth::{Measure, Method, Numbers, Plan, exact, is_rising, resize};
use crate::filters::{Columns, Facts};
use crate::layers::{LayerInfo, LayerList};
use crate::legend::{Entry, Legend, Look, first_grid, grid};

/// Classes de chaque nombre, au plus : autant que de couleurs sur un côté des palettes.
const MOST: usize = 3;
const LEAST: usize = 2;

/// Façon de classer un des deux nombres.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manner {
    /// Jamais `Method::Continuous`, qui n'a pas de classes.
    method: Method,
    /// Pour la moyenne et l'écart-type : à un demi-écart-type de la moyenne, au lieu d'un.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    half: bool,
    /// Ses valeurs fortes ont les couleurs claires.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    reversed: bool,
}

impl Default for Manner {
    fn default() -> Self {
        Self {
            method: Method::Quantiles,
            half: true,
            reversed: false,
        }
    }
}

impl Manner {
    /// Un dégradé, dans un projet retouché, devient des classes.
    fn settled(mut self) -> Self {
        if self.method == Method::Continuous {
            self.method = Method::Quantiles;
        }
        self
    }

    /// Il range les entités de la même façon.
    fn sorts_like(self, other: Self) -> bool {
        self.method == other.method && self.half == other.half
    }
}

/// Un des deux nombres.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Axis {
    #[serde(flatten)]
    pub measure: Measure,
    #[serde(flatten)]
    manner: Manner,
    /// Entre ses classes, par ordre croissant.
    #[serde(with = "exact")]
    limits: Vec<f64>,
    /// Écrit par l'utilisateur. `None` : le nom du champ.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    title: Option<String>,
}

impl Axis {
    fn new(measure: Measure, manner: Manner) -> Self {
        Self {
            measure,
            manner,
            limits: Vec::new(),
            title: None,
        }
    }

    fn classes(&self) -> usize {
        self.limits.len() + 1
    }

    /// Limites qui conviennent à ces nombres. Il peut y en avoir moins que demandé, si trop de
    /// valeurs sont égales.
    fn limits_for(&self, side: usize, spread: &Spread) -> Vec<f64> {
        let Manner { method, half, .. } = self.manner;
        if method == Method::Deviation {
            let step = if half { 0.5 } else { 1.0 };
            let by = if side == LEAST { 0.0 } else { step };
            return spread.cut(Cut::Around { by });
        }
        let plan = Plan {
            method,
            classes: side,
            half,
        };
        plan.cut(spread).unwrap_or_else(|| self.limits.clone())
    }

    /// Place d'une classe le long de la palette. Deux classes en prennent les bouts.
    fn place(&self, class: usize) -> usize {
        let last = MOST - 1;
        let place = (class * last).checked_div(self.limits.len());
        let place = place.unwrap_or(last / 2);
        if self.manner.reversed {
            last - place
        } else {
            place
        }
    }

    /// Le trouve-t-on classé de la même façon ? Ses limites comptent si elles sont écrites.
    fn answers(&self, asked: &Self) -> bool {
        self.measure == asked.measure
            && self.manner.sorts_like(asked.manner)
            && (self.manner.method != Method::Manual || self.limits == asked.limits)
    }
}

/// Réglages gardés par la couche, même quand elle est représentée autrement.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bivariate {
    pub axes: [Axis; 2],
    /// Classes demandées pour chacun.
    side: usize,
    /// Aspect de chaque case.
    items: Vec<Entry>,
    #[serde(flatten)]
    pub legend: Legend,
}

/// Ce que l'interface en sait.
pub fn brief<S: Serializer>(
    bivariate: &Option<Bivariate>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    #[derive(Serialize)]
    struct Side<'a> {
        #[serde(flatten)]
        measure: &'a Measure,
        #[serde(flatten)]
        manner: Manner,
        limits: &'a [f64],
        title: Option<&'a str>,
    }
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Brief<'a> {
        axes: [Side<'a>; 2],
        side: usize,
        items: &'a [Entry],
        title: Option<&'a str>,
        palette: &'a str,
        reversed: bool,
        empty: &'a Entry,
        same_outline: bool,
        outline: [u8; 3],
    }
    let brief = bivariate.as_ref().map(|bivariate| Brief {
        axes: bivariate.axes.each_ref().map(|axis| Side {
            measure: &axis.measure,
            manner: axis.manner,
            limits: &axis.limits,
            title: axis.title.as_deref(),
        }),
        side: bivariate.side,
        items: &bivariate.items,
        title: bivariate.legend.title.as_deref(),
        palette: &bivariate.legend.palette,
        reversed: bivariate.legend.reversed,
        empty: &bivariate.legend.empty,
        same_outline: bivariate.legend.same_outline,
        outline: bivariate.legend.outline,
    });
    brief.serialize(serializer)
}

impl Bivariate {
    fn shape(&self) -> [usize; 2] {
        self.axes.each_ref().map(Axis::classes)
    }

    /// Redonne à chaque case sa couleur dans la palette.
    fn paint(&mut self) {
        let colors = grid(&self.legend.palette);
        let [across, _] = self.shape();
        let [first, second] = &self.axes;
        for (rank, entry) in self.items.iter_mut().enumerate() {
            let place = second.place(rank / across) * MOST + first.place(rank % across);
            entry.color = colors[place];
        }
    }

    /// Prend ces limites. L'aspect des cases ne reste que si la grille a la même forme.
    fn follow(&mut self, limits: [Vec<f64>; 2]) {
        let before = self.shape();
        for (axis, limits) in self.axes.iter_mut().zip(limits) {
            axis.limits = limits;
        }
        if self.shape() != before {
            self.items.clear();
        }
        self.dress();
    }

    /// Accorde l'aspect des cases à leur nombre.
    fn dress(&mut self) {
        let count = self.shape().iter().product();
        if self.items.len() != count {
            self.items = vec![Entry::new([0; 3]); count];
            self.paint();
        }
    }

    pub fn set_palette(&mut self, palette: String) {
        self.legend.palette = palette;
        self.paint();
    }

    /// Change la taille de la grille, ou la façon de classer un des nombres.
    fn rearrange(&mut self, side: usize, manners: [Manner; 2], numbers: &[Arc<Numbers>; 2]) {
        let side = side.clamp(LEAST, MOST);
        let mut same = side == self.side;
        for ((axis, manner), numbers) in self.axes.iter_mut().zip(manners).zip(numbers) {
            let manner = manner.settled();
            if side != self.side || !manner.sorts_like(axis.manner) {
                same = false;
                if manner.method == Method::Manual {
                    resize(&mut axis.limits, side, &numbers.spread);
                }
            }
            axis.manner = manner;
        }
        self.side = side;
        // Une case cachée, ou choisie d'une autre couleur, n'aurait plus le même contenu.
        if !same {
            self.items.clear();
        }
        self.dress();
        self.paint();
    }

    /// Prend des limites écrites ou déplacées à la main.
    fn set_limits(&mut self, axis: usize, limits: Vec<f64>) {
        let Some(axis) = self.axes.get_mut(axis) else {
            return;
        };
        if is_rising(&limits) && limits.len() == axis.limits.len() {
            axis.limits = limits;
            axis.manner.method = Method::Manual;
        }
    }

    /// Écarte ce qui n'a pas de sens, dans un projet retouché.
    pub fn settled(mut self) -> Self {
        self.side = self.side.clamp(LEAST, MOST);
        self.legend = self.legend.settled();
        for axis in &mut self.axes {
            axis.manner = axis.manner.settled();
            axis.title = crate::legend::settled(axis.title.take());
            if !is_rising(&axis.limits) || axis.classes() > self.side {
                axis.limits.clear();
            }
        }
        let looks = std::mem::take(&mut self.items);
        self.items = looks.into_iter().map(Entry::settled).collect();
        self.dress();
        self
    }

    /// Ligne de la légende. `rank` : celui d'une case. `None` : « Sans valeur ».
    pub fn entry(&mut self, rank: Option<u32>) -> Option<&mut Entry> {
        match rank {
            Some(rank) => self.items.get_mut(rank as usize),
            None => Some(&mut self.legend.empty),
        }
    }

    pub fn show_all(&mut self) {
        let entries = self.items.iter_mut();
        let entries = entries.chain([&mut self.legend.empty]);
        entries.for_each(|entry| entry.hidden = false);
    }

    fn bounds(&self) -> Bounds {
        Bounds(self.axes.each_ref().map(|axis| axis.limits.clone()))
    }

    /// Ce que cachent ses cases cachées. `None` : rien.
    pub fn hidden(&self) -> Option<HiddenCells> {
        let hidden: Vec<_> = self.items.iter().map(|entry| entry.hidden).collect();
        let empty = self.legend.empty.hidden;
        (empty || hidden.contains(&true)).then(|| HiddenCells {
            measures: self.axes.each_ref().map(|axis| axis.measure.clone()),
            bounds: self.bounds(),
            hidden,
            empty,
        })
    }
}

/// Limites des deux nombres.
#[derive(Debug, Clone, PartialEq)]
struct Bounds([Vec<f64>; 2]);

impl Bounds {
    /// Case de chaque entité. `None` : il lui manque un des deux nombres.
    fn cells<'a>(&'a self, numbers: &'a [Arc<Numbers>; 2]) -> impl Iterator<Item = Option<usize>> {
        let Self([across, up]) = self;
        let [first, second] = numbers.each_ref().map(|numbers| numbers.values.iter());
        first.zip(second).map(|(x, y)| {
            let known = !x.is_nan() && !y.is_nan();
            known.then(|| class_of(*y, up) * (across.len() + 1) + class_of(*x, across))
        })
    }
}

/// Cases cachées, et de quoi retrouver leurs entités.
#[derive(Debug, Clone, PartialEq)]
pub struct HiddenCells {
    pub measures: [Measure; 2],
    bounds: Bounds,
    hidden: Vec<bool>,
    empty: bool,
}

impl HiddenCells {
    /// Entités qui restent.
    pub fn left(&self, numbers: &[Arc<Numbers>; 2]) -> Vec<u32> {
        let hidden = |cell: Option<usize>| match cell {
            Some(cell) => self.hidden.get(cell).copied().unwrap_or_default(),
            None => self.empty,
        };
        let cells = (0..).zip(self.bounds.cells(numbers));
        (cells.filter(|(_, cell)| !hidden(*cell)))
            .map(|(feature, _)| feature)
            .collect()
    }
}

/// Case de chaque entité.
#[derive(Debug)]
pub struct Crossing {
    /// D'où il vient.
    attributes: Weak<Attributes>,
    crs: u16,
    /// Ce qu'on lui demandait, avec les limites qu'il a trouvées.
    bivariate: Bivariate,
    /// Ou le champ qui n'existe pas, ou plus.
    numbers: Result<[Arc<Numbers>; 2], String>,
    /// Après les cases, un dernier rang pour « Sans valeur ».
    of: Arc<Vec<u32>>,
    /// Nombre d'entités par case, puis sans valeur.
    counts: Vec<usize>,
}

/// De quoi dessiner les histogrammes et écrire la légende.
impl Serialize for Crossing {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Side<'a> {
            range: Option<[f64; 2]>,
            histogram: &'a [usize],
        }
        #[derive(Serialize)]
        struct Brief<'a> {
            found: bool,
            empty: bool,
            axes: Option<[Side<'a>; 2]>,
            counts: &'a [usize],
        }
        let numbers = self.numbers.as_ref().ok();
        let axes = numbers.map(|both| {
            both.each_ref().map(|numbers| Side {
                range: numbers.spread.range(),
                histogram: &numbers.histogram,
            })
        });
        Brief {
            found: numbers.is_some(),
            empty: self.counts.last().is_some_and(|count| *count > 0),
            axes,
            counts: self.counts.split_last().map_or(&[], |(_, cells)| cells),
        }
        .serialize(serializer)
    }
}

impl Crossing {
    fn new(
        mut bivariate: Bivariate,
        facts: Facts,
        numbers: Result<[Arc<Numbers>; 2], String>,
    ) -> Self {
        let (mut of, mut counts) = (Vec::new(), Vec::new());
        if let Ok(both) = &numbers {
            let limits = |axis: usize| {
                let spread = &both[axis].spread;
                bivariate.axes[axis].limits_for(bivariate.side, spread)
            };
            bivariate.follow([limits(0), limits(1)]);
            let empty = bivariate.items.len();
            let bounds = bivariate.bounds();
            let cells = bounds.cells(both).map(|cell| cell.unwrap_or(empty));
            counts.resize(empty + 1, 0);
            of.reserve_exact(facts.data.features);
            for cell in cells {
                counts[cell] += 1;
                of.push(cell as u32);
            }
        }
        Self {
            attributes: Arc::downgrade(facts.attributes),
            crs: facts.crs,
            bivariate,
            numbers,
            of: Arc::new(of),
            counts,
        }
    }

    /// Champ qui n'existe pas, ou plus.
    pub fn lost(&self) -> Option<&str> {
        self.numbers.as_ref().err().map(String::as_str)
    }

    /// C'est bien ce que demandent ces réglages, à leurs limites près si elles se calculent.
    fn answers(&self, asked: &Bivariate) -> bool {
        let axes = self.bivariate.axes.iter().zip(&asked.axes);
        self.bivariate.side == asked.side && axes.into_iter().all(|(own, asked)| own.answers(asked))
    }

    /// La carte peut le montrer tel quel.
    fn suits(&self, asked: &Bivariate) -> bool {
        let mut axes = self.bivariate.axes.iter().zip(&asked.axes);
        match self.lost() {
            Some(_) => axes.all(|(own, asked)| own.measure == asked.measure),
            None => axes.all(|(own, asked)| own.limits == asked.limits) && self.answers(asked),
        }
    }

    fn is_of(&self, facts: Facts) -> bool {
        self.attributes.as_ptr() == Arc::as_ptr(facts.attributes) && self.crs == facts.crs
    }
}

impl LayerInfo {
    /// Choroplèthe bivariée qu'elle montre, si elle est représentée ainsi.
    pub fn shown_bivariate(&self) -> Option<&Bivariate> {
        let shown = self.bivariate.as_ref();
        shown.filter(|_| self.look == Look::Bivariate)
    }

    /// Son croisement est celui de ses réglages, d'après ses attributs actuels.
    pub fn is_crossed(&self) -> bool {
        let shown = self.shown_bivariate().zip(self.crossing.as_ref());
        shown.is_some_and(|(bivariate, crossing)| {
            crossing.is_of(self.facts()) && crossing.suits(bivariate)
        })
    }

    /// Prend ce croisement s'il est encore d'actualité, avec les limites qu'il a trouvées.
    pub fn crossed_by(&mut self, crossing: &Arc<Crossing>) {
        let shown = self.look == Look::Bivariate && crossing.is_of(self.facts());
        let Some(bivariate) = self.bivariate.as_mut().filter(|_| shown) else {
            return;
        };
        if crossing.lost().is_none() {
            if !crossing.answers(bivariate) {
                return;
            }
            let Bounds(limits) = crossing.bivariate.bounds();
            bivariate.follow(limits);
        }
        self.crossing = Some(crossing.clone());
    }

    /// Couleurs de ses entités. `None` : un de ses champs n'existe plus.
    pub fn crossed(&self) -> Option<Classes> {
        let (bivariate, crossing) = self.shown_bivariate().zip(self.crossing.as_ref())?;
        let legend = &bivariate.legend;
        let entries = bivariate.items.iter().chain([&legend.empty]);
        crossing.lost().is_none().then(|| Classes {
            of: crossing.of.clone(),
            tints: Arc::new(entries.map(|entry| legend.tint(entry)).collect()),
        })
    }
}

impl LayerList {
    /// Déplace les limites d'un des deux nombres.
    pub fn set_axis_limits(&mut self, id: u32, axis: usize, limits: Vec<f64>) {
        if let Some(bivariate) = self.bivariate(id) {
            bivariate.set_limits(axis, limits);
        }
    }

    /// Nomme un côté de la légende.
    pub fn set_axis_title(&mut self, id: u32, axis: usize, title: Option<String>) {
        let axis = (self.bivariate(id)).and_then(|bivariate| bivariate.axes.get_mut(axis));
        if let Some(axis) = axis {
            axis.title = crate::legend::settled(title);
        }
    }

    fn bivariate(&mut self, id: u32) -> Option<&mut Bivariate> {
        let rank = self.rank(id)?;
        self.layers[rank].bivariate.as_mut()
    }
}

impl Columns {
    /// Les deux nombres d'une couche, ou le champ qui manque.
    pub fn both(
        &self,
        facts: Facts,
        [first, second]: [&Measure; 2],
    ) -> Result<Result<[Arc<Numbers>; 2], String>, &'static str> {
        let first = self.numbers(facts, first)?;
        let second = self.numbers(facts, second)?;
        Ok(first.and_then(|first| Ok([first, second?])))
    }

    /// Range les entités d'une couche dans les cases de sa choroplèthe bivariée.
    pub fn crossing(&self, bivariate: &Bivariate, facts: Facts) -> Result<Crossing, &'static str> {
        let numbers = self.both(facts, bivariate.axes.each_ref().map(|axis| &axis.measure))?;
        Ok(Crossing::new(bivariate.clone(), facts, numbers))
    }

    /// Croise deux nombres. Celui qui ne change pas garde ses limites ; la grille, les méthodes, la
    /// palette et le contour restent ceux de la couche.
    pub fn cross(
        &self,
        layer: &LayerInfo,
        measures: [Measure; 2],
    ) -> Result<(Bivariate, Crossing), &'static str> {
        let bivariate = match &layer.bivariate {
            Some(before) => {
                let mut axes = before.axes.clone();
                for (axis, measure) in axes.iter_mut().zip(measures) {
                    if axis.measure != measure {
                        // Des limites écrites pour un nombre n'ont pas de sens pour un autre.
                        let mut manner = axis.manner;
                        if manner.method == Method::Manual {
                            manner.method = Method::Quantiles;
                        }
                        *axis = Axis::new(measure, manner);
                    }
                }
                Bivariate {
                    axes,
                    side: before.side,
                    items: Vec::new(),
                    legend: before.legend.renewed(),
                }
            }
            None => {
                let mut legend = Legend::new(first_grid(), layer.kind, &layer.style);
                // Neuf couleurs : un gris uni ressemblerait à l'une d'elles.
                legend.empty.hatched = true;
                Bivariate {
                    axes: measures.map(|measure| Axis::new(measure, Manner::default())),
                    side: MOST,
                    items: Vec::new(),
                    legend,
                }
            }
        };
        self.cross_with(bivariate, layer)
    }

    /// La même, avec une autre grille ou d'autres méthodes.
    pub fn rearrange(
        &self,
        layer: &LayerInfo,
        side: usize,
        manners: [Manner; 2],
    ) -> Result<(Bivariate, Crossing), &'static str> {
        let mut bivariate = layer.bivariate.clone().ok_or("content")?;
        let measures = bivariate.axes.each_ref().map(|axis| &axis.measure);
        let numbers = self.both(layer.facts(), measures)?;
        bivariate.rearrange(side, manners, &numbers.map_err(|_| "content")?);
        self.cross_with(bivariate, layer)
    }

    fn cross_with(
        &self,
        bivariate: Bivariate,
        layer: &LayerInfo,
    ) -> Result<(Bivariate, Crossing), &'static str> {
        let crossing = self.crossing(&bivariate, layer.facts())?;
        match crossing.lost() {
            Some(_) => Err("content"),
            None => Ok((crossing.bivariate.clone(), crossing)),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::choropleth::Divisor;
    use crate::filters::features;
    use crate::filters::tests::holding;
    use crate::history::History;
    use crate::joins::tests::{desk, how, settle};
    use crate::legend::{Paint, palettes, rgb};
    use crate::project::Project;

    const LAYER: u32 = 0;

    fn measure(field: &str) -> Measure {
        Measure {
            field: field.into(),
            divisor: None,
        }
    }

    fn manner(method: Method) -> Manner {
        Manner {
            method,
            ..Manner::default()
        }
    }

    /// Neuf entités, une par case, puis une à qui il manque `b`. `tied` n'a que deux valeurs.
    fn squares() -> LayerList {
        let written = (0..10).map(|i| {
            let a = i + 1;
            let b = match i {
                9 => "null".to_owned(),
                _ => (i / 3 + i % 3 * 3 + 1).to_string(),
            };
            let tied = i32::from(i > 4);
            format!(
                r#"{{"type":"Feature","properties":{{"a":{a},"b":{b},"tied":{tied}}},"geometry":{{"type":"Point","coordinates":[2.0,47.0]}}}}"#
            )
        });
        holding(&written.collect::<Vec<_>>())
    }

    fn take(list: &mut LayerList, (bivariate, crossing): (Bivariate, Crossing)) {
        let layer = &mut list.layers[0];
        (layer.look, layer.bivariate) = (Look::Bivariate, Some(bivariate));
        layer.crossed_by(&Arc::new(crossing));
        assert!(layer.is_crossed());
    }

    fn cross(columns: &Columns, list: &mut LayerList, first: &str, second: &str) {
        let measures = [measure(first), measure(second)];
        let crossed = columns.cross(&list.layers[0], measures).unwrap();
        take(list, crossed);
    }

    fn rearrange(columns: &Columns, list: &mut LayerList, side: usize, manners: [Manner; 2]) {
        let crossed = columns.rearrange(&list.layers[0], side, manners).unwrap();
        take(list, crossed);
    }

    fn known(list: &LayerList) -> &Bivariate {
        list.layers[0].bivariate.as_ref().unwrap()
    }

    fn limits(list: &LayerList) -> [&[f64]; 2] {
        known(list).axes.each_ref().map(|axis| &axis.limits[..])
    }

    /// Place de la couleur de chaque entité dans la palette. `None` : le gris.
    fn painted(list: &LayerList) -> Vec<Option<usize>> {
        let Paint::Classes(classes) = list.layers[0].paint() else {
            panic!("chaque entité a sa couleur");
        };
        let colors = grid(&known(list).legend.palette);
        let place = |rank: &u32| {
            let fill = classes.tints[*rank as usize].fill;
            let place = colors.iter().position(|color| *color == fill);
            assert!(place.is_some() || fill == rgb(&palettes().empty));
            place
        };
        classes.of.iter().map(place).collect()
    }

    fn follow(columns: &Columns, list: &mut LayerList) -> usize {
        settle(columns, list, &mut Vec::new())
    }

    fn counts(list: &LayerList) -> &[usize] {
        &list.layers[0].crossing.as_ref().unwrap().counts
    }

    #[test]
    fn each_feature_takes_the_color_of_its_cell() {
        let (columns, mut list) = (Columns::default(), squares());
        cross(&columns, &mut list, "a", "b");
        // Une valeur absente de `b` compte quand même pour les classes de `a`.
        assert_eq!(limits(&list)[0], [4.0, 7.0]);
        assert_eq!(limits(&list)[1].len(), 2);
        assert_eq!(
            painted(&list),
            [0, 3, 6, 0, 4, 7, 1, 5, 8, 9].map(|place| (place < 9).then_some(place))
        );
        assert_eq!(counts(&list), [2, 1, 0, 1, 1, 1, 1, 1, 1, 1]);
        assert_eq!(follow(&columns, &mut list), 0, "rien n'attend");

        // Deux classes prennent les coins de la palette.
        rearrange(&columns, &mut list, 2, [Manner::default(); 2]);
        assert_eq!(limits(&list), [&[5.5][..], &[5.0][..]]);
        let corners = [0, 0, 6, 0, 0, 8, 2, 8, 8, 9];
        assert_eq!(
            painted(&list),
            corners.map(|place| (place < 9).then_some(place))
        );
        // Inverser un nombre retourne la grille dans un seul sens.
        let reversed = Manner {
            reversed: true,
            ..Manner::default()
        };
        rearrange(&columns, &mut list, 2, [reversed, Manner::default()]);
        assert_eq!(painted(&list)[0], Some(2));
        assert_eq!(painted(&list)[8], Some(6));
        list.set_palette(LAYER, "or-et-marine".into(), false);
        assert_eq!(painted(&list)[0], Some(2));
        rearrange(&columns, &mut list, 400, [Manner::default(); 2]);
        assert_eq!(known(&list).side, 3);
    }

    #[test]
    fn features_without_a_value_are_hatched() {
        let (columns, mut list) = (Columns::default(), squares());
        cross(&columns, &mut list, "a", "b");
        let hatched = |list: &LayerList| {
            let classes = list.layers[0].crossed().unwrap();
            let tints = classes.tints.iter().map(|tint| tint.hatched);
            tints.collect::<Vec<_>>()
        };
        let only_last: Vec<_> = (0..10).map(|rank| rank == 9).collect();
        assert_eq!(hatched(&list), only_last);
        // Un choix qui reste quand un des champs change.
        list.set_entry(LAYER, None, Entry::new([9; 3]));
        assert_eq!(hatched(&list), [false; 10]);
        cross(&columns, &mut list, "a", "a");
        assert_eq!(
            known(&list).legend.empty,
            Entry::new(rgb(&palettes().empty))
        );
    }

    #[test]
    fn equal_values_make_a_rectangle() {
        let (columns, mut list) = (Columns::default(), squares());
        cross(&columns, &mut list, "tied", "a");
        assert_eq!(
            (known(&list).shape(), known(&list).items.len()),
            ([2, 3], 6)
        );
        assert_eq!(painted(&list)[0], Some(0));
        assert_eq!(
            painted(&list)[9],
            Some(8),
            "les deux classes sont aux bouts"
        );
        // Autant de cases, mais plus la même forme : chacune reprend sa couleur.
        let before = known(&list).items.clone();
        cross(&columns, &mut list, "a", "tied");
        assert_eq!(known(&list).shape(), [3, 2]);
        assert_ne!(known(&list).items, before);
        assert_eq!(painted(&list)[9], Some(8));
        // Un champ divisé par lui-même n'a qu'une valeur.
        let one = Measure {
            field: "a".into(),
            divisor: Some(Divisor::Field("a".into())),
        };
        let crossed = columns.cross(&list.layers[0], [one, measure("a")]);
        take(&mut list, crossed.unwrap());
        assert_eq!(known(&list).shape(), [1, 3]);
        assert_eq!(painted(&list)[0], Some(1), "au milieu");
    }

    #[test]
    fn each_number_has_its_own_method() {
        let (columns, mut list) = (Columns::default(), squares());
        cross(&columns, &mut list, "a", "b");
        let around = manner(Method::Deviation);
        rearrange(&columns, &mut list, 3, [around, manner(Method::Equal)]);
        // Moyenne 5,5, écart-type 2,87 : à un demi de chaque côté.
        let [first, second] = limits(&list);
        assert!((first[0] - 4.063_859).abs() < 1e-6 && (first[1] - 6.936_141).abs() < 1e-6);
        assert!((second[0] - 11.0 / 3.0).abs() < 1e-9);
        rearrange(&columns, &mut list, 2, [around, manner(Method::Jenks)]);
        assert_eq!(limits(&list)[0], [5.5], "la moyenne seule");

        // Écrites à la main, elles restent quand l'autre nombre change.
        rearrange(&columns, &mut list, 3, [manner(Method::Equal); 2]);
        list.set_axis_limits(LAYER, 0, vec![2.0, 3.0]);
        assert_eq!(list.layers[0].paint(), Paint::Awaited);
        assert_eq!(follow(&columns, &mut list), 1);
        assert_eq!(known(&list).axes[0].manner.method, Method::Manual);
        assert_eq!(
            painted(&list)[2],
            Some(7),
            "trois est dans la seconde classe"
        );
        for wrong in [vec![3.0, 2.0], vec![2.0], vec![2.0, f64::NAN]] {
            list.set_axis_limits(LAYER, 0, wrong);
        }
        list.set_axis_limits(LAYER, 9, vec![1.0, 2.0]);
        list.set_axis_title(LAYER, 0, Some(" Petits ".into()));
        cross(&columns, &mut list, "a", "tied");
        assert_eq!(limits(&list)[0], [2.0, 3.0]);
        assert_eq!(known(&list).axes[0].title.as_deref(), Some("Petits"));
        // Une classe de moins : les plus étroites se rejoignent.
        rearrange(&columns, &mut list, 2, [manner(Method::Manual); 2]);
        assert_eq!(limits(&list)[0], [3.0]);
        cross(&columns, &mut list, "b", "tied");
        let axis = &known(&list).axes[0];
        assert_eq!(
            (axis.manner.method, &axis.title),
            (Method::Quantiles, &None)
        );
    }

    #[test]
    fn a_hidden_cell_leaves_the_map() {
        let (columns, mut list) = (Columns::default(), squares());
        cross(&columns, &mut list, "a", "b");
        let hidden = Entry {
            hidden: true,
            ..Entry::new([9; 3])
        };
        list.set_entry(LAYER, Some(0), hidden.clone());
        follow(&columns, &mut list);
        let shown = |list: &LayerList| features(&list.layers[0].shown).map(<[u32]>::to_vec);
        assert_eq!(shown(&list), Some(vec![1, 2, 4, 5, 6, 7, 8, 9]));
        list.set_entry(LAYER, None, hidden);
        follow(&columns, &mut list);
        assert_eq!(shown(&list), Some(vec![1, 2, 4, 5, 6, 7, 8]));
        assert!(list.layers[0].kept.is_none(), "la table les garde");
        // Un filtre ne change ni les limites, ni les effectifs.
        let before = known(&list).clone();
        let rule = gisele_io::Rule::Range {
            min: Some(6.0),
            max: None,
            empty: false,
        };
        list.set_filter(LAYER, "a", Some(rule));
        follow(&columns, &mut list);
        assert_eq!(shown(&list), Some(vec![5, 6, 7, 8]));
        assert_eq!((known(&list), counts(&list)[0]), (&before, 2));
        // Une limite déplacée change ce qui est caché, une couleur inversée non.
        list.set_axis_limits(LAYER, 0, vec![6.0, 7.0]);
        follow(&columns, &mut list);
        assert_eq!(shown(&list), Some(vec![5, 6, 7, 8]));
        let manners = known(&list).axes.each_ref().map(|axis| Manner {
            reversed: true,
            ..axis.manner
        });
        rearrange(&columns, &mut list, 3, manners);
        assert!(known(&list).items[0].hidden);
        // Une autre méthode donne d'autres cases, toutes visibles.
        rearrange(&columns, &mut list, 3, [manner(Method::Equal); 2]);
        assert!(known(&list).items.iter().all(|entry| !entry.hidden));
        list.set_look(LAYER, Look::Simple);
        list.set_filter(LAYER, "a", None);
        follow(&columns, &mut list);
        assert_eq!(shown(&list), None);
        list.set_look(LAYER, Look::Bivariate);
        list.layers[0].show_all();
        follow(&columns, &mut list);
        assert_eq!(shown(&list), None);
    }

    #[test]
    fn it_is_saved_and_undone() {
        let (columns, mut list) = (Columns::default(), squares());
        let mut history = History::default();
        let before = Project::content(&list);
        history.record(&mut list, None, Instant::now(), |list| {
            cross(&columns, list, "a", "b");
        });
        assert!(
            !serde_json::to_string(&before)
                .unwrap()
                .contains("bivariate")
        );
        // Un nombre que la lecture ordinaire du JSON arrondirait.
        list.set_axis_limits(LAYER, 1, vec![0.1 + 0.2, 5.000000000000001]);
        list.set_axis_title(LAYER, 1, Some("Hauteur".into()));
        follow(&columns, &mut list);
        let written = serde_json::to_string(&Project::new(&list, None, None)).unwrap();
        assert!(written.contains(r#""look":"bivariate""#), "{written}");
        let read: Project = serde_json::from_str(&written).unwrap();
        let mut ids = 0..;
        let (opened, ..) = read.open(std::path::Path::new("/"), || ids.next().unwrap());
        assert_eq!(opened.layers[0].bivariate, list.layers[0].bivariate);

        let then = history.step(true, &list).unwrap();
        list.restore(then);
        assert_eq!(Project::content(&list), before);
        let then = history.step(false, &list).unwrap();
        list.restore(then);
        assert_eq!(known(&list).axes[1].manner.method, Method::Manual);
        assert!(matches!(list.layers[0].paint(), Paint::Classes(_)));
    }

    #[test]
    fn a_retouched_project_still_opens() {
        let read = r#"{"axes":[{"field":"x","method":"continuous","limits":["1","2","3"],"title":" "},{"field":"y","divisor":"area","method":"manual","limits":[4]}],"side":9,"items":[],"palette":"?","empty":{"color":[1,2,3]}}"#;
        let bivariate: Bivariate = serde_json::from_str(read).unwrap();
        let bivariate = bivariate.settled();
        assert_eq!((bivariate.side, bivariate.shape()), (3, [1, 2]));
        assert_eq!(bivariate.items.len(), 2);
        let [first, second] = &bivariate.axes;
        assert_eq!(
            (first.manner.method, &first.title),
            (Method::Quantiles, &None)
        );
        assert_eq!(second.measure.divisor, Some(Divisor::Area));
        assert_eq!(bivariate.items[0].color, grid("ocre-et-ardoise")[1]);
    }

    #[test]
    fn a_field_can_come_from_a_table_and_leave_with_it() {
        let (_folder, mut list) = desk();
        let columns = Columns::default();
        list.set_join(LAYER, 7, Some(how(None)));
        follow(&columns, &mut list);
        cross(&columns, &mut list, "surface", "pop");
        assert_eq!(counts(&list).iter().sum::<usize>(), 5);
        assert_eq!(counts(&list).last(), Some(&2), "il en manque un des deux");
        // Le tableau est filtré : les classes suivent ses nouvelles valeurs.
        list.set_query(7, Some("an = 2010".into()));
        assert!(follow(&columns, &mut list) > 0);
        assert_eq!(known(&list).shape(), [3, 1]);
        list.set_join(LAYER, 7, None);
        list.move_layer(7, None, usize::MAX);
        let layer = &list.layers[0];
        assert_eq!((layer.look, &layer.bivariate), (Look::Simple, &None));

        // Un champ disparu du fichier : la couche reprend sa couleur, et garde ses réglages.
        cross(&columns, &mut list, "surface", "surface");
        let before = known(&list).axes[0].limits.clone();
        list.layers[0].bivariate.as_mut().unwrap().axes[1].measure = measure("ancien");
        follow(&columns, &mut list);
        assert_eq!(list.layers[0].paint(), Paint::Plain);
        assert_eq!(limits(&list)[0], before);
        assert_eq!(
            columns
                .cross(&list.layers[0], [measure("surface"), measure("ancien")])
                .err(),
            Some("content")
        );
    }

    /// L'interface lit ces champs par leur nom : ce test fige le contrat.
    #[test]
    fn it_matches_what_the_interface_reads() {
        let (columns, mut list) = (Columns::default(), squares());
        cross(&columns, &mut list, "a", "b");
        rearrange(
            &columns,
            &mut list,
            2,
            [Manner::default(), manner(Method::Equal)],
        );
        let written = serde_json::to_value(&list.layers[0]).unwrap();
        assert_eq!(written["look"], "bivariate");
        let expected = r##"{"axes":[{"field":"a","method":"quantiles","half":true,"limits":[5.5],"title":null},{"field":"b","method":"equal","half":true,"limits":[5.0],"title":null}],"side":2,"items":[{"color":[252,243,221]},{"color":[234,138,24]},{"color":[63,137,177]},{"color":[57,38,32]}],"title":null,"palette":"ocre-et-ardoise","reversed":false,"empty":{"color":[214,210,200],"hatched":true},"sameOutline":false,"outline":[77,73,67]}"##;
        let expected: serde_json::Value = serde_json::from_str(expected).unwrap();
        assert_eq!(written["bivariate"], expected);
        let crossing = &written["crossing"];
        assert_eq!(
            (&crossing["found"], &crossing["empty"]),
            (&true.into(), &true.into())
        );
        assert_eq!(crossing["counts"].to_string(), "[4,1,1,3]");
        assert_eq!(crossing["axes"][0]["range"].to_string(), "[1.0,10.0]");
        assert_eq!(
            crossing["axes"][1]["histogram"].as_array().unwrap().len(),
            48
        );
        let read: Manner = serde_json::from_str(r#"{"method":"jenks","reversed":true}"#).unwrap();
        assert!(read.reversed && !read.half);
    }
}
