//! Lecture du GeoPackage : une base SQLite, où chaque couche est une table.
//! Norme : <https://www.geopackage.org/spec/>. Gisèle n'écrit jamais dans le fichier.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use gisele_core::crs::Crs;
use gisele_core::layer::{GeometryKind, VectorData};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, ErrorCode, OpenFlags, OptionalExtension};

use crate::vector::{Dataset, ReadError, Table};
use crate::wkb;

impl From<rusqlite::Error> for ReadError {
    fn from(error: rusqlite::Error) -> Self {
        use ErrorCode::{
            CannotOpen, DatabaseBusy, DatabaseLocked, PermissionDenied, SystemIoFailure,
        };
        match error.sqlite_error_code() {
            Some(
                CannotOpen | DatabaseBusy | DatabaseLocked | PermissionDenied | SystemIoFailure,
            ) => Self::File,
            _ => Self::Content,
        }
    }
}

fn open(path: &Path) -> Result<Connection, ReadError> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    Ok(match resting(path)? {
        Some(address) => Connection::open_with_flags(address, flags | OpenFlags::SQLITE_OPEN_URI)?,
        None => Connection::open_with_flags(path, flags)?,
    })
}

/// QGIS laisse parfois ses fichiers en mode partagé (« WAL ») : SQLite créerait deux fichiers
/// voisins, même pour lire. Si aucun logiciel n'utilise le fichier, donne une adresse qui l'évite.
fn resting(path: &Path) -> Result<Option<String>, ReadError> {
    let mut start = Vec::new();
    let file = File::open(path).map_err(|_| ReadError::File)?;
    file.take(20)
        .read_to_end(&mut start)
        .map_err(|_| ReadError::File)?;
    let shared = start.get(18) == Some(&2);
    let mut journal = path.as_os_str().to_owned();
    journal.push("-wal");
    if !shared || Path::new(&journal).exists() {
        return Ok(None);
    }
    let path = std::path::absolute(path).map_err(|_| ReadError::File)?;
    Ok(path.to_str().map(address))
}

/// Adresse d'un fichier dont SQLite peut supposer qu'il ne change pas.
fn address(path: &str) -> String {
    let path = if cfg!(windows) {
        path.replace('\\', "/")
    } else {
        path.to_owned()
    };
    let mut address = String::from(if path.starts_with('/') {
        "file://"
    } else {
        "file:///"
    });
    for byte in path.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b':' | b'.' | b'-' | b'_' => {
                address.push(byte.into());
            }
            _ => address.push_str(&format!("%{byte:02X}")),
        }
    }
    address + "?immutable=1"
}

/// Couches vecteur du fichier, par ordre alphabétique. Les images et les tables sans géométrie
/// sont ignorées.
pub fn tables(path: &Path) -> Result<Vec<Table>, ReadError> {
    let base = open(path)?;
    let mut statement = base.prepare(
        "SELECT c.table_name, g.geometry_type_name
         FROM gpkg_contents c
         JOIN gpkg_geometry_columns g ON g.table_name = c.table_name COLLATE NOCASE
         WHERE c.data_type = 'features'
         ORDER BY c.table_name COLLATE NOCASE",
    )?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    let mut tables = Vec::new();
    for row in rows {
        let (name, geometry): (String, String) = row?;
        tables.push(Table {
            kind: kind(&geometry),
            features: count(&base, &name)?,
            name,
        });
    }
    if tables.is_empty() {
        return Err(ReadError::Empty);
    }
    Ok(tables)
}

fn kind(geometry: &str) -> Option<GeometryKind> {
    match geometry.to_ascii_uppercase().as_str() {
        "POINT" | "MULTIPOINT" => Some(GeometryKind::Points),
        "LINESTRING" | "MULTILINESTRING" | "CIRCULARSTRING" | "COMPOUNDCURVE" | "CURVE"
        | "MULTICURVE" => Some(GeometryKind::Lines),
        "POLYGON" | "MULTIPOLYGON" | "CURVEPOLYGON" | "SURFACE" | "MULTISURFACE" => {
            Some(GeometryKind::Polygons)
        }
        _ => None,
    }
}

