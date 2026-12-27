//! Attributs des entités d'une couche. Ceux d'un GeoJSON restent en mémoire ; les autres sont
//! relus dans le fichier au moment où on les demande, pour ne pas ralentir son ouverture.

use ::geojson::JsonObject;
use serde::Serialize;
use serde_json::Value as Json;

use crate::dbf::Dbf;
use crate::geopackage::Rows;
use crate::vector::ReadError;

/// Au-delà, un nombre à virgule ne distingue plus deux entiers voisins : un long numéro
/// d'identification changerait à l'affichage.
const EXACT: u64 = 1 << 53;

/// Champ d'une entité.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Field {
    pub name: String,
    pub value: Value,
}

/// L'interface reçoit la valeur seule, sans son type.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Value {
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

    fn json(value: Json) -> Self {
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
}

impl Attributes {
    /// `feature` : rang de l'entité dans la couche.
    pub fn read(&self, feature: usize) -> Result<Vec<Field>, ReadError> {
        match self {
            Self::None => Ok(Vec::new()),
            Self::Stored(stored) => stored.read(feature),
            Self::Dbf(dbf) => dbf.read(feature),
            Self::Rows(rows) => rows.read(feature),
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
}

impl Stored {
    pub(crate) fn push(&mut self, fields: Option<&JsonObject>) -> Result<(), ReadError> {
        if let Some(fields) = fields.filter(|fields| !fields.is_empty()) {
            serde_json::to_writer(&mut self.bytes, fields).map_err(|_| ReadError::Content)?;
        }
        self.ends.push(self.bytes.len());
        Ok(())
    }

    fn read(&self, feature: usize) -> Result<Vec<Field>, ReadError> {
        let end = *self.ends.get(feature).ok_or(ReadError::Content)?;
        let start = feature.checked_sub(1).map_or(0, |last| self.ends[last]);
        if start == end {
            return Ok(Vec::new());
        }
        let fields: JsonObject =
            serde_json::from_slice(&self.bytes[start..end]).map_err(|_| ReadError::Content)?;
        let field = |(name, value)| Field {
            name,
            value: Value::json(value),
        };
        Ok(fields.into_iter().map(field).collect())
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
    }
}
