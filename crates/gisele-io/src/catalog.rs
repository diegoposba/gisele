//! Ce qu'un service en ligne propose : ses couches, et comment demander leurs images.

use gisele_core::crs::Crs;
use gisele_core::grid::Grid;
use gisele_core::projection::{EARTH_CIRCUMFERENCE, Projection};
use gisele_core::tile::Tiling;
use serde::{Deserialize, Serialize};

use crate::ReadError;
use crate::wfs::Parts;
use crate::xml::Node;

/// Places du style, du découpage et du niveau dans l'adresse d'une image. Celles du carré sont les
/// mêmes que pour toute adresse : voir [`crate::address`].
pub const STYLE: &str = "{style}";
pub const SET: &str = "{set}";
pub const MATRIX: &str = "{matrix}";
/// Place des bords de l'image, pour un service qui dessine ce qu'on lui demande.
pub const BOX: &str = "{bbox}";
/// Niveaux d'un tel service : il n'en a pas lui-même.
const DEPTH: u8 = 22;

/// Lit la liste que donne un service, WMTS, WMS ou WFS. `asked` : l'adresse où elle a été demandée.
pub fn read_catalog(bytes: &[u8], asked: &str) -> Result<Catalog, ReadError> {
    let root = Node::read(bytes)?;
    match &*root.name {
        "Capabilities" => crate::wmts::read(&root, asked),
        "WMS_Capabilities" | "WMT_MS_Capabilities" => crate::wms::read(&root, asked),
        "WFS_Capabilities" => crate::wfs::read(&root, asked),
        _ => Err(ReadError::Content),
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub title: Option<String>,
    /// Qui publie ces couches : la source à citer.
    pub provider: Option<String>,
    pub layers: Vec<Offer>,
}

/// Couche proposée par un service.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    /// Son nom pour le service.
    pub id: String,
    pub title: String,
    pub about: Option<String>,
    /// Titres des groupes dont elle fait partie.
    pub group: Option<String>,
    pub keywords: Vec<String>,
    /// Le premier est celui que le service choisit lui-même. Il peut n'y en avoir aucun.
    pub styles: Vec<Style>,
    /// Adresse de ses images, avec la place de chaque chose.
    pub address: String,
    /// Adresse où demander ce qu'il y a à un endroit, si le service sait le dire.
    pub info: Option<String>,
    /// Découpages que Gisèle sait lire, le plus utile d'abord.
    pub pyramids: Vec<Pyramid>,
    /// Systèmes où demander ses images, si le service les dessine à la demande.
    pub systems: Vec<System>,
    /// Ce qu'elle couvre : ouest, sud, est, nord, en degrés.
    pub region: Option<[f64; 4]>,
    /// Source à citer, si ce n'est pas celle du service.
    pub credit: Option<String>,
    /// Comment demander ses entités, si le service donne des données et non des images.
    pub parts: Option<Parts>,
    /// Pourquoi elle ne peut pas être montrée.
    pub trouble: Option<Unfit>,
}

impl Offer {
    /// Ses découpages : ceux du service, ou les nôtres s'il dessine ce qu'on lui demande. Ils ont
    /// alors la taille de la carte : à un zoom entier, un pixel de l'image en fait un à l'écran.
    pub fn pyramids(&self) -> Vec<Pyramid> {
        let own = self.systems.iter().filter_map(|system| {
            let grid = match Projection::from_code(system.crs) {
                Some(projection) => Grid::of_map(projection)?,
                None => Grid::around(Crs::from_code(system.crs)?, self.region?)?,
            };
            let mut pyramid = Pyramid {
                set: system.name.clone(),
                crs: system.crs,
                corner: grid.corner,
                span: grid.span,
                first: 0,
                levels: Vec::new(),
                depth: DEPTH,
                shifts: Vec::new(),
                north_first: system.north_first,
                side: crate::wms::SIDE,
                within: [0.0, 0.0, 1.0, 1.0],
            };
            let covered = self
                .region
                .and_then(|region| match projection_of(&pyramid) {
                    Some(web) => web.cover(region),
                    None => grid.cover(region),
                });
            if let Some([x0, y0, x1, y1]) = covered {
                // Des symboles dépassent souvent des bords donnés par le service.
                let [dx, dy] = [(x1 - x0) * 0.02, (y1 - y0) * 0.02];
                let limit = |v: f64| v.clamp(0.0, 1.0);
                pyramid.within = [x0 - dx, y0 - dy, x1 + dx, y1 + dy].map(limit);
            }
            let [x0, y0, x1, y1] = pyramid.within;
            (x0 < x1 && y0 < y1).then(|| pyramid.tidy())
        });
        self.pyramids.iter().cloned().chain(own).collect()
    }
}

fn projection_of(pyramid: &Pyramid) -> Option<Grid> {
    pyramid.is_web().then(Grid::web)?
}

/// Système où demander les images d'un service.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct System {
    /// Son nom pour le service.
    pub name: String,
    pub crs: u16,
    /// Il donne le nord avant l'est.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub north_first: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Style {
    pub id: String,
    pub title: Option<String>,
    /// Adresse de l'image de sa légende.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legend: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unfit {
    /// Aucun format d'image connu.
    #[serde(rename = "service_format")]
    Format,
    /// Aucun découpage connu : système inconnu, ou niveaux irréguliers.
    #[serde(rename = "service_grid")]
    Grid,
    /// Le service ne donne pas ses données en GeoJSON.
    #[serde(rename = "service_json")]
    Data,
}

