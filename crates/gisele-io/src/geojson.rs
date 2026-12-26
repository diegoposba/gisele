//! Lecture du GeoJSON (RFC 7946). La norme impose des degrés, mais beaucoup de fichiers sont
//! dans un autre système, annoncé ou non.

use std::fs;
use std::path::Path;

use geojson::{Feature, GeoJson, Geometry, GeometryValue, JsonObject, Position as JsonPosition};
use gisele_core::crs::Crs;
use gisele_core::layer::{Position, VectorData};

/// Dépassement toléré, dû aux arrondis.
const TOLERANCE: f64 = 1e-6;

/// L'interface traduit ces erreurs à partir de leur code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadError {
    /// Fichier absent ou illisible sur le disque.
    File,
    /// Extension que Gisèle ne sait pas lire.
    Format,
    /// Le contenu n'est pas du GeoJSON correct.
    Content,
    /// Aucune géométrie.
    Empty,
}

impl ReadError {
    pub fn code(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Format => "format",
            Self::Content => "content",
            Self::Empty => "empty",
        }
    }
}

/// Contenu d'un fichier.
#[derive(Debug, Clone, PartialEq)]
pub struct Dataset {
    pub data: VectorData,
    /// Système des coordonnées. `None` : le fichier ne le dit pas, ou Gisèle ne le connaît pas.
    pub crs: Option<Crs>,
}

/// Extensions reconnues.
pub const EXTENSIONS: [&str; 2] = ["geojson", "json"];

pub fn read_file(path: &Path) -> Result<Dataset, ReadError> {
    let known = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.iter().any(|known| e.eq_ignore_ascii_case(known)));
    if !known {
        return Err(ReadError::Format);
    }
    let bytes = fs::read(path).map_err(|_| ReadError::File)?;
    let text = std::str::from_utf8(&bytes).map_err(|_| ReadError::Content)?;
    read_text(text)
}

pub fn read_text(text: &str) -> Result<Dataset, ReadError> {
    // Certains logiciels ajoutent cette marque invisible au début du fichier.
    let text = text.trim_start_matches('\u{feff}');
    let json: GeoJson = text.parse().map_err(|_| ReadError::Content)?;
    let mut data = VectorData::default();
    let members = match &json {
        GeoJson::FeatureCollection(collection) => {
            for feature in &collection.features {
                add_feature(&mut data, feature)?;
            }
            &collection.foreign_members
        }
        GeoJson::Feature(feature) => {
            add_feature(&mut data, feature)?;
            &feature.foreign_members
        }
        GeoJson::Geometry(geometry) => {
            data.features = 1;
            add_geometry(&mut data, geometry)?;
            &geometry.foreign_members
        }
    };
    if data.kind().is_none() {
        return Err(ReadError::Empty);
    }
    let crs = find_crs(members.as_ref(), &data);
    Ok(Dataset { data, crs })
}

/// `crs` ne fait plus partie de la norme, mais QGIS et GDAL l'écrivent encore.
/// S'il manque, ce sont des degrés, à condition que les valeurs s'y prêtent.
fn find_crs(members: Option<&JsonObject>, data: &VectorData) -> Option<Crs> {
    let declared = members.and_then(|m| m.get("crs")).filter(|c| !c.is_null());
    let crs = match declared {
        Some(crs) => Crs::from_name(crs.pointer("/properties/name")?.as_str()?)?,
        None => Crs::WGS_84,
    };
    // Des valeurs trop grandes viennent d'un système en mètres, même si le fichier dit le contraire.
    let in_degrees = |[x, y]: Position| x.abs() <= 180.0 + TOLERANCE && y.abs() <= 90.0 + TOLERANCE;
    (crs != Crs::WGS_84 || data.positions().all(in_degrees)).then_some(crs)
}

fn add_feature(data: &mut VectorData, feature: &Feature) -> Result<(), ReadError> {
    data.features += 1;
    match &feature.geometry {
        Some(geometry) => add_geometry(data, geometry),
        None => Ok(()),
    }
}

fn add_geometry(data: &mut VectorData, geometry: &Geometry) -> Result<(), ReadError> {
    match &geometry.value {
        GeometryValue::Point { coordinates } => add_points(data, std::slice::from_ref(coordinates)),
        GeometryValue::MultiPoint { coordinates } => add_points(data, coordinates),
        GeometryValue::LineString { coordinates } => {
            add_lines(data, std::slice::from_ref(coordinates))
        }
        GeometryValue::MultiLineString { coordinates } => add_lines(data, coordinates),
        GeometryValue::Polygon { coordinates } => {
            add_polygons(data, std::slice::from_ref(coordinates))
        }
        GeometryValue::MultiPolygon { coordinates } => add_polygons(data, coordinates),
        GeometryValue::GeometryCollection { geometries } => {
            geometries.iter().try_for_each(|g| add_geometry(data, g))
        }
    }
}

fn add_points(data: &mut VectorData, points: &[JsonPosition]) -> Result<(), ReadError> {
    for point in points.iter().filter(|p| !p.is_empty()) {
        data.points.push(position(point)?);
    }
    Ok(())
}

fn add_lines(data: &mut VectorData, lines: &[Vec<JsonPosition>]) -> Result<(), ReadError> {
    for line in lines.iter().filter(|l| !l.is_empty()) {
        data.lines.push(positions(line)?);
    }
    Ok(())
}

fn add_polygons(
    data: &mut VectorData,
    polygons: &[Vec<Vec<JsonPosition>>],
) -> Result<(), ReadError> {
    // Un premier contour vide rend le polygone vide, quels que soient ses trous.
    for rings in polygons
        .iter()
        .filter(|r| r.first().is_some_and(|r| !r.is_empty()))
    {
        let rings: Result<Vec<_>, _> = rings.iter().map(|ring| positions(ring)).collect();
        data.polygons.push(rings?);
    }
    Ok(())
}

