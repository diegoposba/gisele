//! Choroplèthes : une couleur d'après un nombre, en classes ou en dégradé. La couche retient les
//! limites et l'aspect de chaque classe ; la classe de chaque entité se calcule à l'écart du fil
//! principal.
//!
//! Les limites viennent de toute la couche : un filtre n'y change rien, et deux cartes filtrées
//! restent comparables.

use std::sync::{Arc, Weak};

use gisele_core::area::areas;
use gisele_core::classes::{Cut, Spread, class_of};
use gisele_core::crs::Crs;
use gisele_core::layer::VectorData;
use gisele_io::Attributes;
use serde::{Deserialize, Serialize, Serializer};

use crate::filters::{Columns, Facts};
use crate::layers::{LayerInfo, LayerList, guard};
use crate::legend::{Colors, Entry, Legend, Look, Ramp, first_ramp, ramp};

/// Nombre de classes que l'on peut demander.
const CLASSES: std::ops::RangeInclusive<usize> = 2..=20;
/// Teintes d'un dégradé : assez pour que l'œil n'en voie pas les marches.
const LEVELS: usize = 256;
/// Barres de l'histogramme.
pub const BINS: usize = 48;
/// Calculs gardés en mémoire, au plus.
const NUMBERS: usize = 4;

/// Nombre que l'on représente.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Measure {
    pub field: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub divisor: Option<Divisor>,
}

/// Par quoi le diviser, pour un taux ou une densité.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Divisor {
    /// La surface de l'entité, en kilomètres carrés.
    Area,
    Field(String),
}

impl Measure {
    /// Champs dont elle dépend.
    pub fn fields(&self) -> impl Iterator<Item = &str> {
        let divisor = match &self.divisor {
            Some(Divisor::Field(field)) => Some(field.as_str()),
            _ => None,
        };
        [self.field.as_str()].into_iter().chain(divisor)
    }
}

/// Façon de placer les limites.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Method {
    /// Un dégradé, sans classes.
    #[default]
    Continuous,
    Jenks,
    Quantiles,
    Equal,
    Deviation,
    Manual,
}

/// Ce que l'on demande : la méthode, et ses réglages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub method: Method,
    /// Nombre de classes. Il peut y en avoir moins, si trop de valeurs sont égales.
    pub classes: usize,
    /// Pour la moyenne et l'écart-type : un demi-écart-type par classe, au lieu d'un.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub half: bool,
}

impl Default for Plan {
    fn default() -> Self {
        Self {
            method: Method::default(),
            classes: 5,
            half: false,
        }
    }
}

impl Plan {
    fn settled(mut self) -> Self {
        self.classes = self.classes.clamp(*CLASSES.start(), *CLASSES.end());
        self
    }

    fn is_continuous(self) -> bool {
        self.method == Method::Continuous
    }

    /// Limites calculées. `None` : elles sont écrites à la main, ou c'est un dégradé.
    pub fn cut(self, spread: &Spread) -> Option<Vec<f64>> {
        let step = if self.half { 0.5 } else { 1.0 };
        let cut = match self.method {
            Method::Continuous | Method::Manual => return None,
            Method::Jenks => Cut::Jenks(self.classes),
            Method::Quantiles => Cut::Quantiles(self.classes),
            Method::Equal => Cut::Equal(self.classes),
            Method::Deviation => Cut::Deviation { step },
        };
        Some(spread.cut(cut))
    }
}

/// Réglages gardés par la couche, même quand elle est représentée autrement.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Choropleth {
    #[serde(flatten)]
    pub measure: Measure,
    #[serde(flatten)]
    pub shades: Shades,
}

/// Couleurs d'un nombre : la méthode, les limites qu'elle donne, et l'aspect de chaque classe. Celles
/// d'une choroplèthe, ou d'hexagones.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Shades {
    #[serde(flatten)]
    pub plan: Plan,
    /// Les bouts du dégradé ont été choisis. Sinon, ce sont les valeurs extrêmes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    by_hand: bool,
    /// Entre les classes, par ordre croissant. Pour un dégradé : ses deux bouts, et son milieu si la
    /// palette a deux teintes.
    #[serde(with = "exact")]
    pub limits: Vec<f64>,
    /// Classe qui commence à la moyenne : le milieu d'une palette à deux teintes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    middle: Option<usize>,
    /// Aspect de chaque classe. Vide pour un dégradé.
    pub items: Vec<Entry>,
    /// Aspects choisis quand il y avait un autre nombre de classes. Une autre taille d'hexagones, ou
    /// un filtre, en donne parfois moins : ils reviennent avec elles.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    aside: Vec<Aside>,
    #[serde(flatten)]
    pub legend: Legend,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Aside {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    middle: Option<usize>,
    items: Vec<Entry>,
}

/// Des nombres écrits en texte se relisent tels quels, au dernier chiffre près : une valeur posée
/// sur une limite ne change pas de classe à l'ouverture d'un projet.
pub mod exact {
    use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};

    pub fn serialize<S: Serializer>(list: &[f64], serializer: S) -> Result<S::Ok, S::Error> {
        let texts: Vec<_> = list.iter().map(f64::to_string).collect();
        texts.serialize(serializer)
    }

    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Written {
        Text(String),
        Number(f64),
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<f64>, D::Error> {
        let list = Vec::<Written>::deserialize(deserializer)?;
        let numbers = list.into_iter().map(|written| match written {
            Written::Text(text) => text.parse().map_err(D::Error::custom),
            Written::Number(number) => Ok(number),
        });
        numbers.collect()
    }
}

/// Ce que l'interface en sait.
pub fn brief<S: Serializer>(
    choropleth: &Option<Choropleth>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    #[derive(Serialize)]
    struct Brief<'a> {
        #[serde(flatten)]
        measure: &'a Measure,
        #[serde(flatten)]
        shades: ShadesBrief<'a>,
    }
    let brief = choropleth.as_ref().map(|choropleth| Brief {
        measure: &choropleth.measure,
        shades: choropleth.shades.brief(),
    });
    brief.serialize(serializer)
}

/// La même chose pour les couleurs d'un nombre.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShadesBrief<'a> {
    title: Option<&'a str>,
    #[serde(flatten)]
    plan: Plan,
    by_hand: bool,
    limits: &'a [f64],
    items: &'a [Entry],
    palette: &'a str,
    reversed: bool,
    empty: &'a Entry,
    same_outline: bool,
    outline: [u8; 3],
}

