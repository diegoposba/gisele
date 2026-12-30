//! Lecture des données de Gisèle. Tuiles raster en ligne avec leur cache disque, et fichiers vecteur.

mod attributes;
pub mod cache;
mod column;
mod csv;
mod dbf;
mod encoding;
pub mod fetch;
mod filter;
mod geojson;
mod geopackage;
mod join;
pub mod loader;
mod points;
mod query;
mod shapefile;
pub mod vector;
mod wkb;

pub use attributes::{Attributes, Column, Field, Page, Value};
pub use cache::TileCache;
pub use column::{
    ColumnSummary, ColumnValues, Counted, Ranked, firsts, fold, found, same_values, starts_with,
};
pub use csv::{Csv, CsvColumn, CsvSettings, Kind, Separator};
pub use encoding::Encoding;
pub use fetch::{Fetch, FetchError, HttpFetcher, Response};
pub use filter::{Filter, Rule, keep};
pub use join::{Added, Joined, Relation, suggest};
pub use loader::{TileEvent, TileLoader};
pub use points::{Points, Spots};
pub use query::{Query, QueryError};
pub use shapefile::without_companions;
pub use vector::{
    Contents, Dataset, EXTENSIONS, ReadError, Table, read_again, read_file, read_table,
};

use gisele_core::tile::TileId;

/// Adresse d'un service de tuiles. `{z}`, `{x}` et `{y}` sont remplacés.
#[derive(Debug, Clone)]
pub struct TileSource {
    pub url: String,
}

impl TileSource {
    /// Tuiles standard d'OpenStreetMap.
    /// Règles d'usage : <https://operations.osmfoundation.org/policies/tiles/>.
    pub fn openstreetmap() -> Self {
        Self {
            url: "https://tile.openstreetmap.org/{z}/{x}/{y}.png".into(),
        }
    }

    pub fn tile_url(&self, id: TileId) -> String {
        self.url
            .replace("{z}", &id.z.to_string())
            .replace("{x}", &id.x.to_string())
            .replace("{y}", &id.y.to_string())
    }
}