fn positions(list: &[JsonPosition]) -> Result<Vec<Position>, ReadError> {
    list.iter().map(position).collect()
}

/// L'altitude éventuelle est ignorée.
fn position(p: &JsonPosition) -> Result<Position, ReadError> {
    let &[x, y, ..] = p.as_slice() else {
        return Err(ReadError::Content);
    };
    Ok([x, y])
}

#[cfg(test)]
mod tests {
    use super::*;
    use gisele_core::layer::GeometryKind;

    fn collection(crs: &str, geometry: &str) -> String {
        format!(
            r#"{{"type":"FeatureCollection",{crs}"features":[{{"type":"Feature","properties":{{"nom":"Apt"}},"geometry":{geometry}}}]}}"#
        )
    }

    const POINT: &str = r#"{"type":"Point","coordinates":[5.4,43.9,221.0]}"#;

    #[test]
    fn reads_every_kind_of_geometry() {
        let text = r#"{"type":"GeometryCollection","geometries":[
            {"type":"Point","coordinates":[1,2]},
            {"type":"MultiPoint","coordinates":[[1,2],[3,4]]},
            {"type":"LineString","coordinates":[[1,2],[3,4]]},
            {"type":"MultiLineString","coordinates":[[[1,2],[3,4]],[[5,6],[7,8]]]},
            {"type":"Polygon","coordinates":[[[0,0],[9,0],[9,9],[0,0]],[[4,1],[5,1],[5,2],[4,1]]]},
            {"type":"MultiPolygon","coordinates":[[[[0,0],[1,0],[1,1],[0,0]]],[[[2,2],[3,2],[3,3],[2,2]]]]}
        ]}"#;
        let data = read_text(text).unwrap().data;
        assert_eq!((data.features, data.points.len()), (1, 3));
        assert_eq!((data.lines.len(), data.polygons.len()), (3, 3));
        assert_eq!(data.polygons[0].len(), 2, "le trou est gardé");
        assert_eq!(data.kind(), Some(GeometryKind::Mixed));
    }

    #[test]
    fn tolerates_what_other_software_writes() {
        let text = format!("\u{feff}{}", collection("", POINT));
        assert_eq!(read_text(&text).unwrap().data.points, [[5.4, 43.9]]);
        for name in [
            "urn:ogc:def:crs:OGC:1.3:CRS84",
            "EPSG:4326",
            "urn:ogc:def:crs:EPSG::4171",
        ] {
            let crs = format!(r#""crs":{{"type":"name","properties":{{"name":"{name}"}}}},"#);
            assert!(read_text(&collection(&crs, POINT)).is_ok(), "{name}");
        }
    }

    #[test]
    fn counts_features_without_geometry() {
        let text = r#"{"type":"FeatureCollection","features":[
            {"type":"Feature","properties":null,"geometry":null},
            {"type":"Feature","properties":null,"geometry":{"type":"Point","coordinates":[1,2]}}]}"#;
        let data = read_text(text).unwrap().data;
        assert_eq!((data.features, data.points.len()), (2, 1));
    }

    #[test]
    fn recognises_the_coordinate_system() {
        let lambert = r#"{"type":"Point","coordinates":[892390.2,6313510.1]}"#;
        let crs = |name: &str, geometry: &str| {
            let declared = match name {
                "" => String::new(),
                _ => format!(r#""crs":{{"type":"name","properties":{{"name":"{name}"}}}},"#),
            };
            let dataset = read_text(&collection(&declared, geometry)).unwrap();
            dataset.crs.map(Crs::code)
        };
        assert_eq!(crs("", POINT), Some(4326));
        assert_eq!(crs("urn:ogc:def:crs:EPSG::2154", lambert), Some(2154));
        assert_eq!(crs("EPSG:3944", lambert), Some(3944));
        // À demander : rien d'annoncé, annonce fausse, ou système inconnu.
        assert_eq!(crs("", lambert), None);
        assert_eq!(crs("EPSG:4326", lambert), None);
        assert_eq!(crs("ESRI:102110", lambert), None);
        assert_eq!(
            read_text(&collection("\"crs\":{},", POINT)).unwrap().crs,
            None
        );
        assert!(
            read_text(&collection("\"crs\":null,", POINT))
                .unwrap()
                .crs
                .is_some()
        );
    }

    #[test]
    fn explains_why_a_file_cannot_be_opened() {
        for text in [
            "",
            "{",
            r#"{"type":"Topology"}"#,
            r#"{"type":"Point","coordinates":["a","b"]}"#,
        ] {
            assert_eq!(read_text(text), Err(ReadError::Content), "{text}");
        }
        let nothing = r#"{"type":"FeatureCollection","features":[]}"#;
        assert_eq!(read_text(nothing), Err(ReadError::Empty));

        let folder = tempfile::tempdir().unwrap();
        let path = |name: &str| folder.path().join(name);
        assert_eq!(read_file(&path("absent.geojson")), Err(ReadError::File));
        assert_eq!(read_file(&path("routes.shp")), Err(ReadError::Format));
        fs::write(path("latin.json"), [0x7b, 0xe9]).unwrap();
        assert_eq!(read_file(&path("latin.json")), Err(ReadError::Content));
        fs::write(path("Points.GeoJSON"), collection("", POINT)).unwrap();
        assert_eq!(read_file(&path("Points.GeoJSON")).unwrap().data.features, 1);
    }
}
