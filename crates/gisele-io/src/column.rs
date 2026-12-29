//! Colonne entière d'une couche, de quoi trier, filtrer et compter ses entités. Chaque valeur n'y
//! est écrite qu'une fois : les communes d'un département tiennent en quelques centaines de textes,
//! même pour des centaines de milliers de parcelles.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::OnceLock;

use serde::Serialize;

use crate::attributes::Value;

/// Un nombre écrit avec plus de chiffres ne tiendrait pas dans un nombre à virgule.
const DIGITS: usize = 15;
/// À la place d'un rang : aucun.
pub(crate) const NOWHERE: u32 = u32::MAX;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ColumnValues {
    /// Elle ne contient que des nombres, d'après le fichier.
    pub numeric: bool,
    /// Valeurs différentes, dans l'ordre où elles apparaissent.
    distinct: Vec<Value>,
    /// Pour chaque entité, le rang de sa valeur.
    codes: Vec<u32>,
    /// Voir [`Self::sorted`]. Rangé une seule fois, quand on en a besoin.
    ranks: OnceLock<Vec<u32>>,
}

/// De quoi comparer deux valeurs. Un texte vide est une case vide.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Key<'a> {
    Empty,
    Boolean(bool),
    /// Écriture en mémoire du nombre.
    Number(u64),
    Text(&'a str),
    Binary(usize),
}

impl<'a> Key<'a> {
    pub fn of(value: &'a Value) -> Self {
        match value {
            Value::Empty => Self::Empty,
            Value::Boolean(value) => Self::Boolean(*value),
            // Zéro a deux écritures en mémoire : on n'en garde qu'une.
            Value::Number(value) => Self::Number((value + 0.0).to_bits()),
            Value::Text(text) if text.is_empty() => Self::Empty,
            Value::Text(text) => Self::Text(text),
            Value::Binary { size } => Self::Binary(*size),
        }
    }
}

/// Nombre écrit dans une case. Un entier trop long pour être lu comme tel reste un texte.
pub(crate) fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(value) => Some(*value),
        Value::Text(text) => parsed(text),
        _ => None,
    }
}

/// Texte qui s'écrit comme un nombre.
pub(crate) fn parsed(text: &str) -> Option<f64> {
    text.trim().parse().ok().filter(|v: &f64| v.is_finite())
}

/// Construit une colonne, une entité après l'autre.
#[derive(Default)]
pub(crate) struct Builder {
    texts: HashMap<String, u32>,
    others: HashMap<Key<'static>, u32>,
    codes: Vec<u32>,
}

impl Builder {
    fn next(&self) -> u32 {
        (self.texts.len() + self.others.len()) as u32
    }

    /// Rang d'un texte parmi les valeurs différentes.
    pub fn text(&mut self, text: &str) -> u32 {
        if text.is_empty() {
            return self.other(Key::Empty);
        }
        if let Some(code) = self.texts.get(text) {
            return *code;
        }
        let code = self.next();
        self.texts.insert(text.to_owned(), code);
        code
    }

    fn other(&mut self, key: Key<'static>) -> u32 {
        let next = self.next();
        *self.others.entry(key).or_insert(next)
    }

    /// Rang d'une valeur parmi celles qui diffèrent.
    pub fn code(&mut self, value: &Value) -> u32 {
        match Key::of(value) {
            Key::Text(text) => self.text(text),
            Key::Empty => self.other(Key::Empty),
            Key::Boolean(value) => self.other(Key::Boolean(value)),
            Key::Number(bits) => self.other(Key::Number(bits)),
            Key::Binary(size) => self.other(Key::Binary(size)),
        }
    }

    /// Entité suivante, avec le rang de sa valeur.
    pub fn push(&mut self, code: u32) {
        self.codes.push(code);
    }

    /// `features` : nombre d'entités de la couche. Celles dont le fichier ne dit rien ont une case
    /// vide.
    pub fn finish(mut self, numeric: bool, features: usize) -> ColumnValues {
        if self.codes.len() < features {
            let empty = self.other(Key::Empty);
            self.codes.resize(features, empty);
        }
        self.codes.truncate(features);
        let mut distinct = vec![Value::Empty; self.next() as usize];
        for (text, code) in self.texts {
            distinct[code as usize] = Value::Text(text);
        }
        for (key, code) in self.others {
            distinct[code as usize] = match key {
                Key::Boolean(value) => Value::Boolean(value),
                Key::Number(bits) => Value::Number(f64::from_bits(bits)),
                Key::Binary(size) => Value::Binary { size },
                Key::Empty | Key::Text(_) => Value::Empty,
            };
        }
        ColumnValues {
            numeric,
            distinct,
            codes: self.codes,
            ranks: OnceLock::new(),
        }
    }
}