pub fn is_rising(limits: &[f64]) -> bool {
    limits.iter().all(|limit| limit.is_finite()) && limits.is_sorted_by(|a, b| a < b)
}

impl Choropleth {
    /// Écarte ce qui n'a pas de sens, dans un projet retouché.
    pub fn settled(self) -> Self {
        Self {
            measure: self.measure,
            shades: self.shades.settled(),
        }
    }

    /// Ce que cachent ses classes cachées. `None` : rien.
    pub fn hidden(&self) -> Option<HiddenClasses> {
        let hidden = self.shades.hidden()?;
        Some(HiddenClasses {
            measure: self.measure.clone(),
            hidden,
        })
    }
}

impl Shades {
    pub fn new(plan: Plan, legend: Legend) -> Self {
        Self {
            plan,
            by_hand: false,
            limits: Vec::new(),
            middle: None,
            items: Vec::new(),
            aside: Vec::new(),
            legend,
        }
    }

    pub fn brief(&self) -> ShadesBrief<'_> {
        ShadesBrief {
            title: self.legend.title.as_deref(),
            plan: self.plan,
            by_hand: self.by_hand,
            limits: &self.limits,
            items: &self.items,
            palette: &self.legend.palette,
            reversed: self.legend.reversed,
            empty: &self.legend.empty,
            same_outline: self.legend.same_outline,
            outline: self.legend.outline,
        }
    }

    /// Celles d'un autre nombre. La méthode, la palette et le contour restent.
    pub fn renewed(&self) -> Self {
        let method = match self.plan.method {
            // Des limites écrites pour un nombre n'ont pas de sens pour un autre.
            Method::Manual => Method::Quantiles,
            method => method,
        };
        Self::new(
            Plan {
                method,
                ..self.plan
            },
            self.legend.renewed(),
        )
    }

    fn ramp(&self) -> &'static Ramp {
        ramp(&self.legend.palette)
    }

    /// Couleur de chaque classe dans la palette. `middle` : voir [`Shades::middle`].
    fn colors(&self, count: usize, middle: Option<usize>) -> impl Iterator<Item = [u8; 3]> + use<> {
        let (ramp, reversed) = (self.ramp(), self.legend.reversed);
        // Une palette à deux teintes garde son milieu à la moyenne, même s'il y a plus de classes
        // d'un côté.
        let (skipped, steps) = match middle.filter(|_| ramp.diverging) {
            Some(below) => {
                let most = below.max(count.saturating_sub(below));
                (most - below, 2 * most - 1)
            }
            None => (0, count.saturating_sub(1)),
        };
        (0..count).map(move |rank| {
            let place = match steps {
                0 => 0.5,
                steps => (skipped + rank) as f64 / steps as f64,
            };
            ramp.at(place, reversed)
        })
    }

    /// Redonne à chaque classe sa couleur dans la palette.
    pub fn paint(&mut self) {
        let colors = self.colors(self.items.len(), self.middle);
        for (entry, color) in self.items.iter_mut().zip(colors) {
            entry.color = color;
        }
        for rank in 0..self.aside.len() {
            let aside = &self.aside[rank];
            let colors = self.colors(aside.items.len(), aside.middle);
            for (entry, color) in self.aside[rank].items.iter_mut().zip(colors) {
                entry.color = color;
            }
        }
    }

    /// L'aspect actuel des classes, si ce n'est pas celui que donne la palette.
    fn own_looks(&self) -> Option<Aside> {
        let colors = self.colors(self.items.len(), self.middle);
        let plain = self.items.iter().cloned().eq(colors.map(Entry::new));
        (!plain).then(|| Aside {
            middle: self.middle,
            items: self.items.clone(),
        })
    }

    /// Prend ces limites. L'aspect des classes ne reste que s'il y en a toujours autant : sinon, il
    /// est mis de côté.
    pub fn follow(&mut self, limits: Vec<f64>, spread: &Spread) {
        let before = self.own_looks();
        self.limits = limits;
        if self.plan.method == Method::Deviation {
            let below = self.limits.partition_point(|limit| *limit < spread.mean());
            let middle = Some(below + 1).filter(|_| below < self.limits.len());
            let moved = self.middle.is_some() && self.middle != middle;
            self.middle = middle;
            // Deux teintes se séparent à la moyenne : elles la suivent.
            if moved && self.ramp().diverging {
                self.items.clear();
            }
        }
        if self.items.len() != self.count() {
            self.aside.extend(before);
            self.dress();
            if let Some(known) = self.take_aside(self.items.len(), self.middle) {
                self.items = known;
            }
        }
    }

    /// Reprend l'aspect choisi pour autant de classes, si c'est le cas.
    fn take_aside(&mut self, count: usize, middle: Option<usize>) -> Option<Vec<Entry>> {
        let split = self.ramp().diverging;
        let same = |aside: &Aside| aside.items.len() == count && (!split || aside.middle == middle);
        let rank = self.aside.iter().rposition(same)?;
        let known = self.aside.remove(rank);
        // Un seul par nombre de classes : le dernier.
        self.aside.retain(|aside| !same(aside));
        Some(known.items)
    }

    /// Nombre de classes que donnent ses limites.
    fn count(&self) -> usize {
        match self.plan.method {
            Method::Continuous => 0,
            _ => self.limits.len() + 1,
        }
    }

    /// Accorde l'aspect des classes à leur nombre.
    fn dress(&mut self) {
        let count = self.count();
        if self.items.len() != count {
            let colors = self.colors(count, self.middle);
            self.items = colors.map(Entry::new).collect();
        }
    }

    /// Ce qui en a été choisi : ni leurs limites, si elles se calculent, ni le nombre de classes
    /// qu'elles donnent.
    pub fn chosen(mut self) -> Self {
        if self.plan.method != Method::Manual {
            // Celui d'avant ne vaut plus rien.
            self.take_aside(self.items.len(), self.middle);
            self.aside.extend(self.own_looks());
            let split = self.ramp().diverging;
            for aside in self.aside.iter_mut().filter(|_| !split) {
                aside.middle = None;
            }
            let order = |aside: &Aside| (aside.items.len(), aside.middle);
            self.aside.sort_by_key(order);
            self.items.clear();
            self.middle = None;
            if !self.by_hand {
                self.limits.clear();
            }
        }
        self
    }

    /// Limites qui conviennent à ces nombres.
    pub fn limits_for(&self, spread: &Spread) -> Vec<f64> {
        if let Some(limits) = self.plan.cut(spread) {
            return limits;
        }
        if self.plan.method == Method::Manual || self.by_hand {
            return self.limits.clone();
        }
        let Some([min, max]) = spread.range() else {
            return Vec::new();
        };
        // Des hausses et des baisses se séparent à zéro, le reste à la moyenne.
        let crossed = min < 0.0 && max > 0.0;
        let middle = if crossed { 0.0 } else { spread.mean() };
        match self.ramp().diverging {
            true => vec![min, middle, max],
            false => vec![min, max],
        }
    }

    pub fn set_palette(&mut self, palette: String, reversed: bool) {
        (self.legend.palette, self.legend.reversed) = (palette, reversed);
        self.fit_ends();
        self.paint();
    }

    /// Des bouts choisis à la main gagnent ou perdent leur milieu avec la palette.
    fn fit_ends(&mut self) {
        if !self.by_hand {
            return;
        }
        match (self.ramp().diverging, &self.limits[..]) {
            (true, [low, high]) => self.limits.insert(1, low.midpoint(*high)),
            (false, [_, _, _]) => _ = self.limits.remove(1),
            (true, [_, _, _]) | (false, [_, _]) => {}
            _ => self.by_hand = false,
        }
    }

    /// Demande une autre méthode, ou d'autres réglages. Les noms écrits ne diraient plus vrai.
    pub fn replan(&mut self, plan: Plan, spread: &Spread) {
        let before = self.plan;
        self.plan = plan.settled();
        self.by_hand = false;
        if self.plan.method == Method::Manual {
            if before.is_continuous() {
                self.limits = spread.cut(Cut::Equal(self.plan.classes));
            } else {
                resize(&mut self.limits, self.plan.classes, spread);
            }
        }
        self.middle = None;
        self.items.clear();
        self.aside.clear();
        self.follow(self.limits_for(spread), spread);
    }

    /// Prend des limites écrites ou déplacées à la main.
    pub fn set_limits(&mut self, limits: Vec<f64>) {
        let ends = self.plan.is_continuous();
        if !is_rising(&limits) || ends && limits.len() != self.limits.len() {
            return;
        }
        self.limits = limits;
        if ends {
            self.by_hand = true;
        } else {
            self.plan.method = Method::Manual;
            self.plan.classes = self.limits.len() + 1;
            self.aside.clear();
            self.dress();
        }
    }

    /// Écarte ce qui n'a pas de sens, dans un projet retouché.
    pub fn settled(mut self) -> Self {
        self.plan = self.plan.settled();
        self.legend = self.legend.settled();
        if !is_rising(&self.limits) {
            self.limits.clear();
        }
        self.by_hand &= self.plan.is_continuous();
        self.fit_ends();
        let looks = std::mem::take(&mut self.items);
        self.items = looks.into_iter().map(Entry::settled).collect();
        for aside in &mut self.aside {
            let looks = std::mem::take(&mut aside.items);
            aside.items = looks.into_iter().map(Entry::settled).collect();
        }
        self.dress();
        self
    }

    /// Ligne de la légende. `rank` : celui d'une classe. `None` : « Sans valeur ».
    pub fn entry(&mut self, rank: Option<u32>) -> Option<&mut Entry> {
        match rank {
            Some(rank) => self.items.get_mut(rank as usize),
            None => Some(&mut self.legend.empty),
        }
    }

    pub fn show_all(&mut self) {
        let aside = self.aside.iter_mut().flat_map(|aside| &mut aside.items);
        let entries = self.items.iter_mut().chain(aside);
        let entries = entries.chain([&mut self.legend.empty]);
        entries.for_each(|entry| entry.hidden = false);
    }

    /// Ses classes cachées. `None` : aucune.
    pub fn hidden(&self) -> Option<HiddenShades> {
        let hidden: Vec<_> = self.items.iter().map(|entry| entry.hidden).collect();
        let empty = self.legend.empty.hidden;
        (empty || hidden.contains(&true)).then(|| HiddenShades {
            limits: match self.plan.method {
                Method::Continuous => Vec::new(),
                _ => self.limits.clone(),
            },
            hidden,
            empty,
        })
    }

    /// Rang de la teinte de chaque nombre. Après les classes, un dernier pour ceux qui manquent.
    pub fn ranks(&self, values: &[f64]) -> Vec<u32> {
        let empty = match self.plan.is_continuous() {
            true => LEVELS,
            false => self.items.len(),
        } as u32;
        let rank = |value: &f64| match value.is_nan() {
            true => empty,
            false => self.rank(*value),
        };
        values.iter().map(rank).collect()
    }

    /// Rang de la teinte d'un nombre.
    fn rank(&self, value: f64) -> u32 {
        if self.plan.is_continuous() {
            (place(value, &self.limits) * (LEVELS - 1) as f64).round() as u32
        } else {
            class_of(value, &self.limits) as u32
        }
    }

    /// Un aspect par rang, puis celui des entités sans valeur.
    pub fn aspects(&self) -> Vec<Entry> {
        let mut entries: Vec<_> = if self.plan.is_continuous() {
            let places = (0..LEVELS).map(|rank| rank as f64 / (LEVELS - 1) as f64);
            let (ramp, reversed) = (self.ramp(), self.legend.reversed);
            places
                .map(|place| Entry::new(ramp.at(place, reversed)))
                .collect()
        } else {
            self.items.clone()
        };
        entries.push(self.legend.empty.clone());
        entries
    }

    /// Elles demandent la même chose que celles-ci, à leurs limites près si elles se calculent.
    pub fn asks_like(&self, other: &Self) -> bool {
        let fixed = self.plan.method == Method::Manual || self.by_hand;
        self.plan == other.plan
            && self.by_hand == other.by_hand
            && self.ramp().diverging == other.ramp().diverging
            && (!fixed || self.limits == other.limits)
    }

    /// Elles cachent les mêmes classes.
    pub fn hides_like(&self, other: &Self) -> bool {
        let flags = |shades: &Self| {
            let entries = shades.items.iter().chain([&shades.legend.empty]);
            entries.map(|entry| entry.hidden).collect::<Vec<_>>()
        };
        flags(self) == flags(other)
    }

    /// Une valeur a la même teinte dans les deux, à leurs couleurs près.
    pub fn suits(&self, other: &Self) -> bool {
        self.limits == other.limits && self.asks_like(other)
    }
}