/// Découpage d'une couche, du niveau le moins détaillé au plus détaillé.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pyramid {
    /// Son nom pour le service.
    pub set: String,
    /// Code EPSG de son système.
    pub crs: u16,
    /// Coin nord-ouest et taille des tuiles du niveau 0 : voir [`Grid`].
    pub corner: [f64; 2],
    pub span: [f64; 2],
    /// Numéro du premier niveau servi.
    pub first: u8,
    /// Nom de chaque niveau servi, si le service les nomme.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub levels: Vec<String>,
    /// Nombre de niveaux, sinon.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub depth: u8,
    /// Colonnes et rangées à retrancher à chaque niveau, quand le service compte à partir d'un autre
    /// coin. Vide : aucune.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shifts: Vec<[u32; 2]>,
    /// Voir [`System::north_first`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub north_first: bool,
    /// Côté des images, en pixels.
    pub side: u32,
    /// Voir [`Tiling::within`].
    pub within: [f64; 4],
}

fn is_zero(count: &u8) -> bool {
    *count == 0
}

/// Préférence pour un format. `None` : Gisèle ne sait pas le lire. Le PNG d'abord, pour que ce qui
/// est sous la couche se voie là où elle est vide.
pub(crate) fn rank(format: &str) -> Option<u8> {
    let kind = format.split(';').next()?.trim().to_ascii_lowercase();
    match &*kind {
        // Du JPEG, sauf là où il y a du vide.
        "image/vnd.jpeg-png" => Some(0),
        "image/png" if format.contains(';') => Some(3),
        "image/png" => Some(1),
        "image/webp" => Some(2),
        "image/png8" | "image/png24" | "image/png32" => Some(3),
        "image/jpeg" | "image/jpg" => Some(4),
        _ => None,
    }
}

/// La même chose pour la réponse à un clic : d'abord ce qui sépare le mieux les attributs.
pub(crate) fn info_rank(format: &str) -> Option<u8> {
    let format = format.to_ascii_lowercase();
    match &*format {
        "application/json" | "application/geojson" | "application/geo+json" => Some(0),
        "application/vnd.ogc.gml" => Some(1),
        "text/xml" | "application/xml" => Some(2),
        _ if format.contains("gml") => Some(3),
        "text/plain" => Some(4),
        "text/html" => Some(5),
        _ => None,
    }
}

/// Nombre arrondi à quinze chiffres. Au-delà, il changerait parfois d'un rien en étant écrit dans un
/// fichier puis relu, et la même couche passerait pour une autre.
fn tidy(value: f64) -> f64 {
    format!("{value:.14e}").parse().unwrap_or(value)
}

impl Pyramid {
    pub(crate) fn tidy(mut self) -> Self {
        self.corner = self.corner.map(tidy);
        self.span = self.span.map(tidy);
        self.within = self.within.map(tidy);
        self
    }

    /// Bords d'une partie de ce découpage, en tuiles du niveau 0, dans l'ordre que veut le service.
    pub(crate) fn sides(&self, [x0, y0, x1, y1]: [f64; 4]) -> String {
        let east = |x: f64| self.corner[0] + x * self.span[0];
        let north = |y: f64| self.corner[1] - y * self.span[1];
        let [west, south, east, north] = [east(x0), north(y1), east(x1), north(y0)];
        if self.north_first {
            format!("{south},{west},{north},{east}")
        } else {
            format!("{west},{south},{east},{north}")
        }
    }

    fn grid(&self) -> Option<Grid> {
        Some(Grid {
            crs: Crs::from_code(self.crs)?,
            corner: self.corner,
            span: self.span,
        })
    }

    /// Vrai si c'est celui du web.
    pub fn is_web(&self) -> bool {
        let half = EARTH_CIRCUMFERENCE / 2.0;
        let near = |a: f64, b: f64| (a - b).abs() < 1.0;
        self.crs == 3857
            && near(self.corner[0], -half)
            && near(self.corner[1], half)
            && self.span.iter().all(|span| near(*span, 2.0 * half))
    }

    /// `None` : son système est inconnu.
    pub fn tiling(&self) -> Option<Tiling> {
        let count = self.levels.len().max(self.depth.into()).max(1);
        let last = usize::from(self.first) + count - 1;
        Some(Tiling {
            zooms: [self.first, u8::try_from(last).ok()?],
            side: self.side,
            dense: false,
            within: Some(self.within),
            grid: if self.is_web() {
                None
            } else {
                Some(self.grid()?)
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pyramid_reads_back_as_it_was_written() {
        // Un peu de tout, dont des nombres qui changeaient d'un rien.
        for k in 1..2000 {
            let odd = 1.0 / f64::from(k);
            let pyramid = Pyramid {
                set: "L93".into(),
                crs: 2154,
                corner: [-378_305.81 * odd, 12e6 * odd.sqrt()],
                span: [odd * 53_687_091.2, odd * 360.0],
                first: 0,
                levels: Vec::new(),
                depth: 22,
                shifts: Vec::new(),
                north_first: false,
                side: 256,
                within: [0.374_926_024_281_575_2 * odd, odd / 3.0, odd.cbrt(), 1.0],
            };
            let tidy = pyramid.clone().tidy();
            let text = serde_json::to_string(&tidy).unwrap();
            assert_eq!(serde_json::from_str::<Pyramid>(&text).unwrap(), tidy);
            // Sur toute la Terre, c'est bien moins qu'un millimètre.
            assert!((tidy.span[0] - pyramid.span[0]).abs() < 1e-6);
        }
    }
}
