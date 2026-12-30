//! Jointure : les colonnes d'un tableau s'ajoutent aux attributs d'une couche. Rien n'est recopié :
//! chaque entité retient seulement sa ligne dans le tableau.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::attributes::{Attributes, Column, Field, Page, Value};
use crate::column::{ColumnValues, NOWHERE, fold};
use crate::vector::ReadError;

/// Entités ou lignes tirées de chaque côté pour deviner les champs qui se correspondent.
const SAMPLE: usize = 1000;
/// Lignes parmi lesquelles on les cherche : des morceaux à la suite, répartis dans tout le fichier.
const PIECE: usize = 1000;
const PIECES: usize = 30;
/// Ressemblance en dessous de laquelle rien n'est proposé : quelques valeurs communes au hasard.
const LEAST: f64 = 0.25;

/// Écriture d'une valeur, pour la comparer à une autre : sans majuscules ni espaces autour. Un
/// nombre vaut le texte qui l'écrit. `None` : une case vide ne se relie à rien.
fn written(value: &Value) -> Option<Cow<'_, str>> {
    let text = match value {
        Value::Empty | Value::Binary { .. } => return None,
        Value::Boolean(value) => return Some(value.to_string().into()),
        Value::Number(value) => return Some(value.to_string().into()),
        Value::Text(text) => text.trim(),
    };
    let lower = text
        .bytes()
        .all(|byte| byte.is_ascii() && !byte.is_ascii_uppercase());
    match text {
        "" => None,
        text if lower => Some(text.into()),
        text => Some(text.to_lowercase().into()),
    }
}

/// Ce que donne le rapprochement d'un champ d'une couche et d'un champ d'un tableau.
#[derive(Debug, Clone, PartialEq)]
pub struct Relation {
    /// Pour chaque entité, sa ligne dans le tableau, ou `NOWHERE`.
    rows: Vec<u32>,
    /// Entités qui ont une ligne.
    pub linked: usize,
    /// Entités dont le champ est vide.
    pub empty: usize,
    /// Entités qui ont plusieurs lignes. La première compte.
    pub repeated: usize,
    /// Valeurs qui ne sont pas dans le tableau, dans l'ordre de la couche.
    pub alone: Vec<Value>,
}

impl Relation {
    /// `kept` : lignes du tableau à considérer, par ordre croissant. `None` : toutes.
    pub fn new(field: &ColumnValues, key: &ColumnValues, kept: Option<&[u32]>) -> Self {
        // Des écritures différentes d'une même valeur n'en font qu'une.
        let mut places = HashMap::new();
        let place_of: Vec<Option<usize>> = (key.distinct().iter())
            .map(|value| {
                let next = places.len();
                Some(*places.entry(written(value)?).or_insert(next))
            })
            .collect();
        // Première ligne de chaque valeur, et s'il y en a d'autres.
        let mut lines = vec![(NOWHERE, false); places.len()];
        let mut meet = |row: u32| {
            if let Some(place) = place_of[key.code(row as usize)] {
                match &mut lines[place] {
                    (first, _) if *first == NOWHERE => *first = row,
                    (_, others) => *others = true,
                }
            }
        };
        match kept {
            Some(kept) => kept.iter().copied().for_each(&mut meet),
            None => (0..key.features() as u32).for_each(&mut meet),
        }
        let mut alone = Vec::new();
        let targets: Vec<Option<(u32, bool)>> = (field.distinct().iter())
            .map(|value| {
                let text = written(value)?;
                let line = places.get(&text).map(|place| lines[*place]);
                let line = line.unwrap_or((NOWHERE, false));
                if line.0 == NOWHERE {
                    alone.push(value.clone());
                }
                Some(line)
            })
            .collect();
        let (mut linked, mut empty, mut repeated) = (0, 0, 0);
        let rows = (0..field.features()).map(|feature| {
            let Some((row, others)) = targets[field.code(feature)] else {
                empty += 1;
                return NOWHERE;
            };
            linked += usize::from(row != NOWHERE);
            repeated += usize::from(others);
            row
        });
        Self {
            rows: rows.collect(),
            linked,
            empty,
            repeated,
            alone,
        }
    }
}

