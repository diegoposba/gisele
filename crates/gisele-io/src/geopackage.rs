//! Lecture du GeoPackage : une base SQLite, où chaque couche est une table.
//! Norme : <https://www.geopackage.org/spec/>. Gisèle n'écrit jamais dans le fichier de
//! l'utilisateur, seulement dans ses propres copies : voir [`crate::copy`].

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gisele_core::crs::Crs;
use gisele_core::layer::{GeometryKind, VectorData};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, ErrorCode, OpenFlags, OptionalExtension};

use crate::attributes::{self, Attributes, Page, Value};
use crate::column::{Builder, ColumnValues};
use crate::vector::{Dataset, ReadError, Table};
use crate::wkb;

/// Colonne qui numérote les lignes dans nos copies. Elle ne vient pas des données : elle ne se montre
/// pas.
pub(crate) const KEY: &str = "gisele_rang";
/// Colonne des géométries dans nos copies. Un attribut peut porter un nom plus courant.
pub(crate) const SHAPE: &str = "gisele_forme";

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
pub(crate) fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Lit toutes les géométries d'une couche.
pub fn read(path: &Path, table: &str) -> Result<Dataset, ReadError> {
    let base = open(path)?;
    let (column, srs): (String, i64) = base.query_row(
        "SELECT column_name, srs_id FROM gpkg_geometry_columns WHERE table_name = ?1 COLLATE NOCASE",
        [table],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let mut data = VectorData::default();
    let mut rows_read = Rows {
        path: path.to_owned(),
        table: table.to_owned(),
        geometry: column.clone(),
        key: key(&base, table)?,
        ids: Vec::new(),
    };
    let id = rows_read.key.as_deref().map_or("NULL".into(), quoted);
    let own = column == SHAPE;
    let (column, name) = (quoted(&column), quoted(table));
    let query = format!("SELECT {column}, {id} FROM {name}");
    let mut statement = base.prepare(&query)?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        match row.get_ref(0)? {
            ValueRef::Null => {}
            ValueRef::Blob(bytes) => wkb::read(geometry(bytes)?, &mut data)?,
            _ => return Err(ReadError::Content),
        }
        data.close_feature();
        if rows_read.key.is_some() {
            rows_read.ids.push(row.get(1)?);
        }
    }
    // Un service peut donner un simple tableau : sa copie n'a alors aucune géométrie.
    if own && data.kind().is_none() {
        return Ok(Dataset {
            data,
            attributes: Arc::new(Attributes::Rows(rows_read)),
            crs: None,
            table: Some(table.to_owned()),
        });
    }
    Ok(Dataset {
        table: Some(table.to_owned()),
        ..Dataset::new(data, Attributes::Rows(rows_read), find_crs(&base, srs)?)?
    })
}

/// Colonne qui numérote les lignes. La norme l'impose aux tables, mais pas aux vues.
fn key(base: &Connection, table: &str) -> Result<Option<String>, ReadError> {
    let columns = columns(base, table)?;
    let mut keys = columns.into_iter().filter(|column| column.key);
    let first = keys.next().filter(|_| keys.next().is_none());
    let integer = first.filter(|column| column.kind == "INTEGER");
    Ok(integer.map(|column| column.name))
}

struct Column {
    name: String,
    /// Type déclaré, en majuscules.
    kind: String,
    key: bool,
}

fn columns(base: &Connection, table: &str) -> Result<Vec<Column>, ReadError> {
    let mut statement = base.prepare("SELECT name, type, pk FROM pragma_table_info(?1)")?;
    let columns = statement.query_map([table], |row| {
        Ok(Column {
            name: row.get(0)?,
            kind: row.get::<_, String>(1)?.to_ascii_uppercase(),
            key: row.get::<_, i64>(2)? > 0,
        })
    })?;
    Ok(columns.collect::<Result<_, _>>()?)
}

/// Une colonne de ce type déclaré ne contient que des nombres.
fn is_numeric(kind: &str) -> bool {
    let numbers = ["INT", "REAL", "FLOA", "DOUB", "NUMERIC", "DECIMAL"];
    numbers.iter().any(|number| kind.contains(number))
}

/// SQLite n'a pas de type vrai ou faux : la norme le note sur la colonne.
const BOOLEAN: &str = "BOOLEAN";

/// `boolean` : la colonne ne contient que vrai ou faux.
fn value(content: ValueRef, boolean: bool) -> Value {
    match content {
        ValueRef::Null => Value::Empty,
        ValueRef::Integer(value) if boolean => Value::Boolean(value != 0),
        ValueRef::Integer(value) => Value::integer(value),
        ValueRef::Real(value) => Value::Number(value),
        ValueRef::Text(text) => Value::Text(String::from_utf8_lossy(text).into_owned()),
        ValueRef::Blob(bytes) => Value::Binary { size: bytes.len() },
    }
}

/// Lignes d'une couche, à relire dans le fichier.
#[derive(Debug, Clone, PartialEq)]
pub struct Rows {
    path: PathBuf,
    table: String,
    /// Colonne des géométries, qui n'est pas un attribut.
    geometry: String,
    key: Option<String>,
    /// Numéro de la ligne de chaque entité, si une colonne les numérote.
    ids: Vec<i64>,
}

