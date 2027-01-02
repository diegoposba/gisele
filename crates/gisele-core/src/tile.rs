//! Tuiles (z/x/y, origine en haut à gauche), du découpage du web ou de celui d'un service.

use std::collections::HashMap;
use std::sync::Arc;

use crate::grid::Grid;
use crate::layer::WorldBounds;
use crate::projection::{Projection, lon_lat_to_mercator, mercator_to_lon_lat};

/// Côté d'une tuile, en pixels logiques.
pub const TILE_SIZE: f64 = 256.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TileId {
    pub z: u8,
    pub x: u32,
    pub y: u32,
}

impl TileId {
    pub const fn new(z: u8, x: u32, y: u32) -> Self {
        Self { z, x, y }
    }

    /// Tuile du niveau supérieur qui contient celle-ci.
    pub fn parent(self) -> Option<Self> {
        (self.z > 0).then(|| Self::new(self.z - 1, self.x / 2, self.y / 2))
    }

    /// Les quatre tuiles du niveau inférieur.
    pub fn children(self) -> [Self; 4] {
        let (z, x, y) = (self.z + 1, self.x * 2, self.y * 2);
        [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| Self::new(z, x + dx, y + dy))
    }

    /// Place de cette tuile dans une tuile qui la contient : `[x0, y0, x1, y1]` entre 0 et 1.
    pub fn rect_in(self, ancestor: Self) -> [f32; 4] {
        let n = f64::from(1u32 << (self.z - ancestor.z));
        let x = f64::from(self.x) / n - f64::from(ancestor.x);
        let y = f64::from(self.y) / n - f64::from(ancestor.y);
        [x, y, x + 1.0 / n, y + 1.0 / n].map(|v| v as f32)
    }
}

/// Découpage des images d'un service.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tiling {
    /// Zooms servis, bornes comprises.
    pub zooms: [u8; 2],
    /// Côté des images, en pixels.
    pub side: u32,
    /// Images faites pour les écrans à forte densité : agrandies, leurs textes seraient trop gros.
    pub dense: bool,
    /// Partie où il a des images : ouest, nord, est, sud, en tuiles du niveau 0. `None` : partout.
    pub within: Option<[f64; 4]>,
    /// `None` : le découpage du web.
    pub grid: Option<Grid>,
}

impl Default for Tiling {
    fn default() -> Self {
        Self {
            zooms: [0, 19],
            side: TILE_SIZE as u32,
            dense: false,
            within: None,
            grid: None,
        }
    }
}

impl Tiling {
    /// Niveaux à ajouter au zoom de la carte pour qu'un pixel d'image vaille un pixel de l'écran.
    /// `scale` : pixels de l'écran par pixel logique.
    pub fn shift(&self, scale: f64) -> f64 {
        let shift = scale.log2() - (f64::from(self.side.max(1)) / TILE_SIZE).log2();
        if self.dense { shift.max(0.0) } else { shift }
    }

    /// Vrai si le service a des images dans cette tuile.
    pub(crate) fn reaches(&self, TileId { z, x, y }: TileId) -> bool {
        let n = f64::from(z).exp2();
        let [x0, y0] = [x, y].map(|v| f64::from(v) / n);
        // Un bord commun ne suffit pas.
        let least = 1e-6 / n;
        self.within.is_none_or(|[west, north, east, south]| {
            x0 + 1.0 / n > west + least
                && x0 < east - least
                && y0 + 1.0 / n > north + least
                && y0 < south - least
        })
    }

