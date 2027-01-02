//! Lecture des données de Gisèle. Tuiles raster en ligne avec leur cache disque, et fichiers vecteur.

pub mod address;
mod attributes;
pub mod cache;
pub mod catalog;
mod column;
mod connections;
mod copy;
mod csv;
mod dbf;
mod encoding;
pub mod fetch;
mod filter;
mod geojson;
mod geopackage;
mod info;
mod join;
pub mod loader;
mod points;
mod query;
mod shapefile;
pub mod vector;
mod wfs;
mod wkb;
mod wms;
mod wmts;
mod xml;

pub use attributes::{Attributes, Column, Field, Page, Value};
pub use cache::TileCache;
pub use catalog::{Catalog, Offer, Pyramid, Style, System, Unfit, read_catalog};
pub use column::{
    ColumnSummary, ColumnValues, Counted, Ranked, firsts, fold, found, same_values, starts_with,
};
pub use connections::{Connection, read_connections};
pub use csv::{Csv, CsvColumn, CsvSettings, Kind, Separator};
pub use encoding::Encoding;
pub use fetch::{Fetch, FetchError, HttpFetcher, Response};
pub use filter::{Filter, Rule, keep};
pub use info::read_info;
pub use join::{Added, Joined, Relation, suggest};
pub use loader::{Sample, TileEvent, TileLoader, Trouble, sample};
pub use points::{Points, Spots};
pub use query::{Query, QueryError};
pub use shapefile::without_companions;
pub use vector::{
    Contents, Dataset, EXTENSIONS, ReadError, Table, read_again, read_file, read_table,
};
pub use wfs::{Lost, Parts, Wanted, download};

use std::fmt;
use std::sync::Arc;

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
    /// Son propre découpage, s'il en a un : il nomme ses niveaux, et compte parfois les carrés à
    /// partir d'un autre coin.
    pub pyramid: Option<Arc<Pyramid>>,
    /// Adresse où lui demander ce qu'il y a à un endroit.
    pub info: Option<String>,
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
        match &self.pyramid {
            Some(pyramid) => pyramid.fill(&self.url, id),
            None => address::of_tile(&self.url, id),
        }
    }

    /// Adresse où demander ce qu'il y a à un endroit. `place` : en tuiles du niveau 0 de son
    /// découpage ; `pixel` : largeur d'un pixel de l'écran, dans la même unité. `None` : le service
    /// ne sait pas le dire.
    pub fn info_url(&self, place: [f64; 2], pixel: f64) -> Option<String> {
        let (address, pyramid) = (self.info.as_ref()?, self.pyramid.as_ref()?);
        if address.contains(catalog::BOX) {
            let half = pixel * f64::from(info::SIDE) / 2.0;
            let [x, y] = place;
            let sides = pyramid.sides([x - half, y - half, x + half, y + half]);
            return Some(address.replace(catalog::BOX, &sides));
        }
        // Dans un service déjà découpé, l'image qui se voit à ce zoom, et le pixel touché.
        let side = f64::from(pyramid.side);
        let [least, most] = pyramid.tiling()?.zooms.map(f64::from);
        let z = -(pixel * side).log2();
        let z = z.round().clamp(least, most);
        let [x, y] = place.map(|v| v * z.exp2());
        let id = TileId::new(z as u8, x as u32, y as u32);
        let [i, j] = [x, y].map(|v| (v.fract() * side) as u32);
        let address = address.replace("{i}", &i.to_string());
        Some(pyramid.fill(&address.replace("{j}", &j.to_string()), id))
    }
}

impl Pyramid {
    /// Met un carré à sa place dans une adresse.
    fn fill(&self, address: &str, mut id: TileId) -> String {
        let pyramid = self;
        if address.contains(catalog::BOX) {
            let n = f64::from(id.z).exp2();
            let [x, y] = [id.x, id.y].map(f64::from);
            let sides = pyramid.sides([x / n, y / n, (x + 1.0) / n, (y + 1.0) / n]);
            return address.replace(catalog::BOX, &sides);
        }
        let rank = usize::from(id.z.saturating_sub(pyramid.first));
        if let Some([columns, rows]) = pyramid.shifts.get(rank) {
            id.x = id.x.saturating_sub(*columns);
            id.y = id.y.saturating_sub(*rows);
        }
        let level = pyramid.levels.get(rank).map_or("", |name| name);
        address::of_tile(
            &address.replace(catalog::MATRIX, &address::encode(level)),
            id,
        )
    }
}
