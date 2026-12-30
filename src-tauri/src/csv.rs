//! Réglages d'un tableau CSV : ce que chacun donnerait, avant de le choisir.

use gisele_io::{Csv, CsvColumn, CsvSettings, Encoding, Separator, Value};
use serde::Serialize;

use crate::layers::{LayerInfo, guard};
use crate::table::shorten;

/// Lignes montrées.
const ROWS: usize = 8;

/// Début du tableau, lu avec certains réglages.
#[derive(Debug, Serialize)]
pub struct Preview {
    settings: CsvSettings,
    /// Choisis ou reconnus.
    separator: Separator,
    encoding: Encoding,
    columns: Vec<CsvColumn>,
    rows: Vec<Vec<Value>>,
}

/// `settings` : à essayer. `None` : ceux du tableau.
pub fn preview(layer: &LayerInfo, settings: Option<CsvSettings>) -> Result<Preview, &'static str> {
    let settings = settings.unwrap_or_else(|| layer.source.csv.clone());
    let csv = guard(|| Csv::open(&layer.source.path, &settings))?;
    let first: Vec<usize> = (0..csv.count().min(ROWS)).collect();
    let rows = guard(|| csv.page(&first))?.rows.into_iter();
    Ok(Preview {
        settings,
        separator: csv.separator,
        encoding: csv.encoding,
        columns: csv.columns,
        rows: rows
            .map(|row| row.into_iter().map(shorten).collect())
            .collect(),
    })
}
