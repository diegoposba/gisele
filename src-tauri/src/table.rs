//! Table d'attributs d'une couche. L'interface demande seulement les rangées qu'elle montre ;
//! l'ordre des rangées, et la liste de celles qui restent après un filtre, restent ici.

use std::sync::{Arc, Mutex};

use gisele_core::camera::{Camera, Viewport};
use gisele_core::crs::{Crs, Placer};
use gisele_core::seen::Sight;
use gisele_io::{Column, Value};
use serde::{Deserialize, Serialize};

use crate::filters::{Columns, features};
use crate::layers::{LayerInfo, LayerList, guard};

/// Rangées envoyées à la fois, au plus.
const MOST: usize = 500;
/// Un texte plus long ne tiendrait pas dans une cellule : la fiche le montre en entier.
const TEXT: usize = 300;

/// Rangée de la table.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Row {
    /// Rang de l'entité dans la couche.
    pub feature: usize,
    pub values: Vec<Value>,
}

/// Rangées qui se suivent dans la table.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Rows {
    pub columns: Vec<Column>,
    pub rows: Vec<Row>,
}

/// Relevé des rangées de la table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Survey {
    /// Numéro du relevé, à rendre pour lire ses rangées. `None` : toute la couche, dans l'ordre du
    /// fichier.
    pub turn: Option<u32>,
    pub count: usize,
}

/// Colonne qui range la table.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Sort {
    pub column: String,
    pub descending: bool,
}

/// Entités de la table, dans l'ordre où elle les montre. `seen` : celles qui se voient, si elle se
/// limite à elles. `None` : toute la couche, dans l'ordre du fichier.
pub fn arrange(
    columns: &Columns,
    layer: &LayerInfo,
    seen: Option<Vec<u32>>,
    sort: Option<&Sort>,
) -> Result<Option<Vec<u32>>, &'static str> {
    let whole = layer.data.features;
    let mask = |ranks: &[u32]| {
        let mut mask = vec![false; whole];
        ranks.iter().for_each(|rank| mask[*rank as usize] = true);
        mask
    };
    let chosen = match (seen, features(&layer.kept)) {
        (Some(mut seen), Some(kept)) => {
            // La carte met plus de temps que la table à suivre un filtre.
            let kept = mask(kept);
            seen.retain(|rank| kept[*rank as usize]);
            Some(seen)
        }
        (seen, kept) => seen.or(kept.map(<[u32]>::to_vec)),
    };
    let Some(sort) = sort else {
        return Ok(chosen);
    };
    // Une colonne disparue du fichier ne range plus rien.
    let Some(column) = columns.get(&layer.attributes, whole, &sort.column)? else {
        return Ok(chosen);
    };
    let mut order = column.order(sort.descending);
    if let Some(chosen) = chosen {
        let chosen = mask(&chosen);
        order.retain(|rank| chosen[*rank as usize]);
    }
    Ok(Some(order))
}

/// Dernier relevé. Les rangées d'un relevé plus ancien ne se lisent plus.
#[derive(Default)]
pub struct Seen(Mutex<(u32, Arc<Vec<u32>>)>);

impl Seen {
    pub fn keep(&self, features: Vec<u32>) -> Survey {
        let mut last = self.0.lock().unwrap();
        let count = features.len();
        *last = (last.0.wrapping_add(1), Arc::new(features));
        Survey {
            turn: Some(last.0),
            count,
        }
    }

    fn get(&self, turn: u32) -> Option<Arc<Vec<u32>>> {
        let last = self.0.lock().unwrap();
        (last.0 == turn).then(|| last.1.clone())
    }

    /// Place d'une entité dans un relevé.
    pub fn position(&self, turn: u32, feature: usize) -> Option<usize> {
        let feature = u32::try_from(feature).ok()?;
        self.get(turn)?.iter().position(|rank| *rank == feature)
    }

