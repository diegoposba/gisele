//! Attributs des entités d'une couche. Ceux d'un GeoJSON restent en mémoire ; les autres sont
//! relus dans le fichier au moment où on les demande, pour ne pas ralentir son ouverture.

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use ::geojson::JsonObject;
use serde::de::{DeserializeSeed, Deserializer, IgnoredAny, MapAccess, Visitor};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use crate::column::{Builder, ColumnValues};
use crate::csv::Csv;
use crate::dbf::Dbf;
use crate::geopackage::Rows;
use crate::join::Joined;
use crate::vector::ReadError;

/// Au-delà, un nombre à virgule ne distingue plus deux entiers voisins : un long numéro
/// d'identification changerait à l'affichage.
pub(crate) const EXACT: u64 = 1 << 53;

/// Champ d'une entité.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Field {
    pub name: String,
    pub value: Value,
}

/// Colonne d'une table d'attributs.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Column {
    pub name: String,
    /// Elle ne contient que des nombres.
    pub numeric: bool,
}

/// Quelques lignes d'une table d'attributs.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Page {
    pub columns: Vec<Column>,
    /// Une valeur par colonne. Une ligne vide : le fichier ne dit rien de cette entité.
    pub rows: Vec<Vec<Value>>,
}

/// L'interface et le projet reçoivent la valeur seule, sans son type.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    #[default]
    Empty,
    Boolean(bool),
    Number(f64),
    Text(String),
    /// Contenu sans écriture lisible, comme une image. `size` : en octets.
    Binary {
        size: usize,
    },
}

impl Value {
    pub(crate) fn integer(value: i64) -> Self {
        if value.unsigned_abs() <= EXACT {
            Self::Number(value as f64)
        } else {
            Self::Text(value.to_string())
        }
    }

    pub(crate) fn json(value: Json) -> Self {
        match value {
            Json::Null => Self::Empty,
            Json::Bool(value) => Self::Boolean(value),
            Json::String(text) => Self::Text(text),
            Json::Number(number) => match (number.as_i64(), number.as_f64()) {
                (Some(integer), _) => Self::integer(integer),
                (None, Some(value)) if value.abs() <= EXACT as f64 => Self::Number(value),
                _ => Self::Text(number.to_string()),
            },
            list => Self::Text(list.to_string()),
        }
    }
}

/// De quoi retrouver les attributs d'une entité.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Attributes {
    /// Le fichier n'en contient pas.
    #[default]
    None,
    Stored(Stored),
    Dbf(Dbf),
    Rows(Rows),
    Csv(Csv),
    /// Avec les colonnes d'un ou plusieurs tableaux.
    Joined(Joined),
}

impl Attributes {
    /// Attributs d'une entité. `feature` : son rang dans la couche.
    pub fn read(&self, feature: usize) -> Result<Vec<Field>, ReadError> {
        match self {
            Self::Stored(stored) => {
                // Dans un GeoJSON, chaque entité a ses propres champs : seuls les siens comptent.
                let fields = stored.read(feature)?.into_iter();
                return Ok(fields.map(|(name, value)| Field { name, value }).collect());
            }
            Self::Joined(joined) => return joined.read(feature),
            _ => {}
        }
        let Page { columns, rows } = self.page(&[feature])?;
        let fields = columns.into_iter().zip(rows.into_iter().flatten());
        Ok(fields
            .map(|(column, value)| Field {
                name: column.name,
                value,
            })
            .collect())
    }

    /// Lignes de plusieurs entités, dans l'ordre demandé.
    pub fn page(&self, features: &[usize]) -> Result<Page, ReadError> {
        match self {
            Self::None => Ok(Page {
                rows: vec![Vec::new(); features.len()],
                ..Page::default()
            }),
            Self::Stored(stored) => stored.page(features),
            Self::Dbf(dbf) => dbf.page(features),
            Self::Rows(rows) => rows.page(features),
            Self::Csv(csv) => csv.page(features),
            Self::Joined(joined) => joined.page(features),
        }
    }

    /// Colonnes de la table.
    pub fn columns(&self) -> Result<Vec<Column>, ReadError> {
        Ok(self.page(&[])?.columns)
    }