/// Colonne d'un tableau, ajoutée à une couche.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Added {
    /// Son nom dans le tableau.
    pub source: String,
    /// Son nom dans la couche.
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
struct Link {
    table: Arc<Attributes>,
    /// Nombre de lignes du tableau.
    lines: usize,
    /// Voir [`Relation::rows`].
    rows: Vec<u32>,
    columns: Vec<Added>,
}

/// Attributs d'une couche, suivis de ceux des tableaux qui lui sont reliés.
#[derive(Debug, Clone, PartialEq)]
pub struct Joined {
    own: Arc<Attributes>,
    links: Vec<Link>,
}

impl Joined {
    pub fn new(own: Arc<Attributes>) -> Self {
        Self {
            own,
            links: Vec::new(),
        }
    }

    /// Ajoute les colonnes d'un tableau, qui a ce nombre de lignes. `chosen` : celles que l'on
    /// veut. `None` : toutes, sauf `key`, qui répète le champ de la couche. Une colonne garde son
    /// nom, précédé de `prefix` si la couche en a déjà une du même nom.
    pub fn add(
        &mut self,
        table: &Arc<Attributes>,
        lines: usize,
        relation: Relation,
        key: &str,
        chosen: Option<&[String]>,
        prefix: &str,
    ) -> Result<Vec<Added>, ReadError> {
        let known = self.page(&[])?.columns.into_iter();
        let mut taken: HashSet<String> = known.map(|c| c.name.to_lowercase()).collect();
        let mut columns = Vec::new();
        for Column { name: source, .. } in table.columns()? {
            if !chosen.map_or(source != key, |chosen| chosen.contains(&source)) {
                continue;
            }
            let mut name = source.clone();
            let mut twin = 1;
            while !taken.insert(name.to_lowercase()) {
                name = match twin {
                    1 => format!("{prefix}_{source}"),
                    twin => format!("{prefix}_{source}_{twin}"),
                };
                twin += 1;
            }
            columns.push(Added { source, name });
        }
        self.links.push(Link {
            table: table.clone(),
            lines,
            rows: relation.rows,
            columns: columns.clone(),
        });
        Ok(columns)
    }

    /// Ligne et colonne d'où vient une colonne ajoutée. `None` : elle est de la couche.
    fn origin(&self, name: &str) -> Option<(&Link, &str)> {
        self.links.iter().find_map(|link| {
            let column = link.columns.iter().find(|column| column.name == name)?;
            Some((link, column.source.as_str()))
        })
    }

    /// Attributs de la couche seule, si cette colonne y est.
    pub(crate) fn owner(&self, name: &str) -> Option<&Arc<Attributes>> {
        self.origin(name).is_none().then_some(&self.own)
    }

    pub(crate) fn read(&self, feature: usize) -> Result<Vec<Field>, ReadError> {
        let mut fields = self.own.read(feature)?;
        for link in &self.links {
            let (columns, rows) = link.page(&[feature])?;
            let added = columns.into_iter().zip(rows.into_iter().flatten());
            fields.extend(added.map(|(column, value)| Field {
                name: column.name,
                value,
            }));
        }
        Ok(fields)
    }

    pub(crate) fn page(&self, features: &[usize]) -> Result<Page, ReadError> {
        let mut page = self.own.page(features)?;
        for row in &mut page.rows {
            // Le fichier ne dit rien de cette entité : le tableau, peut-être.
            row.resize(page.columns.len(), Value::Empty);
        }
        for link in &self.links {
            let (columns, rows) = link.page(features)?;
            page.columns.extend(columns);
            for (row, added) in page.rows.iter_mut().zip(rows) {
                row.extend(added);
            }
        }
        Ok(page)
    }

