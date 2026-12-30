//! Recherche des entités d'une couche sous un point de l'écran.
//!
//! Les groupes d'entités voisines, formés pour le dessin, servent d'index : seuls ceux qui
//! passent sous le point sont examinés, avec les géométries exactes du fichier.

use std::collections::HashSet;
use std::panic::resume_unwind;
use std::thread;

use crate::camera::{Camera, FixedArea, Viewport};
use crate::circles::{Circles, Share, pixels};
use crate::crs::{Placed, Placer};
use crate::layer::{Shape, VectorData};
use crate::projection::Projection;
use crate::style::LayerStyle;

/// Écart toléré autour d'un trait ou d'un point, en pixels : viser juste serait pénible.
const MARGIN: f64 = 4.0;
/// Cercles examinés d'un coup.
const BATCH: usize = 16384;

/// Entités voisines, d'un même type.
#[derive(Debug, Clone, PartialEq)]
pub struct PickGroup {
    pub shape: Shape,
    pub area: FixedArea,
    /// Rangs de leurs géométries dans la couche.
    pub members: Vec<u32>,
}

/// Index d'une couche, pour la projection de la carte où elle est placée.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PickIndex {
    pub projection: Projection,
    pub groups: Vec<PickGroup>,
}

/// Point de l'écran, vu depuis la carte.
#[derive(Debug, Clone, Copy)]
pub struct Spot {
    camera: Camera,
    view: Viewport,
    screen: [f64; 2],
    /// D'est en ouest, sur la copie du monde que l'on vise.
    copy: f64,
    world: [f64; 2],
    projection: Projection,
    /// Dans le monde, un pixel vers la droite, puis un pixel vers le bas. En 3D, ils dépendent de
    /// l'endroit.
    steps: [[f64; 2]; 2],
}

impl Spot {
    pub fn new(camera: &Camera, view: Viewport, [x, y]: [f64; 2]) -> Self {
        let mut world = camera.screen_to_world(view, [x, y]);
        let steps = [[x + 1.0, y], [x, y + 1.0]].map(|next| {
            let next = camera.screen_to_world(view, next);
            [next[0] - world[0], next[1] - world[1]]
        });
        let copy = world[0];
        if camera.projection.repeats() {
            world[0] = world[0].rem_euclid(1.0);
        }
        Self {
            camera: *camera,
            view,
            screen: [x, y],
            copy,
            world,
            projection: camera.projection,
            steps,
        }
    }

    /// Ce qui l'entoure, jusqu'à cette distance en pixels.
    fn around(&self, reach: f64) -> FixedArea {
        let [right, down] = self.steps;
        let side = |sign: f64| {
            let by = |k: usize| sign * reach * (right[k].abs() + down[k].abs());
            self.projection
                .to_fixed([0, 1].map(|k| self.world[k] + by(k)))
        };
        FixedArea {
            min: side(-1.0),
            max: side(1.0),
        }
    }

    /// Position à l'écran depuis ce point, en pixels. Juste à proximité, même en 3D.
    fn to(&self, world: [f64; 2]) -> [f64; 2] {
        let [[a, c], [b, d]] = self.steps;
        let [x, y] = [0, 1].map(|k| world[k] - self.world[k]);
        let area = a * d - b * c;
        [(d * x - b * y) / area, (a * y - c * x) / area]
    }

    /// Distance à l'écran jusqu'à un lieu, en pixels, même s'il est loin en 3D. Infinie s'il est
    /// derrière l'observateur.
    fn distance(&self, mut world: [f64; 2]) -> f64 {
        if self.projection.repeats() {
            world[0] += (self.copy - world[0]).round();
        }
        let place = self.camera.world_to_screen(self.view, world);
        place.map_or(f64::INFINITY, |[x, y]| {
            (x - self.screen[0]).hypot(y - self.screen[1])
        })
    }
}