    /// Tuiles d'où part la recherche de celles que l'on voit, toutes du même niveau.
    pub(crate) fn roots(&self, projection: Projection) -> Vec<TileId> {
        let Some(grid) = &self.grid else {
            return projection.roots().to_vec();
        };
        let z = grid.first();
        let n = f64::from(z).exp2();
        let [west, north, east, south] = self.within.unwrap_or([0.0, 0.0, 1.0, 1.0]);
        let from = |v: f64| (v * n).floor().max(0.0) as u32;
        let to = |v: f64| (v * n).ceil().max(0.0) as u32;
        let rows = from(north)..to(south);
        let all = rows.flat_map(|y| (from(west)..to(east)).map(move |x| TileId::new(z, x, y)));
        let middle = |id: TileId| [id.x, id.y].map(|v| (f64::from(v) + 0.5) / n);
        // Sans limites données, une grille peut déborder largement de là où elle a un sens.
        all.filter(|id| self.within.is_some() || grid.is_sound(middle(*id)))
            .collect()
    }

    /// Largeur d'une tuile du niveau 0 à cet endroit de la carte, le monde mesurant 1.
    pub(crate) fn stretch(&self, projection: Projection, world: [f64; 2]) -> f64 {
        match &self.grid {
            None => projection.stretch(world),
            Some(grid) => {
                let own = grid.stretch(projection, world);
                // Hors du domaine de son système : comme au milieu de ses images.
                let middle = || {
                    let [west, north, east, south] = self.within?;
                    let mut middle = [[(west + east) / 2.0, (north + south) / 2.0]];
                    grid.to_world(projection, &mut middle);
                    grid.stretch(projection, middle[0])
                };
                own.or_else(middle).unwrap_or(1.0)
            }
        }
    }

    /// Tuile à montrer en exemple : celle de ce lieu, à ce zoom de la carte. Si le service n'a rien
    /// là, une tuile au milieu de ce qu'il a, assez large pour en couvrir une bonne part.
    pub fn sample(&self, (lon, lat): (f64, f64), zoom: f64) -> TileId {
        let place = match &self.grid {
            None => Some(lon_lat_to_mercator(lon, lat)),
            Some(grid) => grid.find(lon, lat),
        };
        let [west, north, east, south] = self.within.unwrap_or([0.0, 0.0, 1.0, 1.0]);
        let inside = |[x, y]: &[f64; 2]| {
            self.within.is_none() || (west..east).contains(x) && (north..south).contains(y)
        };
        let (place, level) = match place.filter(inside) {
            Some(place) => {
                let shift = self.grid.map_or(0, |grid| i32::from(grid.like_web(0)));
                (place, zoom.round() as i32 - shift)
            }
            None => {
                let size = (east - west).max(south - north).max(1e-9);
                let middle = [(west + east) / 2.0, (north + south) / 2.0];
                (middle, (-size.log2()).round() as i32)
            }
        };
        let [least, most] = self.zooms.map(i32::from);
        let z = level.clamp(least, most.max(least)) as u8;
        let n = f64::from(z).exp2();
        // Le découpage du web n'a qu'une tuile au niveau 0 ; un autre peut en avoir plusieurs.
        let last = if self.grid.is_none() {
            n - 1.0
        } else {
            f64::MAX
        };
        let [x, y] = place.map(|v| (v * n).floor().clamp(0.0, last) as u32);
        TileId::new(z, x, y)
    }
}

/// Forme d'une tuile sur la carte. Une tuile est droite dans son propre système : sur une carte dans
/// un autre, elle est découpée en facettes, chacune replacée au bon endroit.
#[derive(Debug, Clone, PartialEq)]
pub struct TileShape {
    /// Nombre de facettes par côté : 1 ou un nombre pair, pour pouvoir couper une tuile en quatre.
    pub cells: usize,
    /// Coins des facettes dans le monde, ligne par ligne depuis le nord-ouest.
    pub points: Vec<[f64; 2]>,
    pub bounds: WorldBounds,
    /// Largeur au milieu de la tuile, multipliée par celles qu'il y a de front dans une tuile du
    /// niveau 0. Pour le découpage du web, en Web Mercator : 1.
    pub stretch: f64,
}

