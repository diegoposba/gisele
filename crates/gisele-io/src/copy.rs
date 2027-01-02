//! Copie locale des entités d'un service, dans un GeoPackage. Gisèle la relit ensuite comme tout
//! autre fichier, et n'importe quel logiciel de cartographie aussi.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use gisele_core::crs::Crs;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, params, params_from_iter};

use crate::geopackage::{KEY, quoted};
use crate::wfs::Entity;
use crate::{ReadError, Value};

/// Nom de la seule couche du fichier.
const TABLE: &str = "entites";
/// Colonne des géométries. Un attribut peut porter un nom plus courant.
const SHAPE: &str = "gisele_forme";
/// Entités écrites à la fois. Les premières donnent son type à chaque colonne.
const BATCH: usize = 500;

pub(crate) struct Copy {
    base: Connection,
    /// Où il s'écrit, puis son vrai nom une fois complet.
    draft: PathBuf,
    path: PathBuf,
    /// Celles qui attendent d'être écrites.
    waiting: Vec<Entity>,
    /// Rang de chaque attribut dans la table.
    ranks: HashMap<String, usize>,
    insert: String,
    count: usize,
    extent: Option<[f64; 4]>,
    /// Type de géométrie, tant qu'il n'y en a qu'un.
    kind: Option<&'static str>,
}