impl Rows {
    pub fn page(&self, features: &[usize]) -> Result<Page, ReadError> {
        let base = open(&self.path)?;
        let declared = columns(&base, &self.table)?;
        let kind = |name: &str| {
            let mut columns = declared.iter();
            let found = columns.find(|column| column.name == name);
            found.map_or("", |column| column.kind.as_str())
        };
        let (table, key) = (quoted(&self.table), self.key.as_deref().map(quoted));
        // Une vue n'a pas de numéros de ligne, mais ses lignes gardent leur ordre tant que le
        // fichier ne change pas.
        let place = match &key {
            Some(key) => format!("WHERE {key} = ?1 LIMIT ?2"),
            None => "LIMIT ?2 OFFSET ?1".into(),
        };
        let mut statement = base.prepare(&format!("SELECT * FROM {table} {place}"))?;
        let names = statement.column_names().map(String::from);
        let kept: Vec<(usize, String)> = (names.enumerate())
            .filter(|(_, name)| !name.eq_ignore_ascii_case(&self.geometry) && name != KEY)
            .collect();
        let boolean: Vec<bool> = (kept.iter())
            .map(|(_, name)| kind(name) == BOOLEAN)
            .collect();
        let mut rows = Vec::with_capacity(features.len());
        // Sans numéros, atteindre une ligne oblige à parcourir les précédentes : celles qui se
        // suivent sont lues d'un coup.
        let runs = features.chunk_by(|a, b| key.is_none() && a + 1 == *b);
        for run in runs {
            let first = match &key {
                Some(_) => *self.ids.get(run[0]).ok_or(ReadError::Content)?,
                None => run[0] as i64,
            };
            let mut found = statement.query([first, run.len() as i64])?;
            for _ in run {
                let row = found.next()?.ok_or(ReadError::Changed)?;
                let values = (kept.iter().zip(&boolean))
                    .map(|((rank, _), boolean)| Ok(value(row.get_ref(*rank)?, *boolean)));
                rows.push(values.collect::<Result<_, ReadError>>()?);
            }
        }
        let columns = kept.into_iter().map(|(_, name)| attributes::Column {
            numeric: is_numeric(kind(&name)),
            name,
        });
        Ok(Page {
            columns: columns.collect(),
            rows,
        })
    }

    /// Une colonne entière.
    pub fn column(&self, name: &str, features: usize) -> Result<Option<ColumnValues>, ReadError> {
        let base = open(&self.path)?;
        let declared = columns(&base, &self.table)?;
        // SQLite prendrait un nom inconnu pour un texte : on vérifie d'abord qu'il existe.
        let mut found = (declared.iter().enumerate()).filter(|(_, column)| column.name == name);
        let Some((rank, column)) = found.next() else {
            return Ok(None);
        };
        let table = quoted(&self.table);
        // Une vue ne garde son ordre que si on lui demande la même chose que pour ses lignes.
        let (query, rank) = match self.key.as_deref().map(quoted) {
            Some(key) => {
                let column = quoted(name);
                (
                    format!("SELECT {key}, {column} FROM {table} ORDER BY {key}"),
                    1,
                )
            }
            None => (format!("SELECT * FROM {table}"), rank),
        };
        let mut statement = base.prepare(&query)?;
        let mut rows = statement.query([])?;
        let mut builder = Builder::default();
        let mut count = 0;
        while let Some(row) = rows.next()? {
            // Des lignes ajoutées ou retirées : les suivantes seraient celles d'autres entités.
            if self.key.is_some() && self.ids.get(count) != Some(&row.get(0)?) {
                return Err(ReadError::Changed);
            }
            let code = match row.get_ref(rank)? {
                ValueRef::Text(text) => builder.text(&String::from_utf8_lossy(text)),
                other => builder.code(&value(other, column.kind == BOOLEAN)),
            };
            builder.push(code);
            count += 1;
        }
        if count != features {
            return Err(ReadError::Changed);
        }
        Ok(Some(builder.finish(is_numeric(&column.kind), features)))
    }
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

    use super::*;
    use crate::attributes::Field;
    use crate::csv::CsvSettings;
    use crate::vector::{Contents, read_again, read_file, read_table};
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

