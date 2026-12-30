//! Tableau dont les lignes deviennent des points de la carte, d'après deux de ses colonnes. C'est la
//! même couche, lue autrement : ses filtres restent, et son fichier n'est pas modifié.

use gisele_core::crs::Crs;
use gisele_core::layer::{GeometryKind, Position};
use gisele_io::{Attributes, Csv, CsvSettings, Points, ReadError};
use serde::Serialize;

use crate::layers::{CrsInfo, LayerInfo, LayerList, LayerState, guard};

/// Colonnes entre lesquelles choisir.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Choices {
    columns: Vec<String>,
    /// Celles de la couche ou, pour un tableau, les plus probables.
    points: Option<Points>,
}

/// Ce que donneraient deux colonnes, en nombre de lignes.
#[derive(Debug, Clone, Serialize)]
pub struct Trial {
    count: usize,
    placed: usize,
    /// Il y manque une coordonnée.
    empty: usize,
    /// Une coordonnée n'y est pas un nombre : ces lignes, et les premières de ces valeurs.
    odd: usize,
    examples: Vec<String>,
    /// Systèmes de coordonnées probables.
    suggested: Vec<CrsInfo>,
    /// Aucun ne va, sauf en échangeant les deux colonnes.
    swapped: bool,
}

/// Le tableau d'une couche, déjà ouvert s'il a pu l'être. Si son fichier a changé, c'est le nouveau qui
/// compte : ses colonnes ne sont peut-être plus les mêmes.
fn with<T>(
    layer: &LayerInfo,
    read: impl FnOnce(&Csv) -> Result<T, ReadError>,
) -> Result<T, &'static str> {
    guard(|| match &*layer.own {
        Attributes::Csv(csv) if csv.is_current() => read(csv),
        _ => read(&Csv::open(&layer.source.path, &layer.source.csv)?),
    })
}

pub fn choices(layer: &LayerInfo) -> Result<Choices, &'static str> {
    with(layer, |csv| {
        let has = |name: &String| csv.columns.iter().any(|column| column.name == *name);
        let known = layer.source.csv.points.clone();
        let known = known.filter(|points| has(&points.x) && has(&points.y));
        Ok(Choices {
            columns: csv.columns.iter().map(|c| c.name.clone()).collect(),
            points: known.or_else(|| Points::guess(&csv.columns)),
        })
    })
}

pub fn try_points(layer: &LayerInfo, points: &Points) -> Result<Trial, &'static str> {
    let spots = with(layer, |csv| points.read(csv))?;
    let corners = middle(&spots.data.points);
    let suggested = Crs::suggest(corners.iter().copied());
    let turned = corners.iter().map(|[x, y]| [*y, *x]);
    let swapped = suggested.is_empty() && !Crs::suggest(turned).is_empty();
    Ok(Trial {
        count: spots.data.features,
        placed: spots.data.points.len(),
        empty: spots.empty,
        odd: spots.odd,
        examples: spots.examples,
        suggested: suggested.into_iter().map(CrsInfo::from).collect(),
        swapped,
    })
}

/// Deux coins qui entourent la plupart des points. Quelques lignes aberrantes, à (0, 0) par exemple,
/// ne doivent pas empêcher de reconnaître le système des autres.
fn middle(points: &[Position]) -> Vec<Position> {
    let cut = points.len() / 10;
    let corner = |rank: usize| {
        [0, 1].map(|axis| {
            let mut values: Vec<f64> = points.iter().map(|point| point[axis]).collect();
            *values.select_nth_unstable_by(rank, f64::total_cmp).1
        })
    };
    match points.len() {
        0 => Vec::new(),
        count => vec![corner(cut), corner(count - 1 - cut)],
    }
}