impl Copy {
    pub fn create(path: &Path) -> Result<Self, ReadError> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(|_| ReadError::File)?;
        }
        let draft = path.with_extension("part");
        let _ = fs::remove_file(&draft);
        let base = Connection::open(&draft)?;
        // Un fichier incomplet est jeté : inutile de le protéger d'une coupure.
        base.execute_batch(
            "PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF;
             PRAGMA application_id = 0x47504B47; PRAGMA user_version = 10300;
             BEGIN;
             CREATE TABLE gpkg_spatial_ref_sys (srs_name TEXT NOT NULL, srs_id INTEGER PRIMARY KEY,
                 organization TEXT NOT NULL, organization_coordsys_id INTEGER NOT NULL,
                 definition TEXT NOT NULL, description TEXT);
             CREATE TABLE gpkg_contents (table_name TEXT NOT NULL PRIMARY KEY,
                 data_type TEXT NOT NULL, identifier TEXT UNIQUE, description TEXT DEFAULT '',
                 last_change DATETIME NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
                 min_x DOUBLE, min_y DOUBLE, max_x DOUBLE, max_y DOUBLE, srs_id INTEGER);
             CREATE TABLE gpkg_geometry_columns (table_name TEXT NOT NULL, column_name TEXT NOT NULL,
                 geometry_type_name TEXT NOT NULL, srs_id INTEGER NOT NULL, z TINYINT NOT NULL,
                 m TINYINT NOT NULL, PRIMARY KEY (table_name, column_name));
             CREATE TABLE gpkg_ogr_contents (table_name TEXT NOT NULL PRIMARY KEY,
                 feature_count INTEGER);
             INSERT INTO gpkg_spatial_ref_sys VALUES
                 ('Undefined cartesian', -1, 'NONE', -1, 'undefined', NULL),
                 ('Undefined geographic', 0, 'NONE', 0, 'undefined', NULL),
                 ('WGS 84', 4326, 'EPSG', 4326, 'undefined', NULL);",
        )?;
        Ok(Self {
            base,
            draft,
            path: path.to_owned(),
            waiting: Vec::new(),
            ranks: HashMap::new(),
            insert: String::new(),
            count: 0,
            extent: None,
            kind: None,
        })
    }

    pub fn add(&mut self, entity: Entity) -> Result<(), ReadError> {
        self.waiting.push(entity);
        if self.waiting.len() < BATCH {
            return Ok(());
        }
        self.flush()
    }

    fn flush(&mut self) -> Result<(), ReadError> {
        if self.insert.is_empty() {
            self.start()?;
        }
        let waiting = std::mem::take(&mut self.waiting);
        let mut statement = self.base.prepare(&self.insert)?;
        for entity in waiting {
            self.count += 1;
            let shape = entity.shape.and_then(|shape| {
                // En-tête du GeoPackage : version 0, petits nombres d'abord, aucun système.
                let mut bytes = b"GP\0\x01\0\0\0\0".to_vec();
                let written = shape.write(&mut bytes, &mut self.extent)?;
                self.kind = Some(match self.kind {
                    Some(known) if known != written => "GEOMETRY",
                    _ => written,
                });
                Some(bytes)
            });
            let mut row = vec![ValueRef::Null; self.ranks.len() + 2];
            row[0] = ValueRef::Integer(self.count as i64);
            row[1] = shape.as_deref().map_or(ValueRef::Null, ValueRef::Blob);
            for field in &entity.fields {
                // Une colonne apparue après coup n'a pas de place : les services les donnent toutes
                // dès la première entité, même vides.
                if let Some(rank) = self.ranks.get(&field.name) {
                    row[rank + 2] = stored(&field.value);
                }
            }
            statement.execute(params_from_iter(row))?;
        }
        Ok(())
    }

    /// Crée la table, d'après les premières entités.
    fn start(&mut self) -> Result<(), ReadError> {
        let mut columns: Vec<(String, Option<&str>)> = Vec::new();
        for field in self.waiting.iter().flat_map(|entity| &entity.fields) {
            let rank = *self.ranks.entry(field.name.clone()).or_insert_with(|| {
                columns.push((field.name.clone(), None));
                columns.len() - 1
            });
            let kind = &mut columns[rank].1;
            *kind = match (*kind, kind_of(&field.value)) {
                (known, None) => known,
                (None, new) => new,
                (Some(a), Some(b)) if a == b => Some(a),
                // Des nombres et du texte : chaque valeur reste comme elle est venue.
                _ => Some("BLOB"),
            };
        }
        // SQLite ne distingue pas les majuscules dans le nom des colonnes.
        let mut met = vec![KEY.to_owned(), SHAPE.to_owned()];
        let mut names = Vec::new();
        for (name, kind) in &columns {
            let mut own = name.clone();
            let mut turn = 2;
            while met.contains(&own.to_lowercase()) {
                own = format!("{name}_{turn}");
                turn += 1;
            }
            met.push(own.to_lowercase());
            names.push(format!("{} {}", quoted(&own), kind.unwrap_or("BLOB")));
        }
        let mut all = vec![
            format!("{KEY} INTEGER PRIMARY KEY"),
            format!("{SHAPE} GEOMETRY"),
        ];
        all.extend(names);
        self.base
            .execute_batch(&format!("CREATE TABLE {TABLE} ({})", all.join(", ")))?;
        let places = vec!["?"; all.len()].join(", ");
        self.insert = format!("INSERT INTO {TABLE} VALUES ({places})");
        Ok(())
    }

    /// Termine le fichier et lui donne son nom. Renvoie le nombre d'entités.
    pub fn finish(mut self, crs: Option<Crs>) -> Result<usize, ReadError> {
        self.flush()?;
        let srs = match crs {
            Some(crs) => {
                let code = i64::from(crs.code());
                self.base.execute(
                    "INSERT OR REPLACE INTO gpkg_spatial_ref_sys
                     VALUES (?1, ?2, 'EPSG', ?2, 'undefined', NULL)",
                    params![crs.name(), code],
                )?;
                code
            }
            None => -1,
        };
        let [x0, y0, x1, y1] = match self.extent {
            Some(extent) => extent.map(Some),
            None => [None; 4],
        };
        self.base.execute(
            "INSERT INTO gpkg_contents (table_name, data_type, identifier, min_x, min_y, max_x,
             max_y, srs_id) VALUES (?1, 'features', ?1, ?2, ?3, ?4, ?5, ?6)",
            params![TABLE, x0, y0, x1, y1, srs],
        )?;
        self.base.execute(
            "INSERT INTO gpkg_geometry_columns VALUES (?1, ?2, ?3, ?4, 0, 0)",
            params![TABLE, SHAPE, self.kind.unwrap_or("GEOMETRY"), srs],
        )?;
        self.base.execute(
            "INSERT INTO gpkg_ogr_contents VALUES (?1, ?2)",
            params![TABLE, self.count as i64],
        )?;
        self.base.execute_batch("COMMIT")?;
        let Self {
            base,
            draft,
            path,
            count,
            ..
        } = self;
        base.close().map_err(|(_, error)| ReadError::from(error))?;
        fs::rename(&draft, &path).map_err(|_| ReadError::File)?;
        Ok(count)
    }

    /// Jette un fichier resté incomplet.
    pub fn discard(path: &Path) {
        let _ = fs::remove_file(path.with_extension("part"));
    }
}

fn kind_of(value: &Value) -> Option<&'static str> {
    match value {
        Value::Empty => None,
        Value::Boolean(_) => Some("BOOLEAN"),
        Value::Number(_) => Some("REAL"),
        Value::Text(_) => Some("TEXT"),
        Value::Binary { .. } => Some("BLOB"),
    }
}

/// Valeur telle que SQLite la range.
fn stored(value: &Value) -> ValueRef<'_> {
    match value {
        Value::Empty | Value::Binary { .. } => ValueRef::Null,
        Value::Boolean(value) => ValueRef::Integer(i64::from(*value)),
        // Un nombre entier s'écrit sans virgule.
        Value::Number(value) if value.fract() == 0.0 && value.abs() < 9e15 => {
            ValueRef::Integer(*value as i64)
        }
        Value::Number(value) => ValueRef::Real(*value),
        Value::Text(text) => ValueRef::Text(text.as_bytes()),
    }
}