impl TileShape {
    pub fn new(projection: Projection, grid: Option<&Grid>, id: TileId) -> Self {
        let straight = match grid {
            Some(grid) => grid.crs.code() == projection.code(),
            None => projection == Projection::WebMercator,
        };
        // Assez de facettes pour que l'écart reste bien inférieur au pixel.
        let cells = match grid.map_or(id.z, |grid| grid.like_web(id.z)) {
            _ if straight => 1,
            0..4 => 16,
            4..7 => 8,
            7..10 => 4,
            _ => 2,
        };
        // Un même bord donne toujours le même nombre : les tuiles voisines se touchent exactement.
        let n = f64::from(id.z).exp2();
        let along = |start: u32, i: usize| (f64::from(start) + i as f64 / cells as f64) / n;
        let mut points: Vec<[f64; 2]> = (0..=cells)
            .flat_map(|j| (0..=cells).map(move |i| [i, j]))
            .map(|[i, j]| [along(id.x, i), along(id.y, j)])
            .collect();
        if let Some(grid) = grid {
            grid.to_world(projection, &mut points);
        } else if !straight {
            for p in &mut points {
                let (lon, lat) = mercator_to_lon_lat(*p);
                *p = [lon, lat];
            }
            projection.place(&mut points);
        }
        let bounds = points.iter().map(|p| WorldBounds::point(*p));
        let middle = &points[cells / 2 * (cells + 1)..][..=cells];
        let widths = middle
            .windows(2)
            .map(|p| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]));
        Self {
            cells,
            stretch: widths.sum::<f64>() * n,
            bounds: bounds
                .reduce(WorldBounds::union)
                .expect("quatre coins au moins"),
            points,
        }
    }
}

/// Formes déjà calculées, pour la projection et le découpage en cours.
#[derive(Debug, Default)]
pub struct TileShapes {
    projection: Projection,
    grid: Option<Grid>,
    shapes: HashMap<TileId, Arc<TileShape>>,
}

impl TileShapes {
    /// Au-delà, on repart de zéro : les recalculer prend quelques millisecondes.
    const LIMIT: usize = 4000;

    pub fn get(
        &mut self,
        projection: Projection,
        grid: Option<Grid>,
        id: TileId,
    ) -> Arc<TileShape> {
        let same = (self.projection, self.grid) == (projection, grid);
        if !same || self.shapes.len() >= Self::LIMIT {
            (self.projection, self.grid) = (projection, grid);
            self.shapes.clear();
        }
        let shape = self.shapes.entry(id);
        shape
            .or_insert_with(|| Arc::new(TileShape::new(projection, grid.as_ref(), id)))
            .clone()
    }
}

/// Image d'une tuile, décodée en RVBA 8 bits (sRGB).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TileImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parent_and_children_agree() {
        let tile = TileId::new(5, 16, 11);
        assert!(tile.children().iter().all(|c| c.parent() == Some(tile)));
        assert_eq!(TileId::new(0, 0, 0).parent(), None);
    }

    #[test]
    fn larger_images_are_taken_less_detailed() {
        let plain = Tiling::default();
        assert_eq!((plain.shift(1.0), plain.shift(2.0)), (0.0, 1.0));
        let large = Tiling { side: 512, ..plain };
        assert_eq!((large.shift(1.0), large.shift(2.0)), (-1.0, 0.0));
        let dense = Tiling {
            dense: true,
            ..large
        };
        assert_eq!((dense.shift(1.0), dense.shift(2.0)), (0.0, 0.0));
    }

    #[test]
    fn rect_in_ancestor() {
        let ancestor = TileId::new(3, 4, 2);
        assert_eq!(ancestor.rect_in(ancestor), [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(TileId::new(4, 9, 4).rect_in(ancestor), [0.5, 0.0, 1.0, 0.5]);
        assert_eq!(
            TileId::new(5, 16, 11).rect_in(ancestor),
            [0.0, 0.75, 0.25, 1.0]
        );
    }
}