/// Texte sans majuscules ni accents, pour ranger « Épernay » avec les E et le trouver en écrivant
/// « epernay ».
pub fn fold(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());
    for letter in text.chars().flat_map(char::to_lowercase) {
        match letter {
            'à'..='å' | 'ā' | 'ă' | 'ą' => folded.push('a'),
            'æ' => folded.push_str("ae"),
            'ç' | 'ć' | 'č' => folded.push('c'),
            'è'..='ë' | 'ē' | 'ė' | 'ę' | 'ě' => folded.push('e'),
            'ì'..='ï' | 'ī' | 'į' => folded.push('i'),
            'ł' => folded.push('l'),
            'ñ' | 'ń' | 'ň' => folded.push('n'),
            'ò'..='ö' | 'ø' | 'ō' | 'ő' => folded.push('o'),
            'œ' => folded.push_str("oe"),
            'ś' | 'š' | 'ş' | 'ș' => folded.push('s'),
            'ß' => folded.push_str("ss"),
            'ù'..='ü' | 'ū' | 'ů' | 'ű' => folded.push('u'),
            'ý' | 'ÿ' => folded.push('y'),
            'ź' | 'ż' | 'ž' => folded.push('z'),
            // Accent écrit à part, à la suite de sa lettre.
            '\u{300}'..='\u{36f}' => {}
            // Les deux apostrophes se valent.
            '’' => folded.push('\''),
            other => folded.push(other),
        }
    }
    folded
}

/// Place d'une valeur parmi les autres, de la première à la dernière.
#[derive(PartialEq, PartialOrd)]
enum Place {
    Number(f64),
    Boolean(bool),
    Text(String),
    Binary(usize),
    /// Toujours à la fin.
    Empty,
}

/// Valeur d'une colonne et nombre d'entités qui l'ont.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Counted {
    pub value: Value,
    pub count: usize,
}

/// Ce que contient une colonne, pour proposer un filtre.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ColumnSummary {
    pub numeric: bool,
    /// Entités dont la case est vide.
    pub empty: usize,
    /// Plus petit et plus grand nombre. `None` : elle n'en contient pas.
    pub range: Option<[f64; 2]>,
    /// Valeurs trouvées, dans l'ordre. Aucune pour une colonne de nombres.
    pub values: Vec<Counted>,
    /// D'autres valeurs viennent après celles-là.
    pub more: bool,
}

impl ColumnValues {
    pub fn distinct(&self) -> &[Value] {
        &self.distinct
    }

    /// Rang, parmi les valeurs différentes, de celle d'une entité.
    pub fn code(&self, feature: usize) -> usize {
        self.codes[feature] as usize
    }

    /// Nombre d'entités.
    pub(crate) fn features(&self) -> usize {
        self.codes.len()
    }

    /// Valeurs de ces entités-là, dans cet ordre. `NOWHERE` donne une case vide.
    pub(crate) fn through(&self, features: &[u32]) -> Self {
        let mut distinct = Vec::new();
        let mut places = vec![NOWHERE; self.distinct.len() + 1];
        let codes = features.iter().map(|feature| {
            let value = match *feature {
                NOWHERE => &Value::Empty,
                feature => self.value(feature as usize),
            };
            // Toutes les cases vides n'en font qu'une, au dernier rang.
            let place = match value {
                Value::Empty => &mut places[self.distinct.len()],
                _ => &mut places[self.code(*feature as usize)],
            };
            if *place == NOWHERE {
                *place = distinct.len() as u32;
                distinct.push(value.clone());
            }
            *place
        });
        Self {
            codes: codes.collect(),
            numeric: self.numeric,
            distinct,
            ranks: OnceLock::new(),
        }
    }

    /// Valeur d'une entité.
    pub fn value(&self, feature: usize) -> &Value {
        &self.distinct[self.code(feature)]
    }

    /// Rangs des valeurs différentes, dans l'ordre. Un texte qui n'est fait que de chiffres se
    /// range comme un nombre si toute la colonne est ainsi : 9 passe avant 10.
    fn sorted(&self) -> &[u32] {
        self.ranks.get_or_init(|| self.sort())
    }

