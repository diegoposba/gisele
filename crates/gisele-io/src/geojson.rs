//! Lecture du GeoJSON (RFC 7946) : longitudes et latitudes en degrés.

use std::fs;
use std::path::Path;

use geojson::{Feature, GeoJson, Geometry, GeometryValue, JsonObject, Position as JsonPosition};
use gisele_core::layer::{Position, VectorData};

/// Systèmes en degrés confondus avec le WGS 84 : l'écart est inférieur au mètre
/// (4171 : RGF93, 4258 : ETRS89).
const GEOGRAPHIC_CODES: [&str; 3] = ["4326", "4171", "4258"];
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
    /// Coordonnées dans un autre système que les degrés.
    Crs,
    /// Aucune géométrie.
    Empty,
}

impl ReadError {
    pub fn code(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Format => "format",
            Self::Content => "content",
            Self::Crs => "crs",
            Self::Empty => "empty",
        }
    }
}

/// Extensions reconnues.
pub const EXTENSIONS: [&str; 2] = ["geojson", "json"];

pub fn read_file(path: &Path) -> Result<VectorData, ReadError> {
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

pub fn read_text(text: &str) -> Result<VectorData, ReadError> {
    // Certains logiciels ajoutent cette marque invisible au début du fichier.
    let text = text.trim_start_matches('\u{feff}');
    let json: GeoJson = text.parse().map_err(|_| ReadError::Content)?;
    let mut data = VectorData::default();
    match &json {
        GeoJson::FeatureCollection(collection) => {
            check_crs(collection.foreign_members.as_ref())?;
            for feature in &collection.features {
                add_feature(&mut data, feature)?;
            }
        }
        GeoJson::Feature(feature) => {
            check_crs(feature.foreign_members.as_ref())?;
            add_feature(&mut data, feature)?;
        }
        GeoJson::Geometry(geometry) => {
            check_crs(geometry.foreign_members.as_ref())?;
            data.features = 1;
            add_geometry(&mut data, geometry)?;
        }
    }
    if data.kind().is_none() {
        return Err(ReadError::Empty);
    }
    Ok(data)
}

/// `crs` ne fait plus partie de la norme, mais QGIS et GDAL l'écrivent encore.
fn check_crs(members: Option<&JsonObject>) -> Result<(), ReadError> {
    let Some(crs) = members.and_then(|m| m.get("crs")).filter(|c| !c.is_null()) else {
        return Ok(());
    };
    let name = crs
        .pointer("/properties/name")
        .and_then(|n| n.as_str())
        .ok_or(ReadError::Crs)?;
    // Exemples : « EPSG:2154 », « urn:ogc:def:crs:EPSG::2154 », « urn:ogc:def:crs:OGC:1.3:CRS84 ».
    let code = name.rsplit([':', '/']).next().unwrap_or(name);
    if code.eq_ignore_ascii_case("CRS84") || GEOGRAPHIC_CODES.contains(&code) {
        Ok(())
    } else {
        Err(ReadError::Crs)
    }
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
    let &[lon, lat, ..] = p.as_slice() else {
        return Err(ReadError::Content);
    };
    // Des valeurs trop grandes viennent d'un système en mètres, comme le Lambert 93.
    if lon.abs() > 180.0 + TOLERANCE || lat.abs() > 90.0 + TOLERANCE {
        return Err(ReadError::Crs);
    }
    Ok([lon, lat])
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
        let data = read_text(text).unwrap();
        assert_eq!((data.features, data.points.len()), (1, 3));
        assert_eq!((data.lines.len(), data.polygons.len()), (3, 3));
        assert_eq!(data.polygons[0].len(), 2, "le trou est gardé");
        assert_eq!(data.kind(), Some(GeometryKind::Mixed));
    }

    #[test]
    fn tolerates_what_other_software_writes() {
        let text = format!("\u{feff}{}", collection("", POINT));
        assert_eq!(read_text(&text).unwrap().points, [[5.4, 43.9]]);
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
        let data = read_text(text).unwrap();
        assert_eq!((data.features, data.points.len()), (2, 1));
    }

    #[test]
    fn refuses_projected_coordinates() {
        let declared =
            r#""crs":{"type":"name","properties":{"name":"urn:ogc:def:crs:EPSG::2154"}},"#;
        assert_eq!(read_text(&collection(declared, POINT)), Err(ReadError::Crs));
        let lambert = r#"{"type":"Point","coordinates":[892390.2,6313510.1]}"#;
        assert_eq!(read_text(&collection("", lambert)), Err(ReadError::Crs));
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
        assert_eq!(read_file(&path("Points.GeoJSON")).unwrap().features, 1);
    }
}