    pub(crate) fn column(
        &self,
        name: &str,
        features: usize,
    ) -> Result<Option<ColumnValues>, ReadError> {
        match self.origin(name) {
            Some((link, source)) => {
                let values = link.table.column(source, link.lines)?;
                Ok(values.map(|values| values.through(&link.rows)))
            }
            None => self.own.column(name, features),
        }
    }
}

impl Link {
    /// Ses colonnes, et leurs valeurs pour des entités. Une entité sans ligne n'a que des vides.
    fn page(&self, features: &[usize]) -> Result<(Vec<Column>, Vec<Vec<Value>>), ReadError> {
        let row = |feature: &usize| self.rows.get(*feature).copied().ok_or(ReadError::Content);
        let rows: Vec<u32> = features.iter().map(row).collect::<Result<_, _>>()?;
        let found = rows.iter().filter(|row| **row != NOWHERE);
        let found: Vec<usize> = found.map(|row| *row as usize).collect();
        let table = self.table.page(&found)?;
        let ranks: Vec<Option<usize>> = (self.columns.iter())
            .map(|added| table.columns.iter().position(|c| c.name == added.source))
            .collect();
        let columns = self.columns.iter().zip(&ranks).map(|(added, rank)| Column {
            name: added.name.clone(),
            numeric: rank.is_some_and(|rank| table.columns[rank].numeric),
        });
        let mut lines = table.rows.into_iter();
        let rows = rows.into_iter().map(|row| {
            let mut line = match row {
                NOWHERE => Vec::new(),
                _ => lines.next().unwrap_or_default(),
            };
            let value = |rank: &Option<usize>| {
                let value = rank.and_then(|rank| line.get_mut(rank));
                value.map_or(Value::Empty, std::mem::take)
            };
            ranks.iter().map(value).collect()
        });
        Ok((columns.collect(), rows.collect()))
    }
}

/// Rangs répartis d'un bout à l'autre, au plus `most`.
fn spread(count: usize, most: usize) -> impl Iterator<Item = usize> {
    let taken = count.min(most);
    (0..taken).map(move |rank| rank * count / taken)
}

/// Quelques valeurs de chaque colonne, chacune une seule fois.
struct Sample {
    columns: Vec<Column>,
    values: Vec<HashSet<String>>,
    /// Part de valeurs différentes : 1 pour un identifiant, presque 0 pour un nom de région.
    variety: Vec<f64>,
    /// Part de cases remplies.
    filled: Vec<f64>,
}

impl Sample {
    fn take(attributes: &Attributes, count: usize) -> Result<Self, ReadError> {
        let ranks: Vec<usize> = spread(count, SAMPLE).collect();
        let Page { columns, rows } = attributes.page(&ranks)?;
        let mut values = vec![HashSet::new(); columns.len()];
        let mut filled = vec![0; columns.len()];
        for row in &rows {
            for (rank, value) in row.iter().enumerate() {
                if let Some(text) = written(value) {
                    values[rank].insert(text.into_owned());
                    filled[rank] += 1;
                }
            }
        }
        let share = |part: usize, whole: usize| part as f64 / whole.max(1) as f64;
        let variety = values.iter().zip(&filled);
        Ok(Self {
            columns,
            variety: variety.map(|(v, filled)| share(v.len(), *filled)).collect(),
            filled: filled.iter().map(|n| share(*n, rows.len())).collect(),
            values,
        })
    }