/// Tailles d'une couche dont les entités ont chacune la leur.
pub struct Sized<'a> {
    pub circles: &'a Circles,
    /// Diamètre du plus grand cercle, contour compris, en pixels.
    pub largest: f32,
    /// Épaisseur des lignes de chaque entité.
    pub widths: &'a [Share],
    pub widest: f32,
    /// Les polygones se voient sous les cercles.
    pub polygons: bool,
}

impl Sized<'_> {
    /// Rangs des entités dont le cercle est sous un point, le plus petit d'abord, puis celles dont
    /// il est tout près.
    fn pick(&self, spot: &Spot) -> Vec<usize> {
        if self.circles.projection != spot.projection {
            return Vec::new();
        }
        let batches: Vec<_> = self.circles.list.chunks(BATCH).collect();
        let mut found = share(&batches, |circles| {
            let near = circles.iter().filter_map(|circle| {
                let world = spot.projection.fixed_to_world(circle.at);
                let radius = f64::from(pixels(circle.share, self.largest)) / 2.0;
                let gap = (spot.distance(world) - radius).max(0.0);
                (gap <= MARGIN).then_some((gap, circle.owner as usize))
            });
            near.collect()
        });
        // Du dernier dessiné au premier.
        found.reverse();
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.into_iter().map(|(_, owner)| owner).collect()
    }
}

/// Moitié de l'épaisseur d'un trait, ou rayon d'un point.
fn half_width(shape: Shape, style: &LayerStyle) -> f64 {
    let width = match shape {
        Shape::Polygons => style.outline_width,
        Shape::Lines => style.line_width,
        Shape::Points => style.point_size + 2.0 * style.ring_width,
    };
    f64::from(width) / 2.0
}

/// Géométrie sous le point, ou tout près.
struct Found {
    shape: Shape,
    /// Écart en pixels. Nul sur un trait ou un point, et à l'intérieur d'un polygone.
    gap: f64,
    rank: u32,
}

/// Partage un travail entre les cœurs, sauf un, laissé à l'affichage. De très loin, une couche
/// entière tient sous le curseur.
pub(crate) fn share<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> Vec<R> + Sync) -> Vec<R> {
    let cores = thread::available_parallelism().map_or(1, |cores| cores.get() - 1);
    let part = items.len().div_ceil(cores.max(1));
    if items.len() <= 1 {
        return items.iter().flat_map(work).collect();
    }
    thread::scope(|scope| {
        let work = &work;
        let parts: Vec<_> = (items.chunks(part))
            .map(|items| scope.spawn(move || items.iter().flat_map(work).collect::<Vec<R>>()))
            .collect();
        let parts = parts.into_iter();
        parts
            .flat_map(|part| part.join().unwrap_or_else(|panic| resume_unwind(panic)))
            .collect()
    })
}