/// Endroit d'un nombre dans un dégradé, de 0 à 1.
fn place(value: f64, limits: &[f64]) -> f64 {
    let between = |low: f64, high: f64| {
        if low < high {
            ((value - low) / (high - low)).clamp(0.0, 1.0)
        } else {
            0.5
        }
    };
    match *limits {
        [low, middle, high] if value < middle => between(low, middle.min(high)) / 2.0,
        [_, middle, high] => 0.5 + between(middle, high) / 2.0 * f64::from(middle < high),
        [low, high] => between(low, high),
        _ => 0.5,
    }
}

/// Ajoute des limites au milieu des classes les plus larges, ou retire celles des plus étroites.
pub fn resize(limits: &mut Vec<f64>, classes: usize, spread: &Spread) {
    let Some([min, max]) = spread.range() else {
        return;
    };
    let widths = |limits: &[f64]| -> Vec<[f64; 2]> {
        let starts = [min].into_iter().chain(limits.iter().copied());
        let ends = limits.iter().copied().chain([max]);
        starts.zip(ends).map(|(from, to)| [from, to]).collect()
    };
    let width = |[from, to]: &[f64; 2]| to - from;
    while limits.len() + 1 < classes {
        let widths = widths(limits);
        let widest = (widths.iter().enumerate()).max_by(|a, b| width(a.1).total_cmp(&width(b.1)));
        let Some((rank, [from, to])) = widest else {
            return;
        };
        let middle = from.midpoint(*to);
        if middle <= *from || middle >= *to {
            return;
        }
        limits.insert(rank, middle);
    }
    while limits.len() + 1 > classes {
        let widths = widths(limits);
        let pairs = widths
            .windows(2)
            .map(|pair| width(&pair[0]) + width(&pair[1]));
        let narrowest = pairs.enumerate().min_by(|a, b| a.1.total_cmp(&b.1));
        limits.remove(narrowest.map_or(0, |(rank, _)| rank));
    }
}