    /// Rangées à partir de la place `start`. `turn` : voir [`Survey::turn`].
    pub fn rows(
        &self,
        layer: &LayerInfo,
        turn: Option<u32>,
        start: usize,
        count: usize,
    ) -> Result<Rows, &'static str> {
        let count = count.min(MOST);
        let features: Vec<usize> = match turn {
            Some(turn) => {
                let seen = self.get(turn).ok_or("outdated")?;
                let features = seen.iter().skip(start).take(count);
                features.map(|feature| *feature as usize).collect()
            }
            None => (start..layer.features).take(count).collect(),
        };
        let page = guard(|| layer.attributes.page(&features))?;
        let rows = features.into_iter().zip(page.rows);
        Ok(Rows {
            columns: page.columns,
            rows: rows
                .map(|(feature, values)| Row {
                    feature,
                    values: values.into_iter().map(shorten).collect(),
                })
                .collect(),
        })
    }
}

/// Coupe un texte trop long pour une cellule.
pub fn shorten(value: Value) -> Value {
    match value {
        Value::Text(text) if text.len() > TEXT => match text.char_indices().nth(TEXT) {
            Some((end, _)) => Value::Text(format!("{}…", &text[..end])),
            None => Value::Text(text),
        },
        value => value,
    }
}

impl LayerList {
    /// Entités d'une couche qui se voient dans des zones de l'écran. Aucune si elle est cachée.
    pub fn seen(&self, id: u32, camera: &Camera, view: Viewport, zones: &[[f64; 4]]) -> Vec<u32> {
        let mut layers = self.layers.iter().zip(self.placed());
        let Some((layer, _)) = layers.find(|(layer, placed)| layer.id == id && placed.is_seen())
        else {
            return Vec::new();
        };
        let Some(crs) = Crs::from_code(layer.crs) else {
            return Vec::new();
        };
        let placer = Placer::new(crs, camera.projection);
        let sight = Sight::new(camera, view, zones);
        layer.index.seen(&layer.data, &placer, &sight)
    }
}

#[cfg(test)]
mod tests {
    use gisele_core::layer::VectorData;
    use gisele_core::projection::Projection;
    use gisele_io::Rule;
    use gisele_render::LayerMesh;

    use super::*;
    use crate::filters::tests::towns;
    use crate::layers::tests::list;

    const VIEW: Viewport = Viewport {
        width: 1280.0,
        height: 800.0,
        scale: 1.0,
    };

    /// Trois points, d'ouest en est.
    fn layers() -> LayerList {
        let mut data = VectorData::default();
        for lon in [3.0, 5.0, 5.1] {
            data.points.push([lon, 47.0]);
            data.close_feature();
        }
        let map = Projection::WebMercator;
        let mesh = LayerMesh::new(&data, None, &Placer::new(Crs::WGS_84, map)).unwrap();
        let mut layers = list(&["arbres"]);
        let layer = &mut layers.layers[0];
        layer.crs = 4326;
        layer.features = 3;
        layer.data = Arc::new(data);
        layer.index = mesh.index;
        layers
    }

    #[test]
    fn rows_follow_what_is_seen() {
        let mut layers = layers();
        let camera = Camera {
            center: Projection::WebMercator.to_world(5.0, 47.0),
            zoom: 11.0,
            ..Camera::default()
        };
        let screen = [[0.0, 0.0, 1280.0, 800.0]];
        let found = layers.seen(0, &camera, VIEW, &screen);
        assert_eq!(found, [1, 2]);
        let seen = Seen::default();
        let first = seen.keep(found);
        assert_eq!(first.count, 2);
        let layer = &layers.layers[0];
        let features = |turn, start, count| {
            let rows = seen.rows(layer, turn, start, count);
            rows.map(|rows| rows.rows.iter().map(|row| row.feature).collect::<Vec<_>>())
        };
        let turn = first.turn;
        assert_eq!(features(turn, 0, 10).unwrap(), [1, 2]);
        assert_eq!(features(turn, 1, 1).unwrap(), [2]);
        assert_eq!(features(None, 0, 10).unwrap(), [0, 1, 2]);
        assert_eq!(features(None, 2, 10).unwrap(), [2]);
        assert!(features(None, 9, 10).unwrap().is_empty());
        assert_eq!(seen.position(turn.unwrap(), 2), Some(1));
        assert_eq!(seen.position(turn.unwrap(), 0), None);
        // La carte a bougé : l'ancien relevé ne correspond plus à la table.
        let next = seen.keep(vec![0]);
        assert_eq!(features(turn, 0, 10), Err("outdated"));
        assert_eq!(seen.position(turn.unwrap(), 2), None);
        assert_eq!(features(next.turn, 0, 10).unwrap(), [0]);

        layers.set_visible(0, false);
        assert!(layers.seen(0, &camera, VIEW, &screen).is_empty());
        assert!(layers.seen(7, &camera, VIEW, &screen).is_empty());
    }