    /// Une colonne entière. `features` : nombre d'entités de la couche. `None` : elle n'existe pas.
    pub fn column(&self, name: &str, features: usize) -> Result<Option<ColumnValues>, ReadError> {
        match self {
            Self::None => Ok(None),
            Self::Stored(stored) => stored.column(name, features),
            Self::Dbf(dbf) => dbf.column(name, features),
            Self::Rows(rows) => rows.column(name, features),
            Self::Csv(csv) => csv.column(name, features),
            Self::Joined(joined) => joined.column(name, features),
        }
    }

    /// Attributs d'où vient cette colonne, si la couche a aussi celles d'un tableau : la même
    /// colonne n'est pas relue quand le tableau change.
    pub fn owner(&self, name: &str) -> Option<&Arc<Attributes>> {
        match self {
            Self::Joined(joined) => joined.owner(name),
            _ => None,
        }
    }
}

/// Attributs gardés en mémoire, tels qu'ils s'écrivent dans un GeoJSON : bien plus compact qu'une
/// fois décodés.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stored {
    bytes: Vec<u8>,
    /// Où finit chaque entité.
    ends: Vec<usize>,
    /// Champs rencontrés, par ordre d'apparition, et ce qu'on sait de leur type : rien tant
    /// qu'ils sont vides.
    names: Vec<(String, Option<bool>)>,
    /// Place de chaque champ dans cette liste.
    ranks: HashMap<String, usize>,
}

impl Stored {
    pub(crate) fn push(&mut self, fields: Option<&JsonObject>) -> Result<(), ReadError> {
        if let Some(fields) = fields.filter(|fields| !fields.is_empty()) {
            for (name, value) in fields {
                self.meet(name, value);
            }
            serde_json::to_writer(&mut self.bytes, fields).map_err(|_| ReadError::Content)?;
        }
        self.ends.push(self.bytes.len());
        Ok(())
    }

    /// Retient un champ et son type.
    fn meet(&mut self, name: &str, value: &Json) {
        let rank = self.ranks.get(name).copied().unwrap_or_else(|| {
            self.names.push((name.to_owned(), None));
            self.ranks.insert(name.to_owned(), self.names.len() - 1);
            self.names.len() - 1
        });
        if !value.is_null() {
            let numeric = &mut self.names[rank].1;
            *numeric = Some(numeric.unwrap_or(true) && value.is_number());
        }
    }

    fn page(&self, features: &[usize]) -> Result<Page, ReadError> {
        let names = self.names.iter();
        let row = |feature: &usize| {
            let mut row = vec![Value::Empty; self.names.len()];
            for (name, value) in self.read(*feature)? {
                if let Some(rank) = self.ranks.get(&name) {
                    row[*rank] = value;
                }
            }
            Ok(row)
        };
        Ok(Page {
            columns: names
                .map(|(name, numeric)| Column {
                    name: name.clone(),
                    numeric: *numeric == Some(true),
                })
                .collect(),
            rows: features.iter().map(row).collect::<Result<_, ReadError>>()?,
        })
    }

    fn column(&self, name: &str, features: usize) -> Result<Option<ColumnValues>, ReadError> {
        let Some(rank) = self.ranks.get(name) else {
            return Ok(None);
        };
        let mut builder = Builder::default();
        for feature in 0..self.ends.len() {
            let written = self.written(feature)?;
            let value = if written.is_empty() {
                Value::Empty
            } else {
                let mut content = serde_json::Deserializer::from_slice(written);
                Pick(name)
                    .deserialize(&mut content)
                    .map_err(|_| ReadError::Content)?
            };
            let code = builder.code(&value);
            builder.push(code);
        }
        let numeric = self.names[*rank].1 == Some(true);
        Ok(Some(builder.finish(numeric, features)))
    }

    /// Champs d'une entité, tels qu'ils sont écrits. Rien si elle n'en a pas.
    fn written(&self, feature: usize) -> Result<&[u8], ReadError> {
        let end = *self.ends.get(feature).ok_or(ReadError::Content)?;
        let start = feature.checked_sub(1).map_or(0, |last| self.ends[last]);
        Ok(&self.bytes[start..end])
    }

    fn read(&self, feature: usize) -> Result<Vec<(String, Value)>, ReadError> {
        let written = self.written(feature)?;
        if written.is_empty() {
            return Ok(Vec::new());
        }
        let fields: JsonObject = serde_json::from_slice(written).map_err(|_| ReadError::Content)?;
        let fields = fields.into_iter();
        Ok(fields.map(|(name, v)| (name, Value::json(v))).collect())
    }
}

