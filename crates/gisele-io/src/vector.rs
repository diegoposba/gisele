//! Fichiers vecteur et tableaux, quel que soit leur format.

use std::path::Path;
use std::sync::Arc;

use gisele_core::crs::Crs;
use gisele_core::layer::{GeometryKind, Position, VectorData};
use serde::Serialize;

use crate::attributes::Attributes;
use crate::csv::{Csv, CsvSettings};
use crate::{geojson, geopackage, shapefile};

/// Dépassement toléré en degrés, dû aux arrondis.
const TOLERANCE: f64 = 1e-6;

/// Extensions reconnues.
pub const EXTENSIONS: [&str; 7] = ["geojson", "json", "gpkg", "shp", "csv", "tsv", "txt"];

/// L'interface traduit ces erreurs à partir de leur code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadError {
    /// Fichier absent, occupé ou illisible sur le disque.
    File,
    /// Extension que Gisèle ne sait pas lire.
    Format,
    /// Le contenu ne respecte pas son format.
    Content,
    /// Aucune géométrie.
    Empty,
    /// Arcs de cercle, que le moteur ne dessine pas encore.
    Curves,
    /// Le fichier a changé depuis son ouverture.
    Changed,
    /// Tableau sans aucune ligne, ou réduit à ses noms de colonnes.
    NoRows,
    /// Tableau en UTF-16, que Gisèle ne lit pas.
    Encoding,
    /// Les colonnes des coordonnées ne sont plus dans le tableau.
    Coordinates,
}

impl ReadError {
    pub fn code(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Format => "format",
            Self::Content => "content",
            Self::Empty => "empty",
            Self::Curves => "curves",
            Self::Changed => "changed",
            Self::NoRows => "no_rows",
            Self::Encoding => "encoding",
            Self::Coordinates => "coordinates",
        }
    }
}

/// Contenu d'une couche.
#[derive(Debug, Clone, PartialEq)]
pub struct Dataset {
    pub data: VectorData,
    /// Partagés avec les copies de la couche.
    pub attributes: Arc<Attributes>,
    /// Système des coordonnées. `None` : le fichier ne le dit pas, ou Gisèle ne le connaît pas.
    pub crs: Option<Crs>,
    /// Nom de la couche dans son fichier, si ce format permet d'en réunir plusieurs.
    pub table: Option<String>,
}

impl From<Csv> for Dataset {
    /// Un tableau a des entités, mais aucune géométrie.
    fn from(csv: Csv) -> Self {
        Self {
            data: VectorData {
                features: csv.count(),
                ..VectorData::default()
            },
            attributes: Arc::new(Attributes::Csv(csv)),
            crs: None,
            table: None,
        }
    }
}

impl Dataset {
    /// `declared` : système annoncé par le fichier. Des valeurs trop grandes pour des degrés
    /// viennent d'un système en mètres, même si le fichier dit le contraire.
    pub(crate) fn new(
        data: VectorData,
        attributes: Attributes,
        declared: Option<Crs>,
    ) -> Result<Self, ReadError> {
        if data.kind().is_none() {
            return Err(ReadError::Empty);
        }
        let in_degrees =
            |[x, y]: Position| x.abs() <= 180.0 + TOLERANCE && y.abs() <= 90.0 + TOLERANCE;
        let crs = declared.filter(|crs| *crs != Crs::WGS_84 || data.positions().all(in_degrees));
        Ok(Self {
            data,
            attributes: Arc::new(attributes),
            crs,
            table: None,
        })
    }
}

/// Couche d'un fichier qui peut en contenir plusieurs.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Table {
    pub name: String,
    /// `None` : le fichier accepte toutes les géométries dans cette couche.
    pub kind: Option<GeometryKind>,
    pub features: usize,
}

/// Ce que donne l'ouverture d'un fichier.
#[derive(Debug, Clone, PartialEq)]
pub enum Contents {
    /// Une seule couche, déjà lue. Elle portera le nom du fichier : c'est celui que l'on a choisi.
    Layer(Dataset),
    /// Plusieurs couches, par ordre alphabétique : à choisir, puis à lire avec `read_table`.
    Tables(Vec<Table>),
}

pub fn read_file(path: &Path) -> Result<Contents, ReadError> {
    read(path, &CsvSettings::default())
}

/// `csv` : voir [`CsvSettings`]. Sans effet sur les autres formats.
fn read(path: &Path, csv: &CsvSettings) -> Result<Contents, ReadError> {
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    match extension.to_ascii_lowercase().as_str() {
        "geojson" | "json" => geojson::read(path).map(Contents::Layer),
        "shp" => shapefile::read(path).map(Contents::Layer),
        "gpkg" => {
            let tables = geopackage::tables(path)?;
            match tables.as_slice() {
                [table] => geopackage::read(path, &table.name).map(Contents::Layer),
                _ => Ok(Contents::Tables(tables)),
            }
        }
        "csv" | "tsv" | "txt" => {
            let settings = csv;
            let csv = Csv::open(path, settings)?;
            let Some(points) = &settings.points else {
                return Ok(Contents::Layer(csv.into()));
            };
            let data = points.read(&csv)?.data;
            // Le tableau ne dit pas dans quel système : c'est à la couche de le retenir.
            Dataset::new(data, Attributes::Csv(csv), None).map(Contents::Layer)
        }
        _ => Err(ReadError::Format),
    }
}

/// Lit une des couches trouvées par `read_file`.
pub fn read_table(path: &Path, table: &Table) -> Result<Dataset, ReadError> {
    geopackage::read(path, &table.name)
}

/// Relit une couche déjà ouverte une fois. `table` : voir [`Dataset::table`]. Ce nom ne sert plus
/// si le fichier a été remplacé par un autre, d'un format à une seule couche.
pub fn read_again(
    path: &Path,
    table: Option<&str>,
    csv: &CsvSettings,
) -> Result<Dataset, ReadError> {
    let extension = path.extension().unwrap_or_default();
    match table {
        Some(table) if extension.eq_ignore_ascii_case("gpkg") => geopackage::read(path, table),
        _ => match read(path, csv)? {
            Contents::Layer(dataset) => Ok(dataset),
            Contents::Tables(_) => Err(ReadError::Content),
        },
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn the_extension_tells_the_format() {
        let folder = tempfile::tempdir().unwrap();
        let path = |name: &str| folder.path().join(name);
        for absent in ["absent.geojson", "absent.gpkg", "absent.shp"] {
            assert_eq!(read_file(&path(absent)), Err(ReadError::File), "{absent}");
        }
        assert!(!path("absent.gpkg").exists(), "aucun fichier n'est créé");
        assert_eq!(read_file(&path("routes.tab")), Err(ReadError::Format));
        fs::write(path("latin.json"), [0x7b, 0xe9]).unwrap();
        assert_eq!(read_file(&path("latin.json")), Err(ReadError::Content));
        let point = r#"{"type":"Point","coordinates":[5.4,43.9]}"#;
        fs::write(path("Points.GeoJSON"), point).unwrap();
        let read = read_file(&path("Points.GeoJSON")).unwrap();
        let Contents::Layer(dataset) = read else {
            panic!("une seule couche");
        };
        assert_eq!(dataset.data.features, 1);
    }
}