    fn sort(&self) -> Vec<u32> {
        let digits = |text: &str| {
            let text = text.trim();
            !text.is_empty() && text.len() <= DIGITS && text.bytes().all(|b| b.is_ascii_digit())
        };
        let whole = self.distinct.iter().all(|value| match value {
            Value::Text(text) => digits(text),
            _ => true,
        });
        let places: Vec<Place> = (self.distinct.iter())
            .map(|value| match value {
                Value::Empty => Place::Empty,
                Value::Boolean(value) => Place::Boolean(*value),
                Value::Number(value) => Place::Number(*value),
                Value::Text(text) => match number(value) {
                    Some(number) if whole || self.numeric => Place::Number(number),
                    None if self.numeric => Place::Empty,
                    _ => Place::Text(fold(text)),
                },
                Value::Binary { size } => Place::Binary(*size),
            })
            .collect();
        let mut ranks: Vec<u32> = (0..self.distinct.len() as u32).collect();
        ranks.sort_unstable_by(|a, b| {
            let [a, b] = [*a as usize, *b as usize];
            let order = places[a].partial_cmp(&places[b]);
            // « Côte » et « cote » : toujours dans le même ordre.
            order.unwrap_or(Ordering::Equal).then_with(|| {
                match (&self.distinct[a], &self.distinct[b]) {
                    (Value::Text(a), Value::Text(b)) => a.cmp(b),
                    _ => a.cmp(&b),
                }
            })
        });
        ranks
    }

    /// Toutes les entités, dans l'ordre de leurs valeurs. Les cases vides restent à la fin, comme ce
    /// qui n'est pas un nombre dans une colonne de nombres. Des valeurs égales gardent l'ordre du
    /// fichier.
    pub fn order(&self, descending: bool) -> Vec<u32> {
        let mut ranks = self.sorted().to_vec();
        if descending {
            let filled = ranks.partition_point(|rank| !self.is_last(*rank));
            ranks[..filled].reverse();
        }
        let mut counts = vec![0; self.distinct.len()];
        for code in &self.codes {
            counts[*code as usize] += 1;
        }
        // Où commence chaque valeur dans la liste.
        let mut places = vec![0; self.distinct.len()];
        let mut next = 0;
        for rank in ranks {
            places[rank as usize] = next;
            next += counts[rank as usize];
        }
        let mut order = vec![0; self.codes.len()];
        for (feature, code) in (0..).zip(&self.codes) {
            let place = &mut places[*code as usize];
            order[*place] = feature;
            *place += 1;
        }
        order
    }

    fn is_last(&self, code: u32) -> bool {
        match &self.distinct[code as usize] {
            Value::Empty => true,
            value => self.numeric && number(value).is_none(),
        }
    }

    /// Contenu de la colonne, pour les entités `kept` ou toutes. `search` : ce que les valeurs
    /// doivent contenir. `page` : celles à donner, parmi les valeurs trouvées.
    pub fn summary(&self, kept: Option<&[u32]>, search: &str, page: Range<usize>) -> ColumnSummary {
        let counts = self.counts(kept);
        let mut summary = ColumnSummary {
            numeric: self.numeric,
            ..ColumnSummary::default()
        };
        for (value, count) in self.distinct.iter().zip(&counts) {
            if *value == Value::Empty {
                summary.empty = *count;
            } else if self.numeric
                && *count > 0
                && let Some(value) = number(value)
            {
                let [min, max] = summary.range.unwrap_or([value; 2]);
                summary.range = Some([min.min(value), max.max(value)]);
            }
        }
        if self.numeric {
            return summary;
        }
        let search = fold(search.trim());
        let wanted = |rank: &u32| {
            counts[*rank as usize] > 0 && found(&self.distinct[*rank as usize], &search)
        };
        let ranks = self.sorted().iter().copied();
        let mut found = ranks.filter(wanted).skip(page.start);
        summary.values = (found.by_ref().take(page.len()))
            .map(|rank| Counted {
                value: self.distinct[rank as usize].clone(),
                count: counts[rank as usize],
            })
            .collect();
        // Une seule suffit à le savoir : chercher parmi toutes les autres serait long.
        summary.more = found.next().is_some();
        summary
    }
}