    /// Pour chacune de ses colonnes, puis chaque colonne d'en face : part de ses cases dont la
    /// valeur s'y trouve.
    fn found(
        &self,
        other: &Attributes,
        width: usize,
        count: usize,
    ) -> Result<Vec<Vec<f64>>, ReadError> {
        // Chaque valeur, les colonnes qui l'ont ici, et celles où elle est en face.
        let mut met: HashMap<&str, (Vec<usize>, Vec<bool>)> = HashMap::new();
        for (rank, values) in self.values.iter().enumerate() {
            for value in values {
                let known = met.entry(value).or_insert((Vec::new(), vec![false; width]));
                known.0.push(rank);
            }
        }
        let whole = count <= PIECE * PIECES;
        // Un identifiant ne se trouve que dans la partie lue : le reste doit lui ressembler.
        let part = if whole {
            1.0
        } else {
            (PIECE * PIECES) as f64 / count as f64
        };
        let starts = spread(
            count.div_ceil(PIECE),
            if whole { usize::MAX } else { PIECES },
        );
        for start in starts {
            let start = start * PIECE;
            let ranks: Vec<usize> = (start..count.min(start + PIECE)).collect();
            for row in other.page(&ranks)?.rows {
                for (rank, value) in row.iter().enumerate().take(width) {
                    if let Some((_, there)) = written(value).and_then(|text| met.get_mut(&*text)) {
                        there[rank] = true;
                    }
                }
            }
        }
        let mut found = vec![vec![0.0; width]; self.values.len()];
        for (here, there) in met.into_values() {
            for rank in here {
                let share = 1.0 / self.values[rank].len() as f64;
                let there = there.iter().enumerate().filter(|(_, there)| **there);
                there.for_each(|(other, _)| found[rank][other] += share);
            }
        }
        for (shares, filled) in found.iter_mut().zip(&self.filled) {
            for share in shares {
                *share = (*share / part).min(1.0) * filled;
            }
        }
        Ok(found)
    }
}

