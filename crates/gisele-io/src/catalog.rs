//! Ce qu'un service en ligne propose : ses couches, et comment demander leurs images.

use gisele_core::crs::Crs;
use gisele_core::grid::Grid;
use gisele_core::projection::EARTH_CIRCUMFERENCE;
use gisele_core::tile::Tiling;
use serde::{Deserialize, Serialize};

use crate::address::encode;

/// Places du style, du découpage et du niveau dans l'adresse d'une image. Celles du carré sont les
/// mêmes que pour toute adresse : voir [`crate::address`].
pub const STYLE: &str = "{style}";
pub const SET: &str = "{set}";
pub const MATRIX: &str = "{matrix}";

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
    pub keywords: Vec<String>,
    /// Le premier est celui que le service choisit lui-même. Il peut n'y en avoir aucun.
    pub styles: Vec<Style>,
    /// Adresse de ses images, avec la place de chaque chose.
    pub address: String,
    /// Découpages que Gisèle sait lire, le plus utile d'abord.
    pub pyramids: Vec<Pyramid>,
    /// Ce qu'elle couvre : ouest, sud, est, nord, en degrés.
    pub region: Option<[f64; 4]>,
    /// Pourquoi elle ne peut pas être montrée.
    pub trouble: Option<Unfit>,
}

impl Offer {
    /// Adresse de ses images dans un style. Il reste à y mettre le découpage.
    pub fn address(&self, style: &str) -> String {
        self.address.replace(STYLE, &encode(style))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Style {
    pub id: String,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unfit {
    /// Aucun format d'image connu.
    #[serde(rename = "service_format")]
    Format,
    /// Aucun découpage connu : système inconnu, ou niveaux irréguliers.
    #[serde(rename = "service_grid")]
    Grid,
}

/// Découpage d'une couche, du niveau le moins détaillé au plus détaillé.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    /// Nom de chaque niveau servi.
    pub levels: Vec<String>,
    /// Colonnes et rangées à retrancher à chaque niveau, quand le service compte à partir d'un autre
    /// coin. Vide : aucune.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shifts: Vec<[u32; 2]>,
    /// Côté des images, en pixels.
    pub side: u32,
    /// Voir [`Tiling::within`].
    pub within: [f64; 4],
}

impl Pyramid {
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
        let last = usize::from(self.first) + self.levels.len().max(1) - 1;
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