/// Rang de chaque entité parmi des valeurs choisies : le leur, puis un pour toutes les autres
/// valeurs, puis un pour les cases vides.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ranked {
    pub of: Vec<u32>,
    /// Valeurs différentes qui n'ont pas été choisies.
    pub others: usize,
    /// Des cases sont vides.
    pub empty: bool,
}

impl ColumnValues {
    /// Valeurs les plus fréquentes, de la première à la dernière, parmi les entités `kept` ou
    /// toutes. À égalité, l'ordre habituel. `most` : combien, au plus.
    pub fn frequent(&self, kept: Option<&[u32]>, most: usize) -> Vec<Value> {
        let page = self.rest(&[], kept, "", 0..most).values.into_iter();
        page.map(|counted| counted.value).collect()
    }

    /// Les autres valeurs que celles déjà choisies, les plus fréquentes d'abord. `search` et `page` :
    /// voir [`Self::summary`].
    pub fn rest(
        &self,
        chosen: &[Value],
        kept: Option<&[u32]>,
        search: &str,
        page: Range<usize>,
    ) -> ColumnSummary {
        let counts = self.counts(kept);
        let chosen: HashSet<_> = chosen.iter().map(Key::of).collect();
        let search = fold(search.trim());
        let wanted = |rank: &u32| {
            let value = &self.distinct[*rank as usize];
            let named = !matches!(value, Value::Empty | Value::Binary { .. });
            named
                && counts[*rank as usize] > 0
                && !chosen.contains(&Key::of(value))
                && found(value, &search)
        };
        let mut ranks: Vec<u32> = self.sorted().iter().copied().filter(wanted).collect();
        ranks.sort_by_key(|rank| std::cmp::Reverse(counts[*rank as usize]));
        let more = ranks.len() > page.end;
        let page = ranks.into_iter().skip(page.start).take(page.len());
        ColumnSummary {
            numeric: self.numeric,
            values: page
                .map(|rank| Counted {
                    value: self.distinct[rank as usize].clone(),
                    count: counts[rank as usize],
                })
                .collect(),
            more,
            ..ColumnSummary::default()
        }
    }

    /// Range les entités d'après leur valeur.
    pub fn ranked(&self, values: &[Value]) -> Ranked {
        let places: HashMap<_, _> = values.iter().map(Key::of).zip(0..).collect();
        let mut others = 0;
        let ranks: Vec<u32> = (self.distinct.iter().map(Key::of))
            .map(|key| match (places.get(&key), key) {
                (Some(place), _) => *place,
                (None, Key::Empty) => values.len() as u32 + 1,
                (None, _) => {
                    others += 1;
                    values.len() as u32
                }
            })
            .collect();
        Ranked {
            of: (self.codes.iter())
                .map(|code| ranks[*code as usize])
                .collect(),
            others,
            empty: self
                .distinct
                .iter()
                .any(|value| Key::of(value) == Key::Empty),
        }
    }

    /// Nombre d'entités de chaque valeur, parmi `kept` ou toutes.
    fn counts(&self, kept: Option<&[u32]>) -> Vec<usize> {
        let mut counts = vec![0; self.distinct.len()];
        match kept {
            Some(kept) => (kept.iter()).for_each(|f| counts[self.code(*f as usize)] += 1),
            None => (self.codes.iter()).for_each(|code| counts[*code as usize] += 1),
        }
        counts
    }
}

/// Une valeur contient le texte cherché, déjà passé par [`fold`]. Une case vide ne contient rien.
fn found(value: &Value, search: &str) -> bool {
    match value {
        Value::Empty => false,
        Value::Text(text) => search.is_empty() || fold(text).contains(search),
        Value::Number(number) => number.to_string().contains(search),
        _ => search.is_empty(),
    }
}

/// Les deux listes ont les mêmes valeurs, sans tenir compte de l'ordre.
pub fn same_values(a: &[Value], b: &[Value]) -> bool {
    let [a, b] = [a, b].map(|values| values.iter().map(Key::of).collect::<HashSet<_>>());
    a == b
}