/// Classes cachées, et de quoi retrouver leurs entités.
#[derive(Debug, Clone, PartialEq)]
pub struct HiddenClasses {
    pub measure: Measure,
    hidden: HiddenShades,
}

impl HiddenClasses {
    /// Entités qui restent.
    pub fn left(&self, numbers: &[f64]) -> Vec<u32> {
        self.hidden.left(numbers)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HiddenShades {
    limits: Vec<f64>,
    hidden: Vec<bool>,
    empty: bool,
}

impl HiddenShades {
    /// Rang de chaque nombre qui reste.
    pub fn left(&self, numbers: &[f64]) -> Vec<u32> {
        let hidden = |value: f64| {
            let class = self.hidden.get(class_of(value, &self.limits));
            class.copied().unwrap_or_default()
        };
        let features = (0..).zip(numbers);
        features
            .filter(|(_, value)| {
                !if value.is_nan() {
                    self.empty
                } else {
                    hidden(**value)
                }
            })
            .map(|(feature, _)| feature)
            .collect()
    }
}

/// Nombre de chaque entité, et ce qu'il faut pour les classer.
#[derive(Debug)]
pub struct Numbers {
    /// D'où ils viennent.
    attributes: Weak<Attributes>,
    data: Weak<VectorData>,
    crs: u16,
    measure: Measure,
    /// `NaN` : elle n'en a pas.
    pub values: Vec<f64>,
    pub spread: Spread,
    pub histogram: Vec<usize>,
}

impl Numbers {
    fn is_of(&self, facts: Facts) -> bool {
        self.attributes.as_ptr() == Arc::as_ptr(facts.attributes)
            && self.data.as_ptr() == Arc::as_ptr(facts.data)
            && self.crs == facts.crs
    }
}

/// Classe de chaque entité.
#[derive(Debug)]
pub struct Grading {
    /// D'où il vient.
    attributes: Weak<Attributes>,
    crs: u16,
    /// Ce qu'on lui demandait, avec les limites qu'il a trouvées.
    choropleth: Choropleth,
    /// Ou le champ qui n'existe pas, ou plus.
    numbers: Result<Arc<Numbers>, String>,
    /// Après les classes, un dernier rang pour « Sans valeur ».
    of: Arc<Vec<u32>>,
}

/// De quoi dessiner l'histogramme et écrire la légende.
impl Serialize for Grading {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let numbers = self.numbers.as_ref().ok();
        let spread = numbers.map(|numbers| &numbers.spread);
        let all = numbers.map_or(0, |numbers| numbers.values.len());
        GradingBrief {
            found: numbers.is_some(),
            empty: spread.is_some_and(|spread| spread.count() < all),
            range: spread.and_then(Spread::range),
            mean: spread.map(Spread::mean),
            histogram: numbers.map(|numbers| &numbers.histogram[..]),
        }
        .serialize(serializer)
    }
}

/// Même chose pour tout nombre à classer.
#[derive(Serialize)]
pub struct GradingBrief<'a> {
    pub found: bool,
    pub empty: bool,
    pub range: Option<[f64; 2]>,
    pub mean: Option<f64>,
    pub histogram: Option<&'a [usize]>,
}

impl Grading {
    fn new(
        mut choropleth: Choropleth,
        facts: Facts,
        numbers: Result<Arc<Numbers>, String>,
    ) -> Self {
        let mut of = Vec::new();
        if let Ok(numbers) = &numbers {
            let shades = &mut choropleth.shades;
            shades.follow(shades.limits_for(&numbers.spread), &numbers.spread);
            of = shades.ranks(&numbers.values);
        }
        Self {
            attributes: Arc::downgrade(facts.attributes),
            crs: facts.crs,
            choropleth,
            numbers,
            of: Arc::new(of),
        }
    }

    /// Champ qui n'existe pas, ou plus.
    pub fn lost(&self) -> Option<&str> {
        self.numbers.as_ref().err().map(String::as_str)
    }