/// Compter parcourt toute la table : on préfère le total que QGIS et GDAL tiennent à jour.
fn count(base: &Connection, table: &str) -> Result<usize, ReadError> {
    let known = base.query_row(
        "SELECT feature_count FROM gpkg_ogr_contents WHERE table_name = ?1 COLLATE NOCASE",
        [table],
        |row| row.get::<_, Option<i64>>(0),
    );
    let count = match known {
        Ok(Some(count)) => count,
        _ => base.query_row(
            &format!("SELECT count(*) FROM {}", quoted(table)),
            [],
            |row| row.get(0),
        )?,
    };
    usize::try_from(count).map_err(|_| ReadError::Content)
}

/// Nom de table ou de colonne, utilisable dans une requête quels que soient ses caractères.
fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Lit toutes les géométries d'une couche.
pub fn read(path: &Path, table: &Table) -> Result<Dataset, ReadError> {
    let base = open(path)?;
    let (column, srs): (String, i64) = base.query_row(
        "SELECT column_name, srs_id FROM gpkg_geometry_columns WHERE table_name = ?1 COLLATE NOCASE",
        [&table.name],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let mut data = VectorData::default();
    let query = format!("SELECT {} FROM {}", quoted(&column), quoted(&table.name));
    let mut statement = base.prepare(&query)?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        data.features += 1;
        match row.get_ref(0)? {
            ValueRef::Null => {}
            ValueRef::Blob(bytes) => wkb::read(geometry(bytes)?, &mut data)?,
            _ => return Err(ReadError::Content),
        }
    }
    Dataset::new(data, find_crs(&base, srs)?)
}

/// Système déclaré par le fichier : son code EPSG ou, à défaut, son nom ou sa description.
fn find_crs(base: &Connection, srs: i64) -> Result<Option<Crs>, ReadError> {
    let declared = base
        .query_row(
            "SELECT organization, organization_coordsys_id, srs_name, definition
             FROM gpkg_spatial_ref_sys WHERE srs_id = ?1",
            [srs],
            |row| {
                let text: Option<String> = row.get(3)?;
                let name: String = row.get(2)?;
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?, name, text))
            },
        )
        .optional()?;
    Ok(declared.and_then(|(organization, code, name, text)| {
        if organization.eq_ignore_ascii_case("EPSG") {
            Crs::from_code(code.try_into().ok()?)
        } else {
            Crs::from_name(&name).or_else(|| Crs::from_wkt(&text?))
        }
    }))
}