/// Pour chaque valeur, si on la voit pour la première fois. Une case vide ne compte pas.
pub fn firsts<'a>(values: impl IntoIterator<Item = &'a Value>) -> Vec<bool> {
    let mut seen = HashSet::new();
    let keys = values.into_iter().map(Key::of);
    keys.map(|key| key != Key::Empty && seen.insert(key))
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn text(text: &str) -> Value {
        Value::Text(text.into())
    }

    pub fn column(numeric: bool, values: &[Value]) -> ColumnValues {
        let mut builder = Builder::default();
        for value in values {
            let code = builder.code(value);
            builder.push(code);
        }
        builder.finish(numeric, values.len())
    }

    #[test]
    fn each_value_is_kept_once() {
        let values = [
            text("Apt"),
            Value::Empty,
            text("Apt"),
            Value::Number(-0.0),
            text(""),
            Value::Number(0.0),
            Value::Boolean(true),
        ];
        let column = column(false, &values);
        assert_eq!(column.codes, [0, 1, 0, 2, 1, 2, 3]);
        assert_eq!(column.distinct.len(), 4);
        // Une table plus courte que la couche, ou plus longue.
        let mut builder = Builder::default();
        let code = builder.text("Apt");
        builder.push(code);
        let short = builder.finish(false, 3);
        assert_eq!(short.codes, [0, 1, 1]);
        assert_eq!(short.distinct, [text("Apt"), Value::Empty]);
    }

    #[test]
    fn the_most_frequent_values_come_first() {
        let values = ["Eu", "Gap", "", "Gap", "Apt", "Eu", "Gap", "Dax"].map(text);
        let towns = column(false, &values);
        // À égalité, dans l'ordre alphabétique.
        assert_eq!(
            towns.frequent(None, 9),
            ["Gap", "Eu", "Apt", "Dax"].map(text)
        );
        assert_eq!(towns.frequent(None, 2), ["Gap", "Eu"].map(text));
        assert_eq!(
            towns.frequent(Some(&[0, 2, 4, 5]), 9),
            ["Eu", "Apt"].map(text)
        );

        let rest = |chosen: &[&str], search, page| {
            let chosen: Vec<_> = chosen.iter().map(|value| text(value)).collect();
            let rest = towns.rest(&chosen, None, search, page);
            let values = rest.values.into_iter().map(|c| (c.value, c.count));
            (values.collect::<Vec<_>>(), rest.more)
        };
        let one = |value, count| (text(value), count);
        assert_eq!(rest(&["Gap"], "", 0..1), (vec![one("Eu", 2)], true));
        assert_eq!(
            rest(&["Gap"], "", 1..3),
            (vec![one("Apt", 1), one("Dax", 1)], false)
        );
        assert_eq!(
            rest(&[], " AP", 0..9),
            (vec![one("Gap", 3), one("Apt", 1)], false)
        );

        let ranked = towns.ranked(&["Eu", "Lure", "Gap"].map(text));
        assert_eq!(ranked.of, [0, 2, 4, 2, 3, 0, 2, 3]);
        assert_eq!((ranked.others, ranked.empty), (2, true));
        // Une image n'est pas une catégorie.
        let images = column(false, &[Value::Binary { size: 3 }, text("Apt")]);
        assert_eq!(images.frequent(None, 9), [text("Apt")]);
        let ranked = images.ranked(&[text("Apt")]);
        assert_eq!(
            (ranked.of, ranked.others, ranked.empty),
            (vec![1, 0], 1, false)
        );
    }

    #[test]
    fn values_are_compared_as_cells_are() {
        let two = [Value::Number(0.0), text("Apt")];
        assert!(same_values(&two, &[text("Apt"), Value::Number(-0.0)]));
        assert!(!same_values(&two, &two[..1]));
        // Un nombre qui n'en est pas un est égal à lui-même : sinon, on attendrait pour toujours.
        assert!(same_values(
            &[Value::Number(f64::NAN)],
            &[Value::Number(f64::NAN)]
        ));
        let values = [text("Eu"), text(""), text("Apt"), Value::Empty, text("Eu")];
        assert_eq!(firsts(&values), [true, false, true, false, false]);
    }

    #[test]
    fn empty_cells_are_last_both_ways() {
        let numbers = [3.0, 20.0, 3.0, -1.5].map(Value::Number);
        let mut values = numbers.to_vec();
        values.insert(1, Value::Empty);
        let column = column(true, &values);
        assert_eq!(column.order(false), [4, 0, 3, 2, 1]);
        // Deux valeurs égales gardent l'ordre du fichier.
        assert_eq!(column.order(true), [2, 0, 3, 4, 1]);
    }

    /// Un fichier peut écrire n'importe quoi dans une colonne de nombres.
    #[test]
    fn numbers_are_read_even_when_kept_as_texts() {
        let values = [
            text("n. c."),
            text("9223372036854775807"),
            Value::Number(7.0),
            Value::Empty,
            Value::Number(12.0),
        ];
        let numbers = column(true, &values);
        assert_eq!(numbers.order(false), [2, 4, 1, 0, 3]);
        assert_eq!(numbers.order(true), [1, 4, 2, 0, 3]);
        let summary = numbers.summary(None, "", 0..9);
        assert_eq!(summary.range, Some([7.0, 9_223_372_036_854_775_807.0]));
        // Les mêmes dans une colonne de textes : ce sont des textes.
        assert_eq!(column(false, &values).summary(None, "", 0..9).range, None);
    }

    #[test]
    fn texts_are_sorted_as_a_reader_expects() {
        let sorted = |texts: &[&'static str]| {
            let values: Vec<_> = texts.iter().map(|t| text(t)).collect();
            let order = column(false, &values).order(false).into_iter();
            order.map(|f| texts[f as usize]).collect::<Vec<_>>()
        };
        assert_eq!(
            sorted(&[
                "Gap",
                "épernay",
                "Zuydcoote",
                "Eu",
                "Œting",
                "Évreux",
                "Orange"
            ]),
            [
                "épernay",
                "Eu",
                "Évreux",
                "Gap",
                "Œting",
                "Orange",
                "Zuydcoote"
            ]
        );
        // Des numéros écrits dans une colonne de textes.
        assert_eq!(
            sorted(&["10", "9", " 100", "09"]),
            ["09", "9", "10", " 100"]
        );
        // Des codes INSEE : la Corse reste après le Cher.
        assert_eq!(
            sorted(&["21001", "2A004", "18033", "01004"]),
            ["01004", "18033", "21001", "2A004"]
        );
    }

    #[test]
    fn a_summary_says_what_can_be_filtered() {
        let values = ["Bourges", "Épernay", "Bourges", "Eu", "", "Bourg"].map(text);
        let towns = column(false, &values);
        let found = |kept: Option<&[u32]>, search: &str, page: Range<usize>| {
            let summary = towns.summary(kept, search, page);
            let values = summary.values.into_iter();
            let values = values.map(|v| match v.value {
                Value::Text(text) => (text, v.count),
                other => panic!("{other:?}"),
            });
            (values.collect::<Vec<_>>(), summary.empty, summary.more)
        };
        let list = |values: &[(&str, usize)]| {
            let values = values.iter();
            values.map(|(t, n)| (t.to_string(), *n)).collect::<Vec<_>>()
        };
        let all = [("Bourg", 1), ("Bourges", 2), ("Épernay", 1), ("Eu", 1)];
        assert_eq!(found(None, "", 0..9), (list(&all), 1, false));
        assert_eq!(found(None, " EP ", 0..9), (list(&all[2..3]), 1, false));
        // Une page après l'autre, sans rien oublier ni répéter.
        assert_eq!(found(None, "", 0..3), (list(&all[..3]), 1, true));
        assert_eq!(found(None, "", 3..6), (list(&all[3..]), 1, false));
        assert_eq!(found(None, "", 0..4), (list(&all), 1, false));
        assert_eq!(found(None, "", 9..12), (list(&[]), 1, false));
        assert_eq!(found(None, "bourg", 0..1), (list(&all[..1]), 1, true));
        assert_eq!(found(None, "bourg", 1..2), (list(&all[1..2]), 1, false));
        // Ce qu'un autre filtre écarte ne compte pas.
        let kept = [("Bourges", 1), ("Eu", 1)];
        assert_eq!(found(Some(&[2, 3]), "", 0..9), (list(&kept), 0, false));

        let numbers = [Value::Number(12.0), Value::Empty, Value::Number(-3.5)];
        let numbers = column(true, &numbers);
        let summary = numbers.summary(None, "", 0..9);
        assert_eq!((summary.range, summary.empty), (Some([-3.5, 12.0]), 1));
        assert!(summary.values.is_empty());
        assert_eq!(numbers.summary(Some(&[1]), "", 0..9).range, None);
    }

    /// L'interface lit ces champs par leur nom : ce test fige le contrat.
    #[test]
    fn a_summary_matches_what_the_interface_reads() {
        let summary = column(false, &[text("Apt"), Value::Empty]).summary(None, "", 0..9);
        let expected = r#"{"numeric":false,"empty":1,"range":null,"values":[{"value":"Apt","count":1}],"more":false}"#;
        assert_eq!(serde_json::to_string(&summary).unwrap(), expected);
    }
}
