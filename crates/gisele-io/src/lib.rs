//! Lecture des données de Gisèle. Tuiles raster en ligne avec leur cache disque, et fichiers vecteur.

pub mod address;
mod attributes;
pub mod cache;
mod column;
mod connections;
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
pub use connections::{Connection, read_connections};
pub use csv::{Csv, CsvColumn, CsvSettings, Kind, Separator};
pub use encoding::Encoding;
pub use fetch::{Fetch, FetchError, HttpFetcher, Response};
pub use filter::{Filter, Rule, keep};
pub use join::{Added, Joined, Relation, suggest};
pub use loader::{Sample, TileEvent, TileLoader, Trouble, sample};
pub use points::{Points, Spots};
pub use query::{Query, QueryError};
pub use shapefile::without_companions;
pub use vector::{
    Contents, Dataset, EXTENSIONS, ReadError, Table, read_again, read_file, read_table,
};

use std::fmt;

use gisele_core::tile::TileId;

/// Service d'images en ligne, prêt à être interrogé. Ses adresses contiennent les clés : ne jamais
/// les écrire, ni dans un fichier, ni dans un message.
#[derive(Clone, Default, PartialEq)]
pub struct TileSource {
    /// Voir [`address`].
    pub url: String,
    /// Autre service, si celui-ci ne répond pas.
    pub spare: Option<String>,
    /// Page d'où viennent les demandes, si le service veut le savoir.
    pub referer: Option<String>,
    /// Nom et mot de passe.
    pub login: Option<(String, String)>,
    /// Nom du dossier où garder ses images.
    pub folder: String,
    /// Serveur qui vit de dons : on lui en demande peu à la fois.
    pub frail: bool,
}

/// Ses clés ne doivent paraître nulle part.
impl fmt::Debug for TileSource {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_tuple("TileSource").field(&self.folder).finish()
    }
}

impl TileSource {
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            ..Self::default()
        }
    }

    /// Tuiles standard d'OpenStreetMap.
    /// Règles d'usage : <https://operations.osmfoundation.org/policies/tiles/>.
    pub fn openstreetmap() -> Self {
        Self {
            folder: "osm".into(),
            frail: true,
            ..Self::new("https://tile.openstreetmap.org/{z}/{x}/{y}.png")
        }
    }

    pub fn tile_url(&self, id: TileId) -> String {
        address::of_tile(&self.url, id)
    }
}
