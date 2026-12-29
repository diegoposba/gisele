//! Filtres d'une couche : une condition par colonne. Une entité reste si elle les remplit toutes.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::attributes::Value;
use crate::column::{ColumnValues, Key, number};

/// Condition sur une colonne. Le projet l'enregistre telle quelle : ses noms ne doivent pas changer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Filter {
    pub column: String,
    #[serde(flatten)]
    pub rule: Rule,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Rule {
    /// Valeurs choisies, à garder ou à écarter. Une case vide en est une.
    Values { values: Vec<Value>, exclude: bool },
    /// Nombres entre deux bornes, comprises. `empty` : garder aussi les cases vides.
    Range {
        min: Option<f64>,
        max: Option<f64>,
        empty: bool,
    },
}

impl Rule {
    /// Elle garde tout.
    pub fn is_idle(&self) -> bool {
        match self {
            Self::Values { values, .. } => values.is_empty(),
            Self::Range { min, max, empty } => min.is_none() && max.is_none() && *empty,
        }
    }

    /// Pour chaque valeur différente d'une colonne, si elle est gardée.
    fn choice(&self, column: &ColumnValues) -> Vec<bool> {
        let distinct = column.distinct().iter();
        match self {
            Self::Values { values, exclude } => {
                let chosen: HashSet<_> = values.iter().map(Key::of).collect();
                distinct
                    .map(|value| chosen.contains(&Key::of(value)) != *exclude)
                    .collect()
            }
            Self::Range { min, max, empty } => {
                let within = |value: f64| {
                    min.is_none_or(|min| value >= min) && max.is_none_or(|max| value <= max)
                };
                let unlimited = min.is_none() && max.is_none();
                distinct
                    .map(|value| match value {
                        Value::Empty => *empty,
                        // Sans limite, ce qui n'est pas un nombre reste aussi.
                        value => number(value).map_or(unlimited, within),
                    })
                    .collect()
            }
        }
    }
}

/// Rangs des entités qui remplissent toutes les conditions, par ordre croissant. `features` : leur
/// nombre avant le tri.
pub fn keep<'a>(
    conditions: impl IntoIterator<Item = (&'a Rule, &'a ColumnValues)>,
    features: usize,
) -> Vec<u32> {
    let conditions = conditions.into_iter();
    let conditions: Vec<_> = conditions
        .map(|(rule, column)| (rule.choice(column), column))
        .collect();
    let kept = |feature: &u32| {
        let mut conditions = conditions.iter();
        conditions.all(|(choice, column)| choice[column.code(*feature as usize)])
    };
    (0..features as u32).filter(kept).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::column::tests::{column, text};

    fn values(values: &[Value], exclude: bool) -> Rule {
        Rule::Values {
            values: values.to_vec(),
            exclude,
        }
    }

    fn range(min: Option<f64>, max: Option<f64>, empty: bool) -> Rule {
        Rule::Range { min, max, empty }
    }

    #[test]
    fn conditions_add_up() {
        let towns = ["Bourges", "Apt", "", "Bourges"].map(text);
        let towns = column(false, &towns);
        let long = Value::Text("9223372036854775807".into());
        let areas = [
            Value::Number(500.0),
            Value::Number(20.0),
            Value::Empty,
            long,
        ];
        let areas = column(true, &areas);
        let town = |rule: &Rule| keep([(rule, &towns)], 4);
        let area = |rule: &Rule| keep([(rule, &areas)], 4);
        let bourges = values(&[text("Bourges")], false);
        assert_eq!(town(&bourges), [0, 3]);
        assert_eq!(town(&values(&[text("Bourges")], true)), [1, 2]);
        assert_eq!(town(&values(&[Value::Empty], false)), [2]);
        assert_eq!(town(&values(&[Value::Empty, text("Apt")], true)), [0, 3]);
        // Bornes comprises.
        let some = range(Some(20.0), Some(500.0), false);
        assert_eq!(area(&some), [0, 1]);
        assert_eq!(area(&range(Some(21.0), None, true)), [0, 2, 3]);
        assert_eq!(area(&range(None, None, false)), [0, 1, 3]);
        assert_eq!(keep([(&bourges, &towns), (&some, &areas)], 4), [0]);
        // Ni un nombre, ni une case vide.
        let areas = column(true, &[text("."), Value::Empty, Value::Number(1.0)]);
        let area = |rule: &Rule| keep([(rule, &areas)], 3);
        assert_eq!(area(&range(None, None, false)), [0, 2]);
        assert_eq!(area(&range(Some(0.0), None, false)), [2]);
        assert_eq!(keep([], 3), [0, 1, 2]);
    }

    #[test]
    fn a_condition_that_keeps_everything_is_idle() {
        assert!(values(&[], false).is_idle() && values(&[], true).is_idle());
        assert!(!values(&[Value::Empty], true).is_idle());
        assert!(range(None, None, true).is_idle());
        assert!(!range(None, None, false).is_idle());
        assert!(!range(Some(0.0), None, true).is_idle());
    }

    /// Écrits dans les projets : ils doivent se relire pour toujours. Ne pas y toucher.
    #[test]
    fn filters_come_back_as_they_were_saved() {
        let saved = r#"[{"column":"commune","kind":"values","values":["18033",null,true,12.5],"exclude":false},{"column":"contenance","kind":"range","min":500.0,"max":null,"empty":false}]"#;
        let filters = [
            Filter {
                column: "commune".into(),
                rule: values(
                    &[
                        text("18033"),
                        Value::Empty,
                        Value::Boolean(true),
                        Value::Number(12.5),
                    ],
                    false,
                ),
            },
            Filter {
                column: "contenance".into(),
                rule: range(Some(500.0), None, false),
            },
        ];
        assert_eq!(serde_json::to_string(&filters).unwrap(), saved);
        let read: Vec<Filter> = serde_json::from_str(saved).unwrap();
        assert_eq!(read, filters);
    }
}
