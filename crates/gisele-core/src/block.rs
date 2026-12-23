//! Volumes simples : des blocs droits posés au sol.

use crate::camera::lon_lat_to_world;

/// Circonférence de la Terre retenue par Web Mercator, en mètres.
const EARTH_CIRCUMFERENCE: f64 = 40_075_016.685_578_5;

/// Bloc dans le carré unité Web Mercator ; la hauteur utilise la même unité.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Block {
    pub min: [f64; 2],
    pub max: [f64; 2],
    pub height: f64,
    pub color: [u8; 3],
}

/// Bloc en pixels logiques, relatif au centre de la vue.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalBlock {
    pub min: [f64; 2],
    pub max: [f64; 2],
    pub height: f64,
    pub color: [u8; 3],
}

impl Block {
    /// Bloc carré centré sur un lieu, dimensions en mètres.
    pub fn new(center: (f64, f64), side: f64, height: f64, color: [u8; 3]) -> Self {
        let (lon, lat) = center;
        // Web Mercator agrandit les distances loin de l'équateur.
        let meter = 1.0 / (EARTH_CIRCUMFERENCE * lat.to_radians().cos());
        let [x, y] = lon_lat_to_world(lon, lat);
        let half = side / 2.0 * meter;
        Self {
            min: [x - half, y - half],
            max: [x + half, y + half],
            height: height * meter,
            color,
        }
    }
}

/// Centre des volumes de démonstration, à Paris.
pub const DEMO_CENTER: (f64, f64) = (2.3522, 48.8566);

/// Neuf blocs aux dimensions inventées, pour vérifier que l'avant cache l'arrière.
pub fn demo_blocks() -> Vec<Block> {
    const HEIGHTS: [[f64; 3]; 3] = [
        [60.0, 180.0, 90.0],
        [140.0, 40.0, 120.0],
        [30.0, 100.0, 70.0],
    ];
    const COLORS: [[u8; 3]; 3] = [[200, 134, 60], [122, 142, 104], [168, 84, 60]];
    /// Écart entre deux blocs, en degrés de longitude (environ 95 m à Paris).
    const STEP: f64 = 0.0013;
    let mut blocks = Vec::new();
    for (row, heights) in HEIGHTS.iter().enumerate() {
        for (column, height) in heights.iter().enumerate() {
            let lon = DEMO_CENTER.0 + (column as f64 - 1.0) * STEP;
            // Le même écart en mètres demande moins de degrés de latitude.
            let lat_step = STEP * DEMO_CENTER.1.to_radians().cos();
            let lat = DEMO_CENTER.1 - (row as f64 - 1.0) * lat_step;
            let color = COLORS[(row + column) % 3];
            blocks.push(Block::new((lon, lat), 60.0, *height, color));
        }
    }
    blocks
}