    #[test]
    fn rows_are_sorted_among_those_that_stay() {
        let mut list = towns();
        let columns = Columns::default();
        let sort = |column: &str, descending| Sort {
            column: column.into(),
            descending,
        };
        let (up, down) = (sort("surface", false), sort("surface", true));
        let order = |list: &LayerList, seen: Option<&[u32]>, sort: Option<&Sort>| {
            let seen = seen.map(<[u32]>::to_vec);
            arrange(&columns, &list.layers[0], seen, sort).unwrap()
        };
        assert_eq!(order(&list, None, None), None);
        // 500, 20, vide, 7 et 90.
        assert_eq!(order(&list, None, Some(&up)), Some(vec![3, 1, 4, 0, 2]));
        assert_eq!(order(&list, None, Some(&down)), Some(vec![0, 4, 1, 3, 2]));
        assert_eq!(order(&list, Some(&[1, 3]), Some(&down)), Some(vec![1, 3]));
        assert_eq!(order(&list, None, Some(&sort("absente", true))), None);

        let bourges = Rule::Values {
            values: vec![Value::Text("Bourges".into())],
            exclude: false,
        };
        list.set_filter(0, "commune", Some(bourges));
        let layer = &mut list.layers[0];
        let (sieve, features) = (&layer.sieve, layer.features);
        let kept = columns.sift(&layer.attributes, features, sieve, &mut Vec::new());
        layer.kept = kept.unwrap();
        assert_eq!(order(&list, None, None), Some(vec![0, 2, 4]));
        assert_eq!(order(&list, None, Some(&up)), Some(vec![4, 0, 2]));
        assert_eq!(order(&list, Some(&[1, 2, 4]), None), Some(vec![2, 4]));

        let seen = Seen::default();
        let turn = seen.keep(vec![4, 0, 2]).turn.unwrap();
        assert_eq!(seen.position(turn, 2), Some(2), "sans ordre croissant");
    }

    #[test]
    fn long_texts_are_cut_between_letters() {
        let text = |count: usize| Value::Text("é".repeat(count));
        assert_eq!(shorten(text(TEXT)), text(TEXT));
        let Value::Text(cut) = shorten(text(TEXT + 1)) else {
            panic!("texte");
        };
        assert_eq!(cut.chars().count(), TEXT + 1);
        assert!(cut.ends_with('…'));
    }

    /// L'interface lit ces champs par leur nom : ce test fige le contrat.
    #[test]
    fn rows_match_what_the_interface_reads() {
        let rows = Rows {
            columns: vec![Column {
                name: "nom".into(),
                numeric: false,
            }],
            rows: vec![Row {
                feature: 12,
                values: vec![Value::Text("Apt".into())],
            }],
        };
        let expected = r#"{"columns":[{"name":"nom","numeric":false}],"rows":[{"feature":12,"values":["Apt"]}]}"#;
        assert_eq!(serde_json::to_string(&rows).unwrap(), expected);
        let survey = Survey {
            turn: Some(3),
            count: 42,
        };
        let expected = r#"{"turn":3,"count":42}"#;
        assert_eq!(serde_json::to_string(&survey).unwrap(), expected);
    }
}