impl PickIndex {
    /// Rangs des entités sous un point, la mieux placée d'abord. À égalité, c'est celle qui est
    /// dessinée par-dessus les autres. `sized` : si elles ont chacune leur taille, au lieu de celle
    /// du style.
    pub fn pick(
        &self,
        data: &VectorData,
        placer: &Placer,
        spot: &Spot,
        style: &LayerStyle,
        sized: Option<&Sized>,
    ) -> Vec<usize> {
        let half = |shape, rank: Option<u32>| match (shape, sized) {
            (Shape::Lines, Some(sized)) => {
                let owner = rank.and_then(|rank| data.owner(shape, rank as usize));
                let share = owner.map(|owner| sized.widths.get(owner).copied());
                // Le trait le plus épais, si on ne sait pas encore lequel c'est.
                let share = share.map_or(1.0, Option::unwrap_or_default);
                (share != 0.0).then(|| f64::from(pixels(share, sized.widest)) / 2.0)
            }
            _ => Some(half_width(shape, style)),
        };
        let search = |group: &&PickGroup| {
            group.search(data, placer, spot, |rank| half(group.shape, Some(rank)))
        };
        let near = |group: &&PickGroup, reach: f64| group.area.overlaps(spot.around(reach));
        let margin = |shape| half(shape, None).unwrap_or_default() + MARGIN;
        let seen = |group: &&PickGroup| match (group.shape, sized) {
            (Shape::Polygons, Some(sized)) => sized.polygons,
            // Des cercles les remplacent.
            (Shape::Points, Some(_)) => false,
            _ => true,
        };
        let (polygons, others): (Vec<_>, Vec<_>) =
            (self.groups.iter().filter(seen)).partition(|group| group.shape == Shape::Polygons);
        let (under, beside): (Vec<_>, Vec<_>) = (polygons.into_iter())
            .filter(|group| near(group, margin(Shape::Polygons)))
            .partition(|group| near(group, 0.0));
        let others = others.into_iter();
        let others = others.filter(|group| near(group, margin(group.shape)));
        let mut found = share(&others.collect::<Vec<_>>(), search);
        let mut inside = share(&under, search);
        // Près d'une limite, un polygone voisin ne compte pas : seulement s'il n'y a rien dessous.
        if inside.iter().any(|f| f.gap == 0.0) {
            inside.retain(|f| f.gap == 0.0);
        } else {
            inside.extend(share(&beside, search));
        }
        found.extend(inside);
        let above = |shape| match shape {
            Shape::Points => 0,
            Shape::Lines => 1,
            Shape::Polygons => 2,
        };
        found.sort_by(|a, b| {
            let order = above(a.shape).cmp(&above(b.shape));
            order
                .then(a.gap.total_cmp(&b.gap))
                .then(b.rank.cmp(&a.rank))
        });
        let mut seen = HashSet::new();
        let circles = sized.map_or_else(Vec::new, |sized| sized.pick(spot));
        let owners = found.iter();
        let owners = owners.filter_map(|f| data.owner(f.shape, f.rank as usize));
        (circles.into_iter().chain(owners))
            .filter(|owner| seen.insert(*owner))
            .collect()
    }
}

/// Géométries d'un groupe, placées sur la carte.
pub(crate) struct Outlines {
    placed: Vec<Option<Placed>>,
    /// Fin de chaque tracé, et fin des tracés de chaque géométrie.
    paths: Vec<usize>,
    ends: Vec<usize>,
}

impl Outlines {
    /// Tracés de chaque géométrie, dans l'ordre du groupe. Un point est un tracé d'une position.
    pub(crate) fn each(
        &self,
    ) -> impl Iterator<Item = impl Iterator<Item = &[Option<Placed>]> + Clone> {
        let start = |ends: &[usize], rank: usize| rank.checked_sub(1).map_or(0, |last| ends[last]);
        (0..self.ends.len()).map(move |rank| {
            let paths = start(&self.ends, rank)..self.ends[rank];
            paths.map(move |path| &self.placed[start(&self.paths, path)..self.paths[path]])
        })
    }
}

impl PickGroup {
    pub(crate) fn outlines(&self, data: &VectorData, placer: &Placer) -> Outlines {
        let mut positions = Vec::new();
        let (mut paths, mut ends) = (Vec::new(), Vec::new());
        for &rank in &self.members {
            let rank = rank as usize;
            match self.shape {
                Shape::Polygons => {
                    for ring in &data.polygons[rank] {
                        positions.extend_from_slice(ring);
                        paths.push(positions.len());
                    }
                }
                Shape::Lines => {
                    positions.extend_from_slice(&data.lines[rank]);
                    paths.push(positions.len());
                }
                Shape::Points => {
                    positions.push(data.points[rank]);
                    paths.push(positions.len());
                }
            }
            ends.push(paths.len());
        }
        Outlines {
            placed: placer.place(&positions),
            paths,
            ends,
        }
    }