/// Géométrie en WKB, sans l'en-tête propre au GeoPackage : « GP », version, options, système,
/// puis une emprise facultative.
fn geometry(bytes: &[u8]) -> Result<&[u8], ReadError> {
    let &[b'G', b'P', _, options, ..] = bytes else {
        return Err(ReadError::Content);
    };
    let envelope = match (options >> 1) & 7 {
        0 => 0,
        1 => 32,
        2 | 3 => 48,
        4 => 64,
        _ => return Err(ReadError::Content),
    };
    bytes.get(8 + envelope..).ok_or(ReadError::Content)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::*;
    use crate::vector::{Contents, read_file, read_table};
    use crate::wkb::tests::{geometry as wkb, numbers};

    /// En-tête petit-boutiste, sans emprise, en Lambert 93.
    fn point(x: f64, y: f64) -> Vec<u8> {
        let srs = 2154i32.to_le_bytes();
        [&b"GP\0\x01"[..], &srs, &wkb(1, &numbers(&[x, y]))].concat()
    }

    /// Fichier d'essai, avec les tables imposées par la norme.
    fn package(name: &str, content: impl FnOnce(&Connection)) -> (tempfile::TempDir, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(name);
        let base = Connection::open(&path).unwrap();
        base.execute_batch(
            "CREATE TABLE gpkg_spatial_ref_sys (srs_name TEXT NOT NULL, srs_id INTEGER PRIMARY KEY,
                organization TEXT NOT NULL, organization_coordsys_id INTEGER NOT NULL,
                definition TEXT NOT NULL, description TEXT);
             INSERT INTO gpkg_spatial_ref_sys VALUES
                ('Undefined cartesian SRS', -1, 'NONE', -1, 'undefined', NULL),
                ('WGS 84 geodetic', 4326, 'EPSG', 4326, '', NULL),
                ('RGF93 v1 / Lambert-93', 2154, 'epsg', 2154, '', NULL),
                ('RGF93 Lambert 93', 100000, 'NONE', 100000, '', NULL);
             CREATE TABLE gpkg_contents (table_name TEXT PRIMARY KEY, data_type TEXT NOT NULL,
                identifier TEXT UNIQUE, srs_id INTEGER);
             CREATE TABLE gpkg_geometry_columns (table_name TEXT PRIMARY KEY, column_name TEXT NOT NULL,
                geometry_type_name TEXT NOT NULL, srs_id INTEGER NOT NULL, z TINYINT, m TINYINT);",
        )
        .unwrap();
        content(&base);
        base.close().unwrap();
        (folder, path)
    }

    fn add(base: &Connection, table: &str, srs: i32, rows: &[Option<Vec<u8>>]) {
        let name = quoted(table);
        base.execute(
            "INSERT INTO gpkg_contents VALUES (?1, 'features', ?1, ?2)",
            (table, srs),
        )
        .unwrap();
        base.execute(
            "INSERT INTO gpkg_geometry_columns VALUES (?1, 'la \"forme\"', 'POINT', ?2, 0, 0)",
            (table, srs),
        )
        .unwrap();
        let columns = "fid INTEGER PRIMARY KEY, \"la \"\"forme\"\"\" BLOB";
        base.execute(&format!("CREATE TABLE {name} ({columns})"), [])
            .unwrap();
        for row in rows {
            base.execute(&format!("INSERT INTO {name} VALUES (NULL, ?1)"), [row])
                .unwrap();
        }
    }

    fn only_layer(path: &Path) -> Dataset {
        match read_file(path).unwrap() {
            Contents::Layer(dataset) => dataset,
            Contents::Tables(tables) => panic!("plusieurs couches : {tables:?}"),
        }
    }

    #[test]
    fn a_single_layer_is_read_at_once() {
        let (_folder, path) = package("Écoles d'Apt.GPKG", |base| {
            let rows = [Some(point(892390.2, 6313510.1)), None];
            add(base, "les \"écoles\"; 2025", 2154, &rows);
            // Ni les images ni les simples tableaux ne sont des couches.
            base.execute_batch(
                "INSERT INTO gpkg_contents VALUES ('photos', 'tiles', 'photos', 3857), ('notes', 'attributes', 'notes', 0);",
            )
            .unwrap();
        });
        let before = fs::read(&path).unwrap();
        let dataset = only_layer(&path);
        assert_eq!(dataset.data.points, [[892390.2, 6313510.1]]);
        assert_eq!(
            dataset.data.features, 2,
            "l'entité sans géométrie est comptée"
        );
        assert_eq!(dataset.crs, Some(Crs::LAMBERT_93));
        assert_eq!(
            fs::read(&path).unwrap(),
            before,
            "le fichier n'est pas modifié"
        );
    }

    #[test]
    fn several_layers_are_listed_then_read_one_by_one() {
        let (_folder, path) = package("ville.gpkg", |base| {
            add(base, "rues", 2154, &[Some(point(3.0, 4.0))]);
            add(
                base,
                "Arbres",
                4326,
                &[Some(point(5.4, 43.9)), Some(point(5.5, 43.8))],
            );
            // Total tenu à jour par GDAL, préféré au comptage.
            base.execute_batch(
                "CREATE TABLE gpkg_ogr_contents (table_name TEXT PRIMARY KEY, feature_count INTEGER);
                 INSERT INTO gpkg_ogr_contents VALUES ('rues', 12), ('Arbres', NULL);",
            )
            .unwrap();
        });
        let Contents::Tables(tables) = read_file(&path).unwrap() else {
            panic!("deux couches");
        };
        let listed: Vec<_> = tables
            .iter()
            .map(|t| (t.name.as_str(), t.features))
            .collect();
        assert_eq!(listed, [("Arbres", 2), ("rues", 12)]);
        assert_eq!(tables[0].kind, Some(GeometryKind::Points));
        let trees = read_table(&path, &tables[0]).unwrap();
        assert_eq!((trees.data.points.len(), trees.crs), (2, Some(Crs::WGS_84)));
        assert_eq!(
            read_table(&path, &tables[1]).unwrap().data.points,
            [[3.0, 4.0]]
        );
    }

    #[test]
    fn recognises_the_coordinate_system() {
        let crs = |srs: i32, x: f64, y: f64| {
            let (_folder, path) = package("a.gpkg", |base| {
                add(base, "a", srs, &[Some(point(x, y))]);
            });
            only_layer(&path).crs.map(Crs::code)
        };
        assert_eq!(crs(4326, 5.4, 43.9), Some(4326));
        assert_eq!(crs(100000, 892390.2, 6313510.1), Some(2154), "par son nom");
        let (_folder, path) = package("a.gpkg", |base| {
            let utm = r#"PROJCS["unknown",GEOGCS["unknown",DATUM["Unknown based on GRS 1980 ellipsoid",SPHEROID["GRS 1980",6378137,298.257222101]],PRIMEM["Greenwich",0],UNIT["degree",0.0174532925199433]],PROJECTION["Transverse_Mercator"],PARAMETER["latitude_of_origin",0],PARAMETER["central_meridian",9],PARAMETER["scale_factor",0.9996],PARAMETER["false_easting",500000],PARAMETER["false_northing",0],UNIT["metre",1]]"#;
            let system = "INSERT INTO gpkg_spatial_ref_sys VALUES ('unknown', 100001, 'NONE', 100001, ?1, NULL)";
            base.execute(system, [utm]).unwrap();
            add(base, "a", 100001, &[Some(point(560000.0, 6300000.0))]);
        });
        let described = only_layer(&path).crs.map(Crs::code);
        assert_eq!(described, Some(25832), "par sa description");
        // À demander : non défini, absent de la table des systèmes, ou annonce fausse.
        assert_eq!(crs(-1, 892390.2, 6313510.1), None);
        assert_eq!(crs(3857, 892390.2, 6313510.1), None);
        assert_eq!(crs(4326, 892390.2, 6313510.1), None);
    }

    #[test]
    fn explains_why_a_file_cannot_be_opened() {
        let empty = package("vide.gpkg", |base| add(base, "a", 2154, &[]));
        assert_eq!(read_file(&empty.1), Err(ReadError::Empty));
        let images = package("images.gpkg", |_| {});
        assert_eq!(read_file(&images.1), Err(ReadError::Empty));
        let damaged = package("casse.gpkg", |base| {
            add(base, "a", 2154, &[Some(b"GP\0\x01".to_vec())]);
        });
        assert_eq!(read_file(&damaged.1), Err(ReadError::Content));

        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("faux.gpkg");
        for content in ["", "pas une base de données", &"x".repeat(5000)] {
            fs::write(&path, content).unwrap();
            assert_eq!(
                read_file(&path),
                Err(ReadError::Content),
                "{}",
                content.len()
            );
        }
        // Une autre base SQLite, sans les tables de la norme.
        fs::remove_file(&path).unwrap();
        let other = Connection::open(&path).unwrap();
        other
            .execute_batch("CREATE TABLE notes (texte TEXT);")
            .unwrap();
        other.close().unwrap();
        assert_eq!(read_file(&path), Err(ReadError::Content));
    }

    /// QGIS laisse souvent les fichiers dans ce mode, où SQLite s'aide de deux fichiers voisins.
    #[test]
    fn leaves_nothing_behind_when_the_file_is_shared() {
        let (folder, path) = package("Partagé à 100 % #1.gpkg", |base| {
            add(base, "a", 2154, &[Some(point(3.0, 4.0))]);
            base.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))
                .unwrap();
        });
        let names = || {
            let mut names: Vec<_> = fs::read_dir(folder.path())
                .unwrap()
                .map(|f| f.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        };
        assert_eq!(names(), ["Partagé à 100 % #1.gpkg"]);
        assert_eq!(only_layer(&path).data.points, [[3.0, 4.0]]);
        assert_eq!(names(), ["Partagé à 100 % #1.gpkg"]);
        // Ouvert ailleurs, avec une modification pas encore reportée dans le fichier principal.
        let other = Connection::open(&path).unwrap();
        other
            .execute("INSERT INTO a VALUES (NULL, ?1)", [point(5.0, 6.0)])
            .unwrap();
        assert_eq!(only_layer(&path).data.points.len(), 2);
    }
}