    /// Un projet garde le nom de la couche : elle se retrouve même si d'autres s'ajoutent.
    #[test]
    fn a_layer_is_read_again_by_its_name() {
        let again = |path: &Path, table| read_again(path, table, &CsvSettings::default());
        let (_folder, path) = package("ville.gpkg", |base| {
            add(base, "rues", 2154, &[Some(point(1.0, 2.0))]);
        });
        let first = only_layer(&path);
        assert_eq!(first.table.as_deref(), Some("rues"));
        assert_eq!(again(&path, Some("rues")).unwrap(), first);
        let base = Connection::open(&path).unwrap();
        add(&base, "arbres", 2154, &[Some(point(3.0, 4.0))]);
        drop(base);
        assert_eq!(again(&path, Some("rues")).unwrap(), first);
        for absent in [Some("parcs"), None] {
            assert_eq!(again(&path, absent), Err(ReadError::Content));
        }
        let gone = path.with_file_name("absent.gpkg");
        assert_eq!(again(&gone, Some("rues")), Err(ReadError::File));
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

    #[test]
    fn attributes_are_read_back_from_the_file() {
        let (_folder, path) = package("écoles.gpkg", |base| {
            let rows = [Some(point(1.0, 2.0)), None, Some(point(3.0, 4.0))];
            add(base, "écoles", 2154, &rows);
            base.execute_batch(
                "ALTER TABLE écoles ADD COLUMN \"Nom d'usage\" TEXT;
                 ALTER TABLE écoles ADD COLUMN ouverte BOOLEAN;
                 ALTER TABLE écoles ADD COLUMN surface REAL;
                 ALTER TABLE écoles ADD COLUMN photo BLOB;
                 UPDATE écoles SET fid = fid * 10;
                 UPDATE écoles SET \"Nom d'usage\" = 'Élémentaire', ouverte = 1, surface = 12.5,
                    photo = x'0102' WHERE fid = 30;",
            )
            .unwrap();
        });
        let attributes = only_layer(&path).attributes;
        let field = |name: &str, value| Field {
            name: name.into(),
            value,
        };
        let expected = |values: [Value; 5]| {
            let names = ["fid", "Nom d'usage", "ouverte", "surface", "photo"];
            let fields = names.iter().zip(values);
            fields.map(|(name, value)| field(name, value)).collect()
        };
        let whole = expected([
            Value::Number(30.0),
            Value::Text("Élémentaire".into()),
            Value::Boolean(true),
            Value::Number(12.5),
            Value::Binary { size: 2 },
        ]);
        assert_eq!(attributes.read(2), Ok(whole));
        let [none, photo, end, last] = [const { Value::Empty }; 4];
        let empty = expected([Value::Number(20.0), none, photo, end, last]);
        assert_eq!(attributes.read(1), Ok(empty));
        let page = attributes.page(&[2, 0]).unwrap();
        let numeric: Vec<_> = page.columns.iter().map(|c| c.numeric).collect();
        assert_eq!(numeric, [true, false, false, true, false]);
        let first: Vec<_> = page.rows.iter().map(|row| row[0].clone()).collect();
        assert_eq!(first, [Value::Number(30.0), Value::Number(10.0)]);
        // Une colonne entière dit la même chose que les lignes, même avec un index.
        let base = Connection::open(&path).unwrap();
        base.execute_batch("CREATE INDEX rapide ON écoles (surface DESC);")
            .unwrap();
        base.close().unwrap();
        let rows = attributes.page(&[0, 1, 2]).unwrap().rows;
        for (rank, name) in page.columns.iter().enumerate() {
            let column = attributes.column(&name.name, 3).unwrap().unwrap();
            assert_eq!(column.numeric, name.numeric);
            assert!((0..3).all(|f| *column.value(f) == rows[f][rank]));
        }
        assert_eq!(attributes.column("absente", 3), Ok(None));

        // Modifié entre-temps : la bonne ligne est retrouvée par son numéro, ou plus du tout.
        let base = Connection::open(&path).unwrap();
        base.execute("DELETE FROM écoles WHERE fid = 20", [])
            .unwrap();
        base.close().unwrap();
        assert_eq!(attributes.read(2).unwrap()[0].value, Value::Number(30.0));
        assert_eq!(attributes.read(1), Err(ReadError::Changed));
        assert_eq!(attributes.column("fid", 3), Err(ReadError::Changed));
        fs::remove_file(&path).unwrap();
        assert_eq!(attributes.read(2), Err(ReadError::File));
    }

    #[test]
    fn a_view_has_attributes_too() {
        let (_folder, path) = package("vue.gpkg", |base| {
            add(
                base,
                "arbres",
                2154,
                &[Some(point(1.0, 2.0)), Some(point(3.0, 4.0))],
            );
            base.execute_batch(
                "UPDATE gpkg_contents SET table_name = 'vue';
                 UPDATE gpkg_geometry_columns SET table_name = 'vue';
                 CREATE VIEW vue AS SELECT 'chêne n° ' || fid AS essence, * FROM arbres;",
            )
            .unwrap();
        });
        let attributes = only_layer(&path).attributes;
        let fields = attributes.read(1).unwrap();
        assert_eq!(fields[0].value, Value::Text("chêne n° 2".into()));
        assert_eq!(fields.len(), 2);
        let both = attributes.page(&[0, 1]).unwrap().rows;
        let apart = attributes.page(&[1, 0]).unwrap().rows;
        assert_eq!(both, [apart[1].clone(), apart[0].clone()]);
        let kinds = attributes.column("essence", 2).unwrap().unwrap();
        assert_eq!([kinds.value(0), kinds.value(1)], [&both[0][0], &both[1][0]]);
        assert_eq!(attributes.page(&[1, 2]), Err(ReadError::Changed));
    }
}