    /// C'est bien ce que demandent ces réglages, à leurs limites près si elles se calculent.
    fn answers(&self, choropleth: &Choropleth) -> bool {
        let own = &self.choropleth;
        own.measure == choropleth.measure && own.shades.asks_like(&choropleth.shades)
    }

    /// La carte peut le montrer tel quel.
    fn suits(&self, choropleth: &Choropleth) -> bool {
        let own = &self.choropleth;
        let same = own.measure == choropleth.measure;
        same && (self.lost().is_some() || own.shades.suits(&choropleth.shades))
    }

    fn is_of(&self, facts: Facts) -> bool {
        self.attributes.as_ptr() == Arc::as_ptr(facts.attributes) && self.crs == facts.crs
    }
}

impl LayerInfo {
    /// Choroplèthe qu'elle montre, si elle est représentée ainsi.
    pub fn shown_choropleth(&self) -> Option<&Choropleth> {
        let shown = self.choropleth.as_ref();
        shown.filter(|_| self.hue() == Look::Choropleth)
    }

    /// Son classement est celui de ses réglages, d'après ses attributs actuels.
    pub fn is_graded(&self) -> bool {
        let shown = self.shown_choropleth().zip(self.grading.as_ref());
        shown.is_some_and(|(choropleth, grading)| {
            grading.is_of(self.facts()) && grading.suits(choropleth)
        })
    }

    /// Prend ce classement s'il est encore d'actualité, avec les limites qu'il a trouvées.
    pub fn graded_by(&mut self, grading: &Arc<Grading>) {
        let shown = self.hue() == Look::Choropleth && grading.is_of(self.facts());
        let Some(choropleth) = self.choropleth.as_mut().filter(|_| shown) else {
            return;
        };
        if grading.lost().is_none() && !grading.answers(choropleth) {
            return;
        }
        if let Ok(numbers) = &grading.numbers {
            let limits = grading.choropleth.shades.limits.clone();
            choropleth.shades.follow(limits, &numbers.spread);
        }
        self.grading = Some(grading.clone());
    }

    /// Couleurs de ses entités. `None` : son champ n'existe plus.
    pub fn graded(&self) -> Option<Colors> {
        let (choropleth, grading) = self.shown_choropleth().zip(self.grading.as_ref())?;
        let shades = &choropleth.shades;
        let outlines = self.outlines(&shades.legend);
        let known = grading.lost().is_none();
        known.then(|| Colors::new(&grading.of, &shades.aspects(), outlines))
    }
}

impl LayerList {
    /// Déplace des limites, ou les bouts d'un dégradé.
    pub fn set_limits(&mut self, id: u32, limits: Vec<f64>) {
        let rank = self.rank(id);
        if let Some(choropleth) = rank.and_then(|rank| self.layers[rank].choropleth.as_mut()) {
            choropleth.shades.set_limits(limits);
        }
    }
}

