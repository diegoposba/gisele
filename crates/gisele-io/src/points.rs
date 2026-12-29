//! Tableau dont deux colonnes disent où placer chaque ligne sur la carte.

use gisele_core::layer::VectorData;
use serde::{Deserialize, Serialize};

use crate::csv::{Csv, CsvColumn, Kind, number};
use crate::vector::ReadError;

/// Valeurs illisibles gardées en exemple, au plus.
const EXAMPLES: usize = 20;

/// Noms habituels, d'est en ouest puis du nord au sud. Les degrés d'abord : leur système ne fait
/// pas de doute.
const PAIRS: [[&str; 2]; 9] = [
    ["longitude", "latitude"],
    ["lon", "lat"],
    ["lng", "lat"],
    ["long", "lat"],
    ["x", "y"],
    ["xcoord", "ycoord"],
    ["coordx", "coordy"],
    ["abscisse", "ordonnee"],
    ["easting", "northing"],
];

/// Colonnes des coordonnées : longitude et latitude, ou est et nord.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Points {
    pub x: String,
    pub y: String,
}

/// Ce que donnent ces colonnes. Une ligne sans point reste dans la table.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Spots {
    pub data: VectorData,
    /// Lignes où il manque une coordonnée.
    pub empty: usize,
    /// Lignes dont une coordonnée n'est pas un nombre, et les premières de ces valeurs, sans
    /// répétition.
    pub odd: usize,
    pub examples: Vec<String>,
}

impl Points {
    pub fn read(&self, csv: &Csv) -> Result<Spots, ReadError> {
        let find = |name: &str| {
            let mut columns = csv.columns.iter();
            columns.find(|column| column.name == name)
        };
        let (Some(x), Some(y)) = (find(&self.x), find(&self.y)) else {
            return Err(ReadError::Coordinates);
        };
        let mut spots = Spots::default();
        csv.scan([x, y], |cells| {
            if cells.iter().any(|cell| cell.trim_ascii().is_empty()) {
                spots.empty += 1;
            } else {
                match (coordinate(x, cells[0]), coordinate(y, cells[1])) {
                    (Some(x), Some(y)) => spots.data.points.push([x, y]),
                    (x, _) => {
                        spots.odd += 1;
                        if spots.examples.len() < EXAMPLES {
                            let wrong = csv.text(cells[usize::from(x.is_some())]);
                            if !spots.examples.contains(&wrong) {
                                spots.examples.push(wrong);
                            }
                        }
                    }
                }
            }
            spots.data.close_feature();
        })?;
        Ok(spots)
    }

    /// Les plus probables, d'après leur nom : `lon` et `lat`, mais aussi `X_L93` et `Y_L93`.
    pub fn guess(columns: &[CsvColumn]) -> Option<Self> {
        let named: Vec<_> = columns.iter().map(|c| (c, words(&c.name))).collect();
        let find = |numeric: bool| {
            let fits = |column: &CsvColumn| !numeric || column.kind != Kind::Text;
            PAIRS.iter().find_map(|[east, north]| {
                let mut easts = named.iter().filter(|(column, _)| fits(column));
                easts.find_map(|(x, words)| {
                    let rank = words.iter().position(|word| word == east)?;
                    let mut twin = words.clone();
                    twin[rank] = (*north).into();
                    let (y, _) = named.iter().find(|(c, words)| fits(c) && *words == twin)?;
                    Some(Self {
                        x: x.name.clone(),
                        y: y.name.clone(),
                    })
                })
            })
        };
        // Une seule case mal remplie suffit à faire une colonne de textes.
        find(true).or_else(|| find(false))
    }
}

/// Une colonne de textes peut quand même contenir des coordonnées, si quelques cases disent « NA ».
fn coordinate(column: &CsvColumn, bytes: &[u8]) -> Option<f64> {
    match column.kind {
        Kind::Point => number(bytes, false),
        Kind::Comma => number(bytes, true),
        Kind::Text => number(bytes, false).or_else(|| number(bytes, true)),
    }
}