/// Lit un seul champ d'une entité et passe les autres sans les décoder.
struct Pick<'a>(&'a str);

impl<'de> DeserializeSeed<'de> for Pick<'_> {
    type Value = Value;

    fn deserialize<D: Deserializer<'de>>(self, content: D) -> Result<Value, D::Error> {
        content.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for Pick<'_> {
    type Value = Value;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("les champs d'une entité")
    }

    fn visit_map<M: MapAccess<'de>>(self, mut fields: M) -> Result<Value, M::Error> {
        let mut found = Value::Empty;
        while let Some(name) = fields.next_key::<Cow<str>>()? {
            if name == self.0 {
                found = Value::json(fields.next_value()?);
            } else {
                fields.next_value::<IgnoredAny>()?;
            }
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// L'interface lit ces valeurs selon leur type : ce test fige le contrat.
    #[test]
    fn values_match_what_the_interface_reads() {
        let values = [
            Value::Empty,
            Value::Boolean(true),
            Value::integer(84_003),
            Value::Number(12.5),
            Value::Text("Apt".into()),
            Value::Binary { size: 12 },
            Value::integer(i64::MAX),
        ];
        let expected = r#"[null,true,84003.0,12.5,"Apt",{"size":12},"9223372036854775807"]"#;
        assert_eq!(serde_json::to_string(&values).unwrap(), expected);
        let field = Field {
            name: "nom".into(),
            value: Value::Empty,
        };
        let expected = r#"{"name":"nom","value":null}"#;
        assert_eq!(serde_json::to_string(&field).unwrap(), expected);
        let column = Column {
            name: "nom".into(),
            numeric: false,
        };
        let expected = r#"{"name":"nom","numeric":false}"#;
        assert_eq!(serde_json::to_string(&column).unwrap(), expected);
    }

    /// Dans un GeoJSON, deux entités n'ont pas toujours les mêmes champs.
    #[test]
    fn a_page_gathers_fields_that_differ_between_features() {
        let mut stored = Stored::default();
        let fields = [
            r#"{"nom":"Apt","habitants":null}"#,
            "{}",
            r#"{"habitants":920,"code":"84010","nom":"Buoux"}"#,
            r#"{"code":84011}"#,
        ];
        for fields in fields {
            stored
                .push(serde_json::from_str(fields).ok().as_ref())
                .unwrap();
        }
        let attributes = Attributes::Stored(stored);
        let page = attributes.page(&[2, 0, 1]).unwrap();
        let columns: Vec<_> = (page.columns.iter())
            .map(|column| (column.name.as_str(), column.numeric))
            .collect();
        // Un champ parfois écrit en texte n'est pas une colonne de nombres.
        assert_eq!(
            columns,
            [("nom", false), ("habitants", true), ("code", false)]
        );
        let text = |text: &str| Value::Text(text.into());
        assert_eq!(
            page.rows,
            [
                vec![text("Buoux"), Value::Number(920.0), text("84010")],
                vec![text("Apt"), Value::Empty, Value::Empty],
                vec![Value::Empty; 3],
            ]
        );
        assert_eq!(attributes.page(&[]).unwrap().columns.len(), 3);
        // Une colonne entière dit la même chose que les lignes.
        let rows = attributes.page(&[0, 1, 2, 3]).unwrap().rows;
        for (rank, (name, numeric)) in columns.iter().enumerate() {
            let column = attributes.column(name, 4).unwrap().unwrap();
            assert_eq!(column.numeric, *numeric);
            assert!((0..4).all(|f| *column.value(f) == rows[f][rank]), "{name}");
        }
        assert_eq!(attributes.column("absent", 4), Ok(None));
        assert_eq!(Attributes::None.column("nom", 4), Ok(None));
        // La fiche, elle, ne montre que les champs de l'entité.
        assert_eq!(attributes.read(3).unwrap().len(), 1);
        assert_eq!(attributes.page(&[4]), Err(ReadError::Content));
        assert_eq!(
            Attributes::None.page(&[0, 1]).unwrap().rows,
            [Vec::new(), Vec::new()]
        );
    }
}