impl Columns {
    /// Nombres d'une couche, ou le champ qui manque.
    pub fn numbers(
        &self,
        facts: Facts,
        measure: &Measure,
    ) -> Result<Result<Arc<Numbers>, String>, &'static str> {
        let known = |list: &Vec<Arc<Numbers>>| {
            let mut list = list.iter();
            list.find(|numbers| numbers.is_of(facts) && numbers.measure == *measure)
                .cloned()
        };
        if let Some(found) = known(&self.numbers.lock().unwrap()) {
            return Ok(Ok(found));
        }
        // Le calcul peut être long : les autres couches n'attendent pas.
        let count = facts.data.features;
        let column = |field: &str| self.get(facts.attributes, count, field);
        let Some(field) = column(&measure.field)? else {
            return Ok(Err(measure.field.clone()));
        };
        let mut values = field.numbers();
        let divisors = match &measure.divisor {
            None => None,
            Some(Divisor::Field(field)) => match column(field)? {
                Some(column) => Some(column.numbers()),
                None => return Ok(Err(field.clone())),
            },
            Some(Divisor::Area) => {
                let crs = Crs::from_code(facts.crs).ok_or("content")?;
                Some(guard(|| Ok(areas(facts.data, crs)))?)
            }
        };
        for (value, divisor) in values.iter_mut().zip(divisors.iter().flatten()) {
            *value /= divisor;
        }
        // Une division par zéro ne donne pas un nombre.
        let values: Vec<_> = (values.into_iter())
            .map(|value| if value.is_finite() { value } else { f64::NAN })
            .collect();
        let spread = Spread::new(values.iter().copied());
        let numbers = Arc::new(Numbers {
            attributes: Arc::downgrade(facts.attributes),
            data: Arc::downgrade(facts.data),
            crs: facts.crs,
            measure: measure.clone(),
            values,
            histogram: spread.histogram(BINS),
            spread,
        });
        let mut list = self.numbers.lock().unwrap();
        list.retain(|known| known.attributes.strong_count() > 0 && known.data.strong_count() > 0);
        if list.len() == NUMBERS {
            list.remove(0);
        }
        list.push(numbers.clone());
        Ok(Ok(numbers))
    }

    /// Range les entités d'une couche dans les classes de sa choroplèthe.
    pub fn grading(&self, choropleth: &Choropleth, facts: Facts) -> Result<Grading, &'static str> {
        let numbers = self.numbers(facts, &choropleth.measure)?;
        Ok(Grading::new(choropleth.clone(), facts, numbers))
    }

    /// Choroplèthe d'un autre nombre. La méthode, la palette et le contour restent ceux de la
    /// couche.
    pub fn measured(
        &self,
        layer: &LayerInfo,
        measure: Measure,
    ) -> Result<(Choropleth, Grading), &'static str> {
        let shades = match &layer.choropleth {
            Some(before) => before.shades.renewed(),
            None => {
                let legend = Legend::new(first_ramp(), layer.kind, &layer.style);
                Shades::new(Plan::default(), legend)
            }
        };
        let choropleth = Choropleth { measure, shades };
        self.graded(choropleth, layer)
    }

    /// La choroplèthe d'une couche, avec une autre méthode ou d'autres réglages.
    pub fn planned(
        &self,
        layer: &LayerInfo,
        plan: Plan,
    ) -> Result<(Choropleth, Grading), &'static str> {
        let mut choropleth = layer.choropleth.clone().ok_or("content")?;
        let numbers = self.numbers(layer.facts(), &choropleth.measure)?;
        let numbers = numbers.map_err(|_| "content")?;
        choropleth.shades.replan(plan, &numbers.spread);
        self.graded(choropleth, layer)
    }

    fn graded(
        &self,
        choropleth: Choropleth,
        layer: &LayerInfo,
    ) -> Result<(Choropleth, Grading), &'static str> {
        let grading = self.grading(&choropleth, layer.facts())?;
        match grading.lost() {
            Some(_) => Err("content"),
            None => Ok((grading.choropleth.clone(), grading)),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::filters::features;
    use crate::filters::tests::towns;
    use crate::history::History;
    use crate::joins::tests::{desk, how, settle};
    use crate::legend::{Paint, palettes, rgb};
    use crate::project::Project;

    /// Cinq entités, de surfaces 500, 20, aucune, 7 et 90 : voir `towns`.
    const TOWN: u32 = 0;

    fn measure(field: &str) -> Measure {
        Measure {
            field: field.into(),
            divisor: None,
        }
    }

    fn plan(method: Method, classes: usize) -> Plan {
        Plan {
            method,
            classes,
            half: false,
        }
    }

    fn take(list: &mut LayerList, (choropleth, grading): (Choropleth, Grading)) {
        let layer = &mut list.layers[0];
        (layer.look, layer.choropleth) = (Look::Choropleth, Some(choropleth));
        layer.graded_by(&Arc::new(grading));
        assert!(layer.is_graded());
    }

    fn grade(columns: &Columns, list: &mut LayerList, measure: Measure) {
        let graded = columns.measured(&list.layers[0], measure).unwrap();
        take(list, graded);
    }

    fn replan(columns: &Columns, list: &mut LayerList, plan: Plan) {
        let graded = columns.planned(&list.layers[0], plan).unwrap();
        take(list, graded);
    }

    fn known(list: &LayerList) -> &Shades {
        &list.layers[0].choropleth.as_ref().unwrap().shades
    }

    fn painted(list: &LayerList) -> Vec<[u8; 3]> {
        let Paint::Classes(classes) = list.layers[0].paint() else {
            panic!("chaque entité a sa couleur");
        };
        let ranks = classes.of.iter();
        ranks
            .map(|rank| classes.tints[*rank as usize].fill)
            .collect()
    }

    fn grey() -> [u8; 3] {
        rgb(&palettes().empty)
    }

    fn follow(columns: &Columns, list: &mut LayerList) -> usize {
        settle(columns, list, &mut Vec::new())
    }

    #[test]
    fn it_starts_with_a_gradient() {
        let (columns, mut list) = (Columns::default(), towns());
        grade(&columns, &mut list, measure("surface"));
        let choropleth = known(&list);
        assert_eq!(choropleth.plan, Plan::default());
        assert_eq!(
            (&choropleth.limits[..], choropleth.items.len()),
            (&[7.0, 500.0][..], 0)
        );
        let ocre = ramp("ocre");
        let at = |value: f64| {
            let level = ((value - 7.0) / 493.0 * 255.0).round() / 255.0;
            ocre.at(level, false)
        };
        assert_eq!(
            painted(&list),
            [at(500.0), at(20.0), grey(), at(7.0), at(90.0)]
        );
        assert_eq!(follow(&columns, &mut list), 0, "rien n'attend");

        // Des bouts plus serrés : ce qui dépasse prend la couleur du bout.
        list.set_limits(TOWN, vec![20.0, 90.0]);
        assert_eq!(list.layers[0].paint(), Paint::Awaited);
        assert_eq!(follow(&columns, &mut list), 1);
        let ends = [ocre.at(0.0, false), ocre.at(1.0, false)];
        assert_eq!(painted(&list), [ends[1], ends[0], grey(), ends[0], ends[1]]);
        list.set_palette(TOWN, Look::Choropleth, "ocre".into(), true);
        assert_eq!(painted(&list)[0], ends[0], "inversée");

        // À deux teintes, le milieu est réglable aussi. Il disparaît avec elles.
        list.set_palette(TOWN, Look::Choropleth, "terre-et-ardoise".into(), false);
        follow(&columns, &mut list);
        assert_eq!(known(&list).limits, [20.0, 55.0, 90.0]);
        list.set_limits(TOWN, vec![20.0, 500.0]);
        assert_eq!(known(&list).limits, [20.0, 55.0, 90.0], "il en manque un");
        list.set_limits(TOWN, vec![20.0, 90.0, 500.0]);
        follow(&columns, &mut list);
        assert_eq!(
            painted(&list)[4],
            ramp("terre-et-ardoise").at(128.0 / 255.0, false)
        );
        list.set_palette(TOWN, Look::Choropleth, "ocre".into(), false);
        follow(&columns, &mut list);
        assert_eq!(known(&list).limits, [20.0, 500.0]);

        // Redemander la méthode rend les valeurs extrêmes.
        replan(&columns, &mut list, Plan::default());
        assert_eq!(known(&list).limits, [7.0, 500.0]);
    }

    #[test]
    fn a_gradient_with_two_hues_turns_at_zero_or_at_the_mean() {
        let place = |value| place(value, &[-2.0, 0.0, 10.0]);
        assert_eq!(
            [-5.0, -1.0, 0.0, 5.0, 20.0].map(place),
            [0.0, 0.25, 0.5, 0.75, 1.0]
        );
        let mut choropleth = Shades::new(
            Plan::default(),
            Legend::new("ocre", None, &gisele_core::style::LayerStyle::new([0; 3])),
        );
        choropleth.set_palette("grenat-et-lagon".into(), false);
        let limits = |values: [f64; 3]| choropleth.limits_for(&Spread::new(values.into_iter()));
        assert_eq!(limits([-2.0, 1.0, 10.0]), [-2.0, 0.0, 10.0]);
        assert_eq!(limits([2.0, 3.0, 10.0]), [2.0, 5.0, 10.0]);
        // Une seule valeur ne fait pas une échelle.
        assert_eq!(super::place(4.0, &[4.0, 4.0]), 0.5);
        assert_eq!(super::place(4.0, &[4.0, 4.0, 4.0]), 0.5);
    }

    #[test]
    fn classes_follow_the_method_and_not_the_filters() {
        let (columns, mut list) = (Columns::default(), towns());
        grade(&columns, &mut list, measure("surface"));
        list.set_filter(
            TOWN,
            "surface",
            Some(gisele_io::Rule::Range {
                min: Some(20.0),
                max: None,
                empty: false,
            }),
        );
        follow(&columns, &mut list);
        replan(&columns, &mut list, plan(Method::Equal, 4));
        assert_eq!(
            known(&list).limits,
            [130.25, 253.5, 376.75],
            "d'après toute la couche"
        );
        let ocre = ramp("ocre");
        let [first, last] = [0.0, 1.0].map(|place| ocre.at(place, false));
        assert_eq!(painted(&list), [last, first, grey(), first, first]);
        replan(&columns, &mut list, plan(Method::Quantiles, 2));
        assert_eq!(
            (&known(&list).limits[..], painted(&list)[1]),
            (&[55.0][..], first)
        );
        replan(&columns, &mut list, plan(Method::Jenks, 3));
        assert_eq!(known(&list).limits.len(), 2);
        // Quatre valeurs ne font pas vingt classes.
        replan(&columns, &mut list, plan(Method::Jenks, 400));
        assert_eq!(
            (known(&list).plan.classes, known(&list).items.len()),
            (20, 4)
        );

        // Un nom ne dirait plus vrai avec une autre méthode, mais survit à une limite déplacée.
        replan(&columns, &mut list, plan(Method::Equal, 3));
        let entry = Entry {
            name: Some(" Petites ".into()),
            color: [1, 2, 3],
            ..Entry::new([0; 3])
        };
        list.set_entry(TOWN, Look::Choropleth, Some(0), entry);
        list.set_limits(TOWN, vec![10.0, 100.0]);
        assert_eq!(follow(&columns, &mut list), 1);
        let choropleth = known(&list);
        assert_eq!(choropleth.plan.method, Method::Manual);
        assert_eq!(choropleth.items[0].name.as_deref(), Some("Petites"));
        assert_eq!(painted(&list)[3], [1, 2, 3]);
        for wrong in [vec![100.0, 10.0], vec![10.0, 10.0], vec![f64::NAN]] {
            list.set_limits(TOWN, wrong);
            assert_eq!(known(&list).limits, [10.0, 100.0]);
        }
        replan(&columns, &mut list, plan(Method::Jenks, 3));
        assert!(known(&list).items.iter().all(|entry| entry.name.is_none()));
    }

    #[test]
    fn classes_by_hand_split_and_merge() {
        let (columns, mut list) = (Columns::default(), towns());
        grade(&columns, &mut list, measure("surface"));
        replan(&columns, &mut list, plan(Method::Manual, 2));
        assert_eq!(
            known(&list).limits,
            [253.5],
            "depuis un dégradé, des intervalles égaux"
        );
        list.set_limits(TOWN, vec![100.0]);
        follow(&columns, &mut list);
        replan(&columns, &mut list, plan(Method::Manual, 4));
        assert_eq!(
            known(&list).limits,
            [100.0, 300.0, 400.0],
            "la plus large se coupe"
        );
        list.set_limits(TOWN, vec![20.0, 300.0, 400.0]);
        follow(&columns, &mut list);
        replan(&columns, &mut list, plan(Method::Manual, 3));
        assert_eq!(
            known(&list).limits,
            [20.0, 300.0],
            "les plus étroites se rejoignent"
        );
        // Un autre champ n'a que faire de ces limites.
        grade(
            &columns,
            &mut list,
            Measure {
                field: "surface".into(),
                divisor: Some(Divisor::Area),
            },
        );
        assert_eq!(known(&list).plan.method, Method::Quantiles);
    }

    #[test]
    fn a_number_can_be_divided() {
        let (columns, mut list) = (Columns::default(), towns());
        let by = |divisor| Measure {
            field: "surface".into(),
            divisor: Some(divisor),
        };
        grade(&columns, &mut list, by(Divisor::Field("surface".into())));
        assert_eq!(known(&list).limits, [1.0, 1.0]);
        assert_eq!(painted(&list)[2], grey());
        // Un point n'a pas de surface : aucune entité n'a de nombre.
        grade(&columns, &mut list, by(Divisor::Area));
        assert_eq!(
            (&known(&list).limits[..], painted(&list)),
            (&[][..], vec![grey(); 5])
        );
        let gone = columns.measured(&list.layers[0], by(Divisor::Field("ancien".into())));
        assert_eq!(gone.err(), Some("content"));
        let kept = columns.numbers.lock().unwrap().len();
        assert_eq!(kept, 2);
    }

    #[test]
    fn a_hidden_class_leaves_the_map() {
        let (columns, mut list) = (Columns::default(), towns());
        grade(&columns, &mut list, measure("surface"));
        replan(&columns, &mut list, plan(Method::Manual, 2));
        list.set_limits(TOWN, vec![20.0]);
        follow(&columns, &mut list);
        let hide = |list: &mut LayerList, rank: Option<u32>| {
            let hidden = Entry {
                hidden: true,
                ..Entry::new([9; 3])
            };
            list.set_entry(TOWN, Look::Choropleth, rank, hidden);
            follow(&columns, list);
            features(&list.layers[0].shown).map(<[u32]>::to_vec)
        };
        // Vingt est dans la première : la limite du haut est comprise.
        assert_eq!(hide(&mut list, Some(0)), Some(vec![0, 2, 4]));
        assert_eq!(hide(&mut list, None), Some(vec![0, 4]));
        assert!(list.layers[0].kept.is_none(), "la table les garde");
        // Déplacer la limite change ce qui est caché.
        list.set_limits(TOWN, vec![10.0]);
        follow(&columns, &mut list);
        assert_eq!(features(&list.layers[0].shown), Some(&[0, 1, 4][..]));
        list.set_look(TOWN, Look::Simple);
        follow(&columns, &mut list);
        assert_eq!(features(&list.layers[0].shown), None);
        list.set_look(TOWN, Look::Choropleth);
        list.layers[0].show_all();
        follow(&columns, &mut list);
        assert_eq!(features(&list.layers[0].shown), None);
    }

    #[test]
    fn two_hues_meet_at_the_mean() {
        let (columns, mut list) = (Columns::default(), towns());
        grade(&columns, &mut list, measure("surface"));
        replan(&columns, &mut list, plan(Method::Deviation, 5));
        // Moyenne 154,25, écart-type 202 environ : une classe dessous, deux dessus.
        let limits = &known(&list).limits;
        assert_eq!((limits.len(), limits[0]), (2, 154.25));
        list.set_palette(TOWN, Look::Choropleth, "grenat-et-lagon".into(), false);
        follow(&columns, &mut list);
        let ramp = ramp("grenat-et-lagon");
        let colors: Vec<_> = known(&list).items.iter().map(|entry| entry.color).collect();
        assert_eq!(
            colors,
            [1.0 / 3.0, 2.0 / 3.0, 1.0].map(|place| ramp.at(place, false))
        );
    }

    #[test]
    fn it_is_saved_and_undone() {
        let (columns, mut list) = (Columns::default(), towns());
        let mut history = History::default();
        let before = Project::content(&list);
        history.record(&mut list, None, Instant::now(), |list| {
            grade(&columns, list, measure("surface"));
        });
        assert!(
            !serde_json::to_string(&before)
                .unwrap()
                .contains("choropleth")
        );
        replan(&columns, &mut list, plan(Method::Manual, 3));
        // Un nombre que la lecture ordinaire du JSON arrondirait.
        list.set_limits(TOWN, vec![0.1 + 0.2, 20.000000000000004]);
        follow(&columns, &mut list);
        let written = serde_json::to_string(&Project::new(&list, None, None)).unwrap();
        assert!(written.contains(r#""look":"choropleth""#), "{written}");
        let read: Project = serde_json::from_str(&written).unwrap();
        let mut ids = 0..;
        let (opened, ..) = read.open(std::path::Path::new("/"), || ids.next().unwrap());
        assert_eq!(opened.layers[0].choropleth, list.layers[0].choropleth);

        let then = history.step(true, &list).unwrap();
        list.restore(then);
        assert_eq!(Project::content(&list), before);
        let then = history.step(false, &list).unwrap();
        list.restore(then);
        assert_eq!(known(&list).plan.method, Method::Manual);
        assert!(matches!(list.layers[0].paint(), Paint::Classes(_)));
    }

    #[test]
    fn a_retouched_project_still_opens() {
        let read = |text: &str| serde_json::from_str::<Choropleth>(text).map(Choropleth::settled);
        let choropleth = read(
            r#"{"field":"x","method":"manual","classes":900,"limits":[3,"1.5"],"items":[],"palette":"?","empty":{"color":[1,2,3]}}"#,
        )
        .unwrap();
        let shades = choropleth.shades;
        assert_eq!((shades.plan.classes, shades.limits.len()), (20, 0));
        assert_eq!(shades.items.len(), 1);
        let ends = read(
            r#"{"field":"x","divisor":{"field":"y"},"method":"continuous","classes":5,"by_hand":true,"limits":[1],"items":[],"palette":"ocre","empty":{"color":[1,2,3]}}"#,
        )
        .unwrap();
        assert!(!ends.shades.by_hand);
        assert_eq!(ends.measure.fields().collect::<Vec<_>>(), ["x", "y"]);
    }

    #[test]
    fn a_field_can_come_from_a_table_and_leave_with_it() {
        let (_folder, mut list) = desk();
        let columns = Columns::default();
        list.set_join(TOWN, 7, Some(how(None)));
        follow(&columns, &mut list);
        let by = Measure {
            field: "surface".into(),
            divisor: Some(Divisor::Field("pop".into())),
        };
        grade(&columns, &mut list, by);
        assert_eq!(known(&list).limits, [7.0 / 6.0, 500.0 / 64.0]);
        // Le tableau est filtré : les limites suivent ses nouvelles valeurs.
        list.set_query(7, Some("an = 2010".into()));
        assert!(follow(&columns, &mut list) > 0);
        assert_eq!(known(&list).limits, [90.0 / 66.0, 500.0 / 66.0]);
        list.set_join(TOWN, 7, None);
        list.move_layer(7, None, usize::MAX);
        let layer = &list.layers[0];
        assert_eq!((layer.look, &layer.choropleth), (Look::Simple, &None));

        // Un champ disparu du fichier : la couche reprend sa couleur, et garde ses réglages.
        grade(&columns, &mut list, measure("surface"));
        list.layers[0].choropleth.as_mut().unwrap().measure.field = "ancien".into();
        follow(&columns, &mut list);
        assert_eq!(list.layers[0].paint(), Paint::Plain);
        assert_eq!(known(&list).limits, [7.0, 500.0]);
    }

    /// L'interface lit ces champs par leur nom : ce test fige le contrat.
    #[test]
    fn it_matches_what_the_interface_reads() {
        let (columns, mut list) = (Columns::default(), towns());
        grade(&columns, &mut list, measure("surface"));
        replan(&columns, &mut list, plan(Method::Manual, 2));
        let written = serde_json::to_value(&list.layers[0]).unwrap();
        assert_eq!(written["look"], "choropleth");
        let expected = r##"{"field":"surface","title":null,"method":"manual","classes":2,"byHand":false,"limits":[253.5],"items":[{"color":[248,240,214]},{"color":[78,32,28]}],"palette":"ocre","reversed":false,"empty":{"color":[214,210,200]},"sameOutline":false,"outline":[77,73,67]}"##;
        let expected: serde_json::Value = serde_json::from_str(expected).unwrap();
        assert_eq!(written["choropleth"], expected);
        let grading = &written["grading"];
        assert_eq!(grading["range"].to_string(), "[7.0,500.0]");
        assert_eq!(
            (&grading["found"], &grading["empty"]),
            (&true.into(), &true.into())
        );
        assert_eq!(grading["mean"], 154.25);
        assert_eq!(grading["histogram"].as_array().unwrap().len(), BINS);
        let plan: Plan =
            serde_json::from_str(r#"{"method":"deviation","classes":5,"half":true}"#).unwrap();
        assert!(plan.half);
        let by: Measure = serde_json::from_str(r#"{"field":"a","divisor":"area"}"#).unwrap();
        assert_eq!(by.divisor, Some(Divisor::Area));
    }
}
