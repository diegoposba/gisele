//! Cœur de Gisèle : données et état, sans dépendance à Tauri ni au rendu.

pub mod area;
pub mod block;
pub mod camera;
pub mod center;
pub mod circles;
pub mod classes;
pub mod crs;
pub mod density;
pub mod grid;
pub mod hexagons;
pub mod labels;
pub mod layer;
pub mod pick;
pub mod projection;
pub mod seen;
pub mod strands;
pub mod style;
pub mod tile;
mod wkt;

use serde::Serialize;

/// Identité de l'application, transmise à l'interface.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: &'static str,
    pub version: &'static str,
}

impl AppInfo {
    pub const fn current() -> Self {
        Self {
            name: "Gisèle",
            version: env!("CARGO_PKG_VERSION"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// L'interface lit ces champs par leur nom : ce test fige le contrat.
    #[test]
    fn app_info_matches_what_the_interface_reads() {
        let json = serde_json::to_value(AppInfo::current()).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "name": "Gisèle", "version": env!("CARGO_PKG_VERSION") })
        );
    }
}