/// `coordonneeLambertX` et `COORDONNEE_LAMBERT_X` donnent les mêmes mots.
fn words(name: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut before = ' ';
    for letter in name.chars() {
        if !letter.is_alphanumeric() || before.is_lowercase() && letter.is_uppercase() {
            words.push(String::new());
        }
        if letter.is_alphanumeric() {
            let last = words.last_mut().expect("jamais vide");
            last.extend(
                letter
                    .to_lowercase()
                    .map(|l| if l == 'é' { 'e' } else { l }),
            );
        }
        before = letter;
    }
    words.retain(|word| !word.is_empty());
    words
}

#[cfg(test)]
mod tests {
    use std::fs;

    use gisele_core::layer::{GeometryKind, Shape};

    use super::*;
    use crate::csv::CsvSettings;
    use crate::vector::read_again;

    fn points(x: &str, y: &str) -> Points {
        let (x, y) = (x.into(), y.into());
        Points { x, y }
    }

    #[test]
    fn a_line_without_a_point_stays_in_the_table() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("gares.csv");
        let text = "nom;x;y\nApt;5,4;43.9\nVide;;43\nMal;5,1;NA\nMal;5,2;NA\nSans; ;\nLourmarin;5,36;43.76\n";
        fs::write(&path, text).unwrap();
        let mut settings = CsvSettings::default();
        let csv = Csv::open(&path, &settings).unwrap();
        // « NA » en fait une colonne de textes, qui se lit quand même.
        assert_eq!(csv.columns[2].kind, Kind::Text);
        let spots = points("x", "y").read(&csv).unwrap();
        assert_eq!(spots.data.points, [[5.4, 43.9], [5.36, 43.76]]);
        assert_eq!((spots.data.features, spots.empty, spots.odd), (6, 2, 2));
        assert_eq!(spots.examples, ["NA"]);
        assert_eq!(spots.data.owner(Shape::Points, 1), Some(5));

        let mut read = |chosen: Points| {
            settings.points = Some(chosen);
            read_again(&path, None, &settings)
        };
        let dataset = read(points("x", "y")).unwrap();
        assert_eq!(dataset.data.kind(), Some(GeometryKind::Points));
        assert_eq!(dataset.crs, None);
        assert_eq!(dataset.attributes.columns().unwrap().len(), 3);
        assert_eq!(read(points("x", "z")), Err(ReadError::Coordinates));
        assert_eq!(read(points("nom", "y")), Err(ReadError::Empty));
    }

    #[test]
    fn the_columns_are_recognised_by_their_name() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("noms.csv");
        let guess = |head: &str, row: &str| {
            fs::write(&path, format!("{head}\n{row}\n")).unwrap();
            let csv = Csv::open(&path, &CsvSettings::default()).unwrap();
            Points::guess(&csv.columns).map(|found| (found.x, found.y))
        };
        for (head, x, y) in [
            ("id;Latitude;Longitude", "Longitude", "Latitude"),
            ("LAT;LON;x;y", "LON", "LAT"),
            ("X_L93;Y_L93;lat", "X_L93", "Y_L93"),
            ("coordX;autre;coordY", "coordX", "coordY"),
            ("x_depart;y_arrivee;y_depart", "x_depart", "y_depart"),
            ("Abscisse;Ordonnée", "Abscisse", "Ordonnée"),
        ] {
            let row = "1;2;3;4".split_at(2 * head.split(';').count() - 1).0;
            assert_eq!(guess(head, row), Some((x.into(), y.into())), "{head}");
        }
        for head in ["taux;lait", "x;z", "longueur;largeur", "index;relat"] {
            assert_eq!(guess(head, "1;2"), None, "{head}");
        }
        // Des nombres d'abord, des textes à défaut.
        let head = "lon;lat;x;y";
        assert_eq!(guess(head, "a;b;1;2"), Some(("x".into(), "y".into())));
        assert_eq!(guess("lon;lat", "NA;2"), Some(("lon".into(), "lat".into())));
    }
}