/// Les deux champs qui se correspondent le mieux, d'une couche et d'un tableau : ceux dont les
/// valeurs se retrouvent d'un côté à l'autre. `None` : aucun ne ressemble à un autre.
pub fn suggest(
    layer: (&Attributes, usize),
    table: (&Attributes, usize),
) -> Result<Option<(String, String)>, ReadError> {
    let (here, there) = (
        Sample::take(layer.0, layer.1)?,
        Sample::take(table.0, table.1)?,
    );
    // Des deux côtés, et le meilleur compte surtout : la couche ou le tableau peut ne couvrir
    // qu'une partie de l'autre.
    let forth = here.found(table.0, there.columns.len(), table.1)?;
    let back = there.found(layer.0, here.columns.len(), layer.1)?;
    let mut best: Option<(f64, usize, usize)> = None;
    for (field, column) in here.columns.iter().enumerate() {
        for (key, other) in there.columns.iter().enumerate() {
            let (forth, back) = (forth[field][key], back[key][field]);
            let shared = 0.8 * forth.max(back) + 0.2 * forth.min(back);
            // Une même région partout se retrouve toujours en face : elle ne distingue rien.
            let variety = here.variety[field].max(there.variety[key]);
            // Deux numérotations de 1 à 100 se ressemblent sans avoir de rapport.
            let numbers = column.numeric && other.numeric;
            let named = fold(&column.name) == fold(&other.name);
            let score = shared
                * (0.2 + 0.8 * variety)
                * if numbers { 0.7 } else { 1.0 }
                * if named { 1.3 } else { 1.0 };
            if score > best.map_or(LEAST, |(score, ..)| score) {
                best = Some((score, field, key));
            }
        }
    }
    let name = |columns: &[Column], rank: usize| columns[rank].name.clone();
    Ok(best.map(|(_, field, key)| (name(&here.columns, field), name(&there.columns, key))))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use tempfile::TempDir;

    use super::*;
    use crate::column::tests::{column, text};
    use crate::vector::{Contents, Dataset, read_file};

    fn open(folder: &TempDir, name: &str, content: &str) -> Dataset {
        let path = folder.path().join(Path::new(name));
        fs::write(&path, content).unwrap();
        let Contents::Layer(dataset) = read_file(&path).unwrap() else {
            panic!("une seule couche");
        };
        dataset
    }

    fn geojson(features: &[&str]) -> String {
        let features: Vec<String> = (features.iter())
            .map(|fields| {
                format!(
                    r#"{{"type":"Feature","properties":{fields},"geometry":{{"type":"Point","coordinates":[2.0,47.0]}}}}"#
                )
            })
            .collect();
        let features = features.join(",");
        format!(r#"{{"type":"FeatureCollection","features":[{features}]}}"#)
    }

    #[test]
    fn values_meet_whatever_their_case_and_type() {
        let field = [
            text("Bourges"),
            text(" APT "),
            text("Évreux"),
            text("Evreux"),
            Value::Empty,
            text("  "),
            text("Bourges"),
            Value::Number(1004.0),
            text("01004"),
        ];
        let key = [
            text("apt"),
            text("BOURGES"),
            text("évreux"),
            text("bourges "),
            text("1004"),
            Value::Empty,
        ];
        let (field, key) = (column(false, &field), column(false, &key));
        let all = Relation::new(&field, &key, None);
        let none = NOWHERE;
        // Les accents comptent, les zéros aussi : rien n'est deviné.
        assert_eq!(all.rows, [1, 0, 2, none, none, none, 1, 4, none]);
        assert_eq!((all.linked, all.empty, all.repeated), (5, 2, 2));
        assert_eq!(all.alone, [text("Evreux"), text("01004")]);
        // Un tableau filtré ne donne que les lignes qu'il garde.
        let some = Relation::new(&field, &key, Some(&[0, 3]));
        assert_eq!(some.rows[..3], [3, 0, none]);
        assert_eq!((some.linked, some.repeated), (3, 0));
        assert_eq!(some.alone.len(), 4);
        let nothing = Relation::new(&field, &key, Some(&[]));
        assert_eq!((nothing.linked, nothing.empty), (0, 2));
    }

    #[test]
    fn added_columns_read_like_the_others() {
        let folder = tempfile::tempdir().unwrap();
        let layer = open(
            &folder,
            "communes.geojson",
            &geojson(&[
                r#"{"insee":"18033","Nom":"Bourges"}"#,
                r#"{"insee":"84003","Nom":"Apt"}"#,
                "{}",
                r#"{"insee":"18033","Nom":"Bourges (sud)"}"#,
            ]),
        );
        let table = open(
            &folder,
            "population.csv",
            "code;nom;habitants;taux\n84003;APT;11000;1,5\n18033;BOURGES;64000;\n",
        );
        let column = |dataset: &Dataset, name: &str| {
            let count = dataset.data.features;
            dataset.attributes.column(name, count).unwrap().unwrap()
        };
        let relation = Relation::new(&column(&layer, "insee"), &column(&table, "code"), None);
        assert_eq!((relation.linked, relation.empty), (3, 1));
        let mut joined = Joined::new(layer.attributes.clone());
        let lines = table.data.features;
        let mut add = |chosen: Option<&[String]>| {
            let (table, relation) = (&table.attributes, relation.clone());
            let added = joined.add(table, lines, relation, "code", chosen, "population");
            let names = added.unwrap().into_iter().map(|added| added.name);
            names.collect::<Vec<_>>()
        };
        assert_eq!(add(None), ["population_nom", "habitants", "taux"]);
        // Le même tableau une seconde fois : aucun nom ne revient.
        assert_eq!(
            add(Some(&["nom".into(), "code".into()])),
            ["code", "population_nom_2"]
        );

        let attributes = Attributes::Joined(joined);
        let page = attributes.page(&[1, 2, 0]).unwrap();
        let numeric: Vec<_> = page.columns.iter().map(|c| c.numeric).collect();
        assert_eq!(numeric, [false, false, false, true, true, true, false]);
        assert_eq!(
            page.rows[0][2..5],
            [text("APT"), Value::Number(11000.0), Value::Number(1.5)]
        );
        assert_eq!(page.rows[1], vec![Value::Empty; 7]);
        assert_eq!(page.rows[2][3..5], [Value::Number(64000.0), Value::Empty]);
        // Une colonne entière et la fiche disent la même chose.
        let rows = attributes.page(&[0, 1, 2, 3]).unwrap().rows;
        for (rank, known) in page.columns.iter().enumerate() {
            let values = attributes.column(&known.name, 4).unwrap().unwrap();
            assert_eq!(values.numeric, known.numeric);
            assert!((0..4).all(|feature| *values.value(feature) == rows[feature][rank]));
        }
        assert_eq!(attributes.column("absente", 4), Ok(None));
        let card = attributes.read(3).unwrap();
        assert_eq!((card.len(), &card[2].value), (7, &text("BOURGES")));
        assert_eq!(attributes.page(&[4]), Err(ReadError::Content));
    }

    #[test]
    fn the_likeliest_fields_are_suggested() {
        let folder = tempfile::tempdir().unwrap();
        // Un numéro d'ordre et une région, présents des deux côtés, ne relient rien d'utile.
        let towns = |ranks: std::ops::Range<usize>| {
            let rows = ranks.map(|rank| {
                format!(
                    r#"{{"id":{},"region":"Centre","insee":"18{rank:03}","nom":"Commune {rank}"}}"#,
                    rank + 1
                )
            });
            let rows: Vec<String> = rows.collect();
            geojson(&rows.iter().map(String::as_str).collect::<Vec<_>>())
        };
        let layer = open(&folder, "communes.geojson", &towns(0..80));
        let suggested = |layer: &Dataset, content: &str| {
            let table = open(&folder, "tableau.csv", content);
            suggest(
                (&layer.attributes, layer.data.features),
                (&table.attributes, table.data.features),
            )
            .unwrap()
        };
        let table = |ranks: std::ops::Range<usize>, times: usize| {
            let rows = ranks.enumerate().flat_map(|(place, rank)| {
                let row = format!("{};Centre;18{rank:03};{}\n", place + 1, rank * 7);
                std::iter::repeat_n(row, times)
            });
            format!("rang;region;code;valeur\n{}", rows.collect::<String>())
        };
        let expected = Some(("insee".to_owned(), "code".to_owned()));
        assert_eq!(suggested(&layer, &table(0..80, 1)), expected);
        // Plusieurs lignes par commune, ou un tableau qui en couvre bien plus.
        assert_eq!(suggested(&layer, &table(0..80, 40)), expected);
        assert_eq!(suggested(&layer, &table(0..999, 1)), expected);
        // À valeurs égales, le même nom l'emporte.
        let twins = "autre;NOM\nCommune 1;Commune 1\nCommune 2;Commune 2\n";
        let expected = Some(("nom".to_owned(), "NOM".to_owned()));
        assert_eq!(suggested(&layer, twins), expected);
        assert_eq!(suggested(&layer, "a;b\nx;y\n"), None);
        // Une valeur commune par hasard, le 7, ne suffit pas.
        assert_eq!(suggested(&layer, "ville;taux\nx;7\ny;1.5\nz;0.2\n"), None);
        // Un champ souvent vide relie moins d'entités.
        let name = |rank: usize| match rank {
            0..40 => String::new(),
            rank => format!("Commune {rank}"),
        };
        let rows = (0..80).map(|rank| format!("18{rank:03};{}\n", name(rank)));
        let holed = format!("code;nom\n{}", rows.collect::<String>());
        let expected = Some(("insee".to_owned(), "code".to_owned()));
        assert_eq!(suggested(&layer, &holed), expected);
        // Le tableau ne parle que d'une petite partie de la couche.
        let country = open(&folder, "pays.geojson", &towns(0..999));
        let expected = Some(("insee".to_owned(), "code".to_owned()));
        assert_eq!(suggested(&country, &table(500..510, 1)), expected);
    }

    #[test]
    fn an_identifier_is_found_in_a_part_of_a_large_table() {
        let folder = tempfile::tempdir().unwrap();
        let count = 4 * PIECE * PIECES;
        let rows = (0..count).map(|rank| format!("P{rank:06};{}\n", rank % 700));
        let content = format!("id;numero\n{}", rows.collect::<String>());
        let table = open(&folder, "parcelles.csv", &content);
        let whole = (&*table.attributes, count);
        let expected = Some(("id".to_owned(), "id".to_owned()));
        assert_eq!(suggest(whole, whole).unwrap(), expected);
    }
}