    /// `half` : voir [`half_width`], pour chaque géométrie. `None` : elle ne se dessine pas.
    fn search(
        &self,
        data: &VectorData,
        placer: &Placer,
        spot: &Spot,
        half: impl Fn(u32) -> Option<f64>,
    ) -> Vec<Found> {
        let mut found = Vec::new();
        let outlines = self.outlines(data, placer);
        for (&rank, paths) in self.members.iter().zip(outlines.each()) {
            let Some(half) = half(rank) else {
                continue;
            };
            let (mut gap, mut inside) = (f64::INFINITY, false);
            for path in paths {
                let corners = path.iter().flatten();
                let corners: Vec<(Placed, [f64; 2])> =
                    corners.map(|p| (*p, spot.to(p.world))).collect();
                let closed = self.shape == Shape::Polygons;
                let (near, around) = follow(&corners, closed);
                gap = gap.min(near);
                // Un trou fait ressortir du polygone.
                inside ^= around;
            }
            let (gap, reach) = match self.shape {
                Shape::Polygons if inside => (0.0, MARGIN),
                Shape::Polygons => (gap, half + MARGIN),
                Shape::Lines | Shape::Points => ((gap - half).max(0.0), MARGIN),
            };
            if gap <= reach {
                let shape = self.shape;
                found.push(Found { shape, gap, rank });
            }
        }
        found
    }
}

/// Distance entre le point cherché, à l'origine, et ce qui se dessine d'un tracé. Si le tracé est
/// fermé, dit aussi s'il l'entoure.
fn follow(corners: &[(Placed, [f64; 2])], closed: bool) -> (f64, bool) {
    let (mut near, mut inside) = (f64::INFINITY, false);
    let mut side = |(from, a): &(Placed, [f64; 2]), (to, b): &(Placed, [f64; 2])| {
        // Un trait qui longe le bord de la carte n'est pas dessiné.
        if from.beyond & to.beyond == 0 {
            near = near.min(distance(*a, *b));
        }
        let across = (a[1] > 0.0) != (b[1] > 0.0);
        inside ^= across && a[0] - a[1] * (b[0] - a[0]) / (b[1] - a[1]) > 0.0;
    };
    for pair in corners.windows(2) {
        side(&pair[0], &pair[1]);
    }
    if let ([first], _) | ([first, ..], true) = (corners, closed) {
        side(corners.last().unwrap_or(first), first);
    }
    (near, closed && inside)
}