impl LayerList {
    /// Place les lignes d'un tableau, ou change la façon dont elles le sont. `None` : en refait un
    /// tableau. La couche attend alors son fichier. Un tableau relié le reste : c'est une copie,
    /// `copy`, qui va sur la carte. Renvoie la couche qui a changé.
    pub fn set_points(
        &mut self,
        id: u32,
        points: Option<Points>,
        crs: Crs,
        copy: u32,
    ) -> Option<u32> {
        let mut rank = self.rank(id)?;
        let layer = &self.layers[rank];
        let known = &layer.source.csv.points;
        // Une couche d'un autre format n'a rien à placer.
        if layer.kind.is_some() && known.is_none() {
            return None;
        }
        if *known == points && (points.is_none() || layer.crs == crs.code()) {
            return None;
        }
        let mut id = id;
        if points.is_none() {
            // Un tableau ne se relie pas à un autre.
            let tables: Vec<u32> = layer.joins.iter().map(|join| join.table).collect();
            for table in tables {
                self.set_join(id, table, None);
            }
            rank = self.rank(id)?;
        } else if self.is_used(id) {
            let name = layer.name.clone();
            self.duplicate(id, copy, name);
            // Un tableau relié n'a pas de place à lui dans la liste.
            self.move_layer(copy, None, usize::MAX);
            id = copy;
            rank = self.rank(id)?;
        }
        let layer = &mut self.layers[rank];
        layer.kind = points.as_ref().map(|_| GeometryKind::Points);
        layer.source.csv = CsvSettings {
            points,
            ..layer.source.csv.clone()
        };
        layer.crs = crs.code();
        layer.state = LayerState::Loading;
        layer.empty();
        Some(id)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::history::History;
    use crate::joins::Junction;
    use crate::layers::tests::list;

    fn points(x: &str, y: &str) -> Points {
        let (x, y) = (x.into(), y.into());
        Points { x, y }
    }

    fn lambert() -> Crs {
        Crs::from_code(2154).unwrap()
    }

    /// Trois couches, dont la deuxième est un tableau.
    fn desk() -> LayerList {
        let mut list = list(&["communes", "gares", "routes"]);
        list.layers[1].kind = None;
        list.layers[1].crs = 4326;
        list
    }

    #[test]
    fn a_table_goes_on_the_map_and_back() {
        let mut list = desk();
        let place = points("x", "y");
        assert_eq!(list.set_points(0, Some(place.clone()), lambert(), 9), None);
        assert_eq!(list.set_points(1, None, lambert(), 9), None, "déjà un");
        let mut history = History::default();
        let mut act = |list: &mut LayerList, points: Option<Points>, crs| {
            history.record(list, None, Instant::now(), |list| {
                list.set_points(1, points, crs, 9)
            })
        };
        assert_eq!(act(&mut list, Some(place.clone()), lambert()), Some(1));
        let layer = &list.layers[1];
        assert_eq!((layer.kind, layer.crs), (Some(GeometryKind::Points), 2154));
        assert_eq!(layer.state, LayerState::Loading);
        assert_eq!(act(&mut list, Some(place.clone()), lambert()), None);
        assert_eq!(act(&mut list, Some(place), Crs::WGS_84), Some(1));

        // Relié à un tableau, il s'en sépare s'il en redevient un.
        list.layers[2].kind = None;
        let how = Junction {
            field: "code".into(),
            key: "code".into(),
            columns: None,
        };
        list.set_join(1, 2, Some(how));
        assert_eq!(act(&mut list, None, Crs::WGS_84), Some(1));
        let layer = list.layers.iter().find(|layer| layer.id == 1).unwrap();
        assert!(layer.kind.is_none() && layer.joins.is_empty() && layer.source.csv.is_empty());

        // Changer seulement de système n'efface rien de la carte.
        for (points, joins, crs, removed) in [
            (true, 1, 4326, vec![1]),
            (true, 0, 2154, vec![]),
            (false, 0, 4326, vec![1]),
        ] {
            let then = history.step(true, &list).unwrap();
            assert_eq!(list.restore(then).removed, removed);
            let layer = &list.layers[1];
            assert_eq!(layer.source.csv.points.is_some(), points);
            assert_eq!(layer.kind.is_some(), points);
            assert_eq!((layer.joins.len(), layer.crs), (joins, crs));
            assert_eq!(layer.state, LayerState::Loading);
        }
    }

    #[test]
    fn a_joined_table_stays_joined() {
        let mut list = desk();
        let how = Junction {
            field: "insee".into(),
            key: "insee".into(),
            columns: None,
        };
        list.set_join(0, 1, Some(how));
        let place = Some(points("x", "y"));
        assert_eq!(list.set_points(1, place, lambert(), 9), Some(9));
        assert_eq!(list.layers[0].joins[0].table, 1);
        assert_eq!(list.layers[1].kind, None);
        let copy = list.layers.last().unwrap();
        assert_eq!((copy.id, copy.name.as_str()), (9, "gares"));
        assert_eq!(copy.kind, Some(GeometryKind::Points));
    }

    #[test]
    fn a_few_wrong_lines_do_not_hide_the_system() {
        let folder = tempfile::tempdir().unwrap();
        let mut list = desk();
        let layer = &mut list.layers[1];
        layer.source.path = folder.path().join("gares.csv");
        let mut text = String::from("nom;X;Y\nzéro;0;0\nvide;;\nmal;ici;là\n");
        for i in 0..20 {
            text += &format!("gare {i};{},5;{}\n", 652_000 + i, 6_862_000 + i);
        }
        std::fs::write(&layer.source.path, text).unwrap();
        let found = choices(layer).unwrap();
        assert_eq!(found.points, Some(points("X", "Y")));
        assert_eq!(found.columns, ["nom", "X", "Y"]);
        let trial = try_points(layer, &found.points.unwrap()).unwrap();
        // L'interface lit ces champs par leur nom : ce test fige le contrat.
        let expected = r#"{"count":23,"placed":21,"empty":1,"odd":1,"examples":["ici"],"suggested":[{"code":2154,"name":"RGF93 / Lambert-93"}],"swapped":false}"#;
        assert_eq!(serde_json::to_string(&trial).unwrap(), expected);
        let turned = try_points(layer, &points("Y", "X")).unwrap();
        assert!(turned.swapped && turned.suggested.is_empty());
        assert_eq!(
            try_points(layer, &points("X", "Z")).unwrap_err(),
            "coordinates"
        );
        assert!(middle(&[]).is_empty());
        assert_eq!(middle(&[[1.0, 2.0]]), [[1.0, 2.0]; 2]);

        // Une colonne disparue du fichier : d'autres sont proposées.
        layer.source.csv.points = Some(points("est", "nord"));
        assert_eq!(choices(layer).unwrap().points, Some(points("X", "Y")));

        // Même si l'ancien contenu est encore affiché.
        let path = &layer.source.path;
        let old = Csv::open(path, &CsvSettings::default()).unwrap();
        layer.own = Arc::new(Attributes::Csv(old));
        std::fs::write(path, "nom;lon;lat\nApt;5,4;43,9\n").unwrap();
        let file = std::fs::File::options().write(true).open(path).unwrap();
        let later = std::time::SystemTime::now() + Duration::from_secs(5);
        file.set_modified(later).unwrap();
        let found = choices(layer).unwrap();
        assert_eq!(found.points, Some(points("lon", "lat")));
        let trial = try_points(layer, &found.points.unwrap()).unwrap();
        assert_eq!((trial.placed, trial.suggested[0].code), (1, 4326));
    }
}