/// Distance entre l'origine et un segment.
fn distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    let [x, y] = [b[0] - a[0], b[1] - a[1]];
    let square = x * x + y * y;
    let along = if square > 0.0 {
        (-(a[0] * x + a[1] * y) / square).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (a[0] + along * x).hypot(a[1] + along * y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::MAX_PITCH;
    use crate::crs::Crs;
    use crate::layer::Position;

    const VIEW: Viewport = Viewport {
        width: 1280.0,
        height: 800.0,
        scale: 1.0,
    };

    /// Un index d'un seul groupe par type, comme pour une petite couche.
    fn index(data: &VectorData, placer: &Placer) -> PickIndex {
        let projection = placer.target();
        let all = |shape, count: usize, positions: Vec<Position>| {
            let placed = placer.place(&positions).into_iter().flatten();
            let areas = placed.map(|p| FixedArea::point(projection.to_fixed(p.world)));
            Some(PickGroup {
                shape,
                area: areas.reduce(FixedArea::union)?,
                members: (0..count as u32).collect(),
            })
        };
        let (lines, polygons) = (&data.lines, &data.polygons);
        let groups = [
            all(Shape::Points, data.points.len(), data.points.clone()),
            all(Shape::Lines, lines.len(), lines.concat()),
            all(Shape::Polygons, polygons.len(), polygons.concat().concat()),
        ];
        PickIndex {
            projection,
            groups: groups.into_iter().flatten().collect(),
        }
    }

    /// Entités trouvées à quelques pixels d'un lieu.
    fn pick(
        data: &VectorData,
        camera: &Camera,
        (lon, lat): (f64, f64),
        [dx, dy]: [f64; 2],
    ) -> Vec<usize> {
        let placer = Placer::new(Crs::WGS_84, camera.projection);
        let place = camera.projection.to_world(lon, lat);
        let [x, y] = camera.world_to_screen(VIEW, place).unwrap();
        let spot = Spot::new(camera, VIEW, [x + dx, y + dy]);
        let style = LayerStyle::new([0; 3]);
        index(data, &placer).pick(data, &placer, &spot, &style, None)
    }

    fn square(west: f64, south: f64, side: f64) -> Vec<Position> {
        let (east, north) = (west + side, south + side);
        let corners = [[west, south], [east, south], [east, north], [west, north]];
        [corners.as_slice(), &corners[..1]].concat()
    }

    /// Caméras à plat et en 3D, dans chaque projection.
    fn cameras() -> Vec<Camera> {
        let all = [
            Projection::WebMercator,
            Projection::Wgs84,
            Projection::Lambert93,
        ];
        let views = [(0.0, 0.0), (0.7, 0.0), (-2.0, MAX_PITCH)];
        let camera = |(projection, (bearing, pitch))| Camera {
            center: Projection::to_world(projection, 5.45, 43.95),
            zoom: 11.0,
            bearing,
            pitch,
            ..Camera::new(projection)
        };
        all.into_iter()
            .flat_map(|projection| views.map(|view| (projection, view)))
            .map(camera)
            .collect()
    }

    #[test]
    fn finds_the_polygon_under_the_point_but_not_in_its_hole() {
        let mut data = VectorData::default();
        // Une entité sans géométrie décale les rangs.
        data.close_feature();
        data.polygons
            .push(vec![square(5.4, 43.9, 0.1), square(5.44, 43.94, 0.02)]);
        data.polygons.push(vec![square(5.6, 43.9, 0.05)]);
        data.close_feature();
        data.polygons.push(vec![square(5.5, 43.9, 0.1)]);
        data.close_feature();
        for camera in cameras() {
            let at = |place| pick(&data, &camera, place, [0.0; 2]);
            assert_eq!(at((5.42, 43.95)), [1], "{camera:?}");
            assert_eq!(at((5.45, 43.95)), [0; 0], "trou");
            assert_eq!(at((5.62, 43.92)), [1], "autre morceau");
            assert_eq!(at((5.499, 43.95)), [1], "la limite n'ajoute pas le voisin");
            assert_eq!(at((5.501, 43.95)), [2]);
            assert_eq!(at((5.45, 43.88)), [0; 0]);
        }
    }

    #[test]
    fn tolerates_a_few_pixels_around_lines_points_and_tiny_polygons() {
        let mut data = VectorData::default();
        data.lines.push(vec![[5.4, 43.95], [5.45, 43.95]]);
        data.close_feature();
        data.points.push([5.5, 43.95]);
        data.close_feature();
        data.polygons.push(vec![square(5.42, 43.97, 1e-7)]);
        data.close_feature();
        for camera in cameras() {
            let near = |place, pixels: f64| {
                let around = [[1.0, 0.0], [0.0, 1.0], [-0.7, 0.7]];
                around.map(|d: [f64; 2]| pick(&data, &camera, place, d.map(|v| v * pixels)))
            };
            let all = |found: [Vec<usize>; 3], rank| found.iter().all(|f| *f == [rank]);
            assert!(all(near((5.42, 43.95), 4.5), 0), "{camera:?}");
            // Rayon de 6 pixels avec le contour.
            assert!(all(near((5.5, 43.95), 9.5), 1), "{camera:?}");
            assert!(near((5.5, 43.95), 11.0).concat().is_empty());
            assert!(all(near((5.42, 43.97), 4.0), 2), "{camera:?}");
        }
    }

    #[test]
    fn the_shape_drawn_on_top_comes_first() {
        let mut data = VectorData::default();
        for _ in 0..2 {
            data.polygons.push(vec![square(5.4, 43.9, 0.1)]);
            data.close_feature();
        }
        data.points.extend([[5.45, 43.95]; 2]);
        data.close_feature();
        let camera = cameras()[0];
        assert_eq!(pick(&data, &camera, (5.45, 43.95), [0.0; 2]), [2, 1, 0]);
        // Le plus proche des deux points, même si l'autre est au-dessus.
        let mut data = VectorData::default();
        for lon in [5.45, 5.4555] {
            data.points.push([lon, 43.95]);
            data.close_feature();
        }
        assert_eq!(pick(&data, &camera, (5.45, 43.95), [1.0, 0.0]), [0, 1]);
    }

    #[test]
    fn a_circle_is_found_by_its_own_size() {
        let mut data = VectorData::default();
        let place = [5.45, 43.95];
        for _ in 0..3 {
            data.polygons.push(vec![square(5.4, 43.9, 0.1)]);
            data.close_feature();
        }
        data.lines.push(vec![[5.6, 43.95], [5.7, 43.95]]);
        data.close_feature();
        data.lines.push(vec![[5.6, 43.95], [5.7, 43.95]]);
        data.close_feature();
        let centers = vec![Some(place); 5];
        // Un grand, un petit posé dessus, un autre caché ; un trait épais, un autre absent.
        let circles = [1.0, 0.2, 0.0, 0.0, 0.0];
        let widths = [0.0, 0.0, 0.0, 1.0, 0.0];
        for camera in cameras() {
            let placer = Placer::new(Crs::WGS_84, camera.projection);
            let circles = Circles::new(&centers, &circles, None, &placer);
            let found = |polygons: bool, (lon, lat): (f64, f64), dx: f64, dy: f64| {
                let place = camera.projection.to_world(lon, lat);
                let [x, y] = camera.world_to_screen(VIEW, place).unwrap();
                let spot = Spot::new(&camera, VIEW, [x + dx, y + dy]);
                let sized = Sized {
                    circles: &circles,
                    largest: 100.0,
                    widths: &widths,
                    widest: 20.0,
                    polygons,
                };
                let style = LayerStyle::new([0; 3]);
                index(&data, &placer).pick(&data, &placer, &spot, &style, Some(&sized))
            };
            let at = |dx| found(false, (place[0], place[1]), dx, 0.0);
            assert_eq!(at(0.0), [1, 0], "le plus petit d'abord : {camera:?}");
            assert_eq!(at(9.0), [1, 0]);
            assert_eq!(at(12.0), [0, 1], "tout près du petit, mais dans le grand");
            assert_eq!(at(-49.0), [0]);
            assert_eq!(at(53.0), [0]);
            assert_eq!(at(55.0), [0; 0]);
            // Les polygones comptent s'ils se voient.
            assert_eq!(found(true, (5.45, 43.95), 0.0, 0.0), [1, 0, 2]);
            // À cette distance du trait, même si la carte est tournée.
            let [start, end] = [5.649, 5.651].map(|lon| {
                let place = camera.projection.to_world(lon, 43.95);
                camera.world_to_screen(VIEW, place).unwrap()
            });
            let along = [end[0] - start[0], end[1] - start[1]];
            let long = along[0].hypot(along[1]);
            let beside = |away: f64| {
                let [dx, dy] = [-along[1], along[0]].map(|by| by / long * away);
                found(false, (5.65, 43.95), dx, dy)
            };
            assert_eq!([beside(13.0), beside(-13.0)], [[3], [3]]);
            assert_eq!([beside(17.0), beside(-17.0)], [[0; 0]; 2]);
        }
    }

    #[test]
    fn finds_entities_on_every_copy_of_the_world() {
        let mut data = VectorData::default();
        data.points.push([178.0, -17.0]);
        data.close_feature();
        let camera = Camera {
            zoom: 2.0,
            center: Projection::WebMercator.to_world(-175.0, -17.0),
            ..Camera::default()
        };
        // Les Fidji, à gauche du centre : de l'autre côté du 180e méridien.
        let [mut x, y] = Projection::WebMercator.to_world(178.0, -17.0);
        x -= 1.0;
        let position = camera.world_to_screen(VIEW, [x, y]).unwrap();
        assert!(position[0] > 600.0 && position[0] < 640.0);
        let placer = Placer::new(Crs::WGS_84, camera.projection);
        let spot = Spot::new(&camera, VIEW, position);
        let style = LayerStyle::new([0; 3]);
        assert_eq!(
            index(&data, &placer).pick(&data, &placer, &spot, &style, None),
            [0]
        );
    }
}
