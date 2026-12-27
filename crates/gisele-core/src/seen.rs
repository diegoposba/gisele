//! Entités d'une couche qui se voient à l'écran, pour la table d'attributs.
//!
//! Comme pour un clic, les groupes d'entités voisines servent d'index : seuls ceux qui coupent le
//! bord de l'écran sont examinés, avec les géométries exactes du fichier.

use crate::camera::{Camera, FixedArea, Viewport, overlaps};
use crate::crs::{Placed, Placer};
use crate::layer::{Shape, VectorData};
use crate::pick::{PickGroup, PickIndex, share};
use crate::projection::Projection;

/// Sol que montre une zone de l'écran, dans le monde de la carte : un quadrilatère convexe.
type Ground = [[f64; 2]; 4];

/// Sol que montrent des zones de l'écran.
#[derive(Debug, Clone)]
pub struct Sight {
    projection: Projection,
    grounds: Vec<Ground>,
}

impl Sight {
    /// `zones` : gauche, haut, droite, bas, en pixels logiques.
    pub fn new(camera: &Camera, view: Viewport, zones: &[[f64; 4]]) -> Self {
        let mut grounds = Vec::new();
        for [left, top, right, bottom] in zones {
            if left >= right || top >= bottom {
                continue;
            }
            let corners = [[left, top], [right, top], [right, bottom], [left, bottom]];
            let ground = corners.map(|[x, y]| camera.screen_to_world(view, [*x, *y]));
            if !camera.projection.repeats() {
                grounds.push(ground);
                continue;
            }
            // Le monde se répète d'est en ouest : chaque copie vue est ramenée sur la première.
            let xs = ground.map(|[x, _]| x);
            let first = xs.into_iter().fold(f64::INFINITY, f64::min).floor() as i32;
            let last = xs.into_iter().fold(f64::NEG_INFINITY, f64::max).ceil() as i32;
            let copies = (first..last).map(f64::from);
            grounds.extend(copies.map(|copy| ground.map(|[x, y]| [x - copy, y])));
        }
        Self {
            projection: camera.projection,
            grounds,
        }
    }
}

/// Vrai si un lieu est dans un quadrilatère convexe, dont les coins sont donnés dans le sens des
/// aiguilles à l'écran.
fn contains(ground: &Ground, place: [f64; 2]) -> bool {
    (0..4).all(|side| depth(ground, side, place) >= 0.0)
}

/// Écart entre un lieu et un côté, positif vers l'intérieur.
fn depth(ground: &Ground, side: usize, [x, y]: [f64; 2]) -> f64 {
    let ([ax, ay], [bx, by]) = (ground[side], ground[(side + 1) % 4]);
    (bx - ax) * (y - ay) - (by - ay) * (x - ax)
}

/// Vrai si une partie du segment est dans le quadrilatère.
fn crosses(ground: &Ground, from: [f64; 2], to: [f64; 2]) -> bool {
    // Part du segment encore dedans, réduite par chaque côté.
    let (mut start, mut end) = (0.0_f64, 1.0_f64);
    for side in 0..4 {
        let (a, b) = (depth(ground, side, from), depth(ground, side, to));
        if a < 0.0 && b < 0.0 {
            return false;
        }
        if a < 0.0 {
            start = start.max(a / (a - b));
        } else if b < 0.0 {
            end = end.min(a / (a - b));
        }
    }
    start <= end
}

/// Vrai si le tracé fermé entoure le lieu.
fn surrounds(path: &[Option<Placed>], [x, y]: [f64; 2]) -> bool {
    let corners = || path.iter().flatten().map(|placed| placed.world);
    let next = corners().skip(1).chain(corners().take(1));
    let crossed = |([ax, ay], [bx, by]): &([f64; 2], [f64; 2])| {
        (*ay > y) != (*by > y) && ax + (y - ay) * (bx - ax) / (by - ay) > x
    };
    corners().zip(next).filter(crossed).count() % 2 == 1
}

/// Ce qu'une zone montre d'un groupe.
#[derive(PartialEq, PartialOrd)]
enum Cover {
    Nothing,
    Part,
    Whole,
}

fn cover(ground: &Ground, projection: Projection, area: FixedArea) -> Cover {
    let (min, max) = (
        projection.fixed_to_world(area.min),
        projection.fixed_to_world(area.max),
    );
    let corners = [min, [max[0], min[1]], max, [min[0], max[1]]];
    if corners.iter().all(|corner| contains(ground, *corner)) {
        Cover::Whole
    } else if overlaps(min, max, ground) {
        Cover::Part
    } else {
        Cover::Nothing
    }
}

impl PickIndex {
    /// Rangs des entités qui se voient, par ordre croissant.
    pub fn seen(&self, data: &VectorData, placer: &Placer, sight: &Sight) -> Vec<u32> {
        // La couche attend d'être replacée dans la projection de la carte.
        if self.projection != sight.projection {
            return Vec::new();
        }
        let mut seen = vec![false; data.features];
        let mut keep = |shape, rank: u32| {
            if let Some(owner) = data.owner(shape, rank as usize) {
                seen[owner] = true;
            }
        };
        let mut partly = Vec::new();
        for group in &self.groups {
            let grounds = sight.grounds.iter();
            let covers = grounds.map(|ground| cover(ground, self.projection, group.area));
            let best = covers.fold(Cover::Nothing, |a, b| if b > a { b } else { a });
            match best {
                Cover::Nothing => {}
                Cover::Part => partly.push(group),
                Cover::Whole => group.members.iter().for_each(|r| keep(group.shape, *r)),
            }
        }
        let found = share(&partly, |group| {
            let ranks = group.seen(data, placer, sight).into_iter();
            ranks.map(|rank| (group.shape, rank)).collect()
        });
        for (shape, rank) in found {
            keep(shape, rank);
        }
        let ranks = (0..).zip(seen).filter(|(_, seen)| *seen);
        ranks.map(|(rank, _)| rank).collect()
    }
}

impl PickGroup {
    fn seen(&self, data: &VectorData, placer: &Placer, sight: &Sight) -> Vec<u32> {
        let outlines = self.outlines(data, placer);
        let geometries = self.members.iter().zip(outlines.each());
        let visible = geometries.filter(|(_, paths)| {
            let mut grounds = sight.grounds.iter();
            grounds.any(|ground| self.shape.is_seen(paths.clone(), ground))
        });
        visible.map(|(rank, _)| *rank).collect()
    }
}

impl Shape {
    fn is_seen<'a>(
        self,
        mut paths: impl Iterator<Item = &'a [Option<Placed>]> + Clone,
        ground: &Ground,
    ) -> bool {
        let side = |path: &[Option<Placed>]| {
            let corners = || path.iter().flatten();
            let mut sides = corners().zip(corners().skip(1));
            sides.any(|(from, to)| {
                // Un trait qui longe le bord de la carte n'est pas dessiné ; l'intérieur d'un
                // polygone, si.
                (self == Self::Polygons || from.beyond & to.beyond == 0)
                    && crosses(ground, from.world, to.world)
            })
        };
        match self {
            Self::Points => paths.any(|path| {
                let mut places = path.iter().flatten();
                places.any(|place| place.is_visible() && contains(ground, place.world))
            }),
            Self::Lines => paths.any(side),
            // Un polygone plus grand que l'écran l'entoure sans y montrer de limite. Un trou en
            // fait ressortir.
            Self::Polygons => {
                paths.clone().any(side)
                    || paths.filter(|path| surrounds(path, ground[0])).count() % 2 == 1
            }
        }
    }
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
    const SCREEN: [f64; 4] = [0.0, 0.0, 1280.0, 800.0];

    /// Un groupe par géométrie, ou un seul pour toutes celles d'un même type.
    fn index(data: &VectorData, placer: &Placer, apart: bool) -> PickIndex {
        let projection = placer.target();
        let group = |shape, members: Vec<u32>, positions: Vec<Position>| {
            let placed = placer.place(&positions).into_iter().flatten();
            let areas = placed.map(|p| FixedArea::point(projection.to_fixed(p.world)));
            Some(PickGroup {
                shape,
                area: areas.reduce(FixedArea::union)?,
                members,
            })
        };
        let of = |shape, each: Vec<Vec<Position>>| {
            let ranks = 0..each.len() as u32;
            if apart {
                let each = ranks.zip(each);
                each.filter_map(|(rank, positions)| group(shape, vec![rank], positions))
                    .collect()
            } else {
                Vec::from_iter(group(shape, ranks.collect(), each.concat()))
            }
        };
        let points = data.points.iter().map(|point| vec![*point]);
        let polygons = data.polygons.iter().map(|rings| rings.concat());
        PickIndex {
            projection,
            groups: [
                of(Shape::Points, points.collect()),
                of(Shape::Lines, data.lines.clone()),
                of(Shape::Polygons, polygons.collect()),
            ]
            .concat(),
        }
    }

    fn seen(data: &VectorData, camera: &Camera, zones: &[[f64; 4]]) -> Vec<u32> {
        let placer = Placer::new(Crs::WGS_84, camera.projection);
        let sight = Sight::new(camera, VIEW, zones);
        let found = index(data, &placer, false).seen(data, &placer, &sight);
        let apart = index(data, &placer, true).seen(data, &placer, &sight);
        assert_eq!(found, apart, "le découpage en groupes ne change rien");
        found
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

    /// Une grille de points, de lignes et de carrés, comparée à ce que dit la caméra.
    #[test]
    fn what_is_on_screen_is_seen() {
        let mut data = VectorData::default();
        let mut places = Vec::new();
        for column in 0..40 {
            for row in 0..40 {
                let place = [
                    4.6 + f64::from(column) * 0.045,
                    43.3 + f64::from(row) * 0.035,
                ];
                places.push(place);
                data.points.push(place);
                data.close_feature();
            }
        }
        for camera in cameras() {
            let zones = [[0.0, 68.0, 1280.0, 500.0], [0.0, 500.0, 352.0, 771.0]];
            let inside = |place: &Position| {
                let world = camera.projection.to_world(place[0], place[1]);
                camera.world_to_screen(VIEW, world).is_some_and(|[x, y]| {
                    let mut zones = zones.iter();
                    zones.any(|[l, t, r, b]| (*l..=*r).contains(&x) && (*t..=*b).contains(&y))
                })
            };
            let expected = (0..).zip(&places).filter(|(_, place)| inside(place));
            let expected: Vec<u32> = expected.map(|(rank, _)| rank).collect();
            assert!(!expected.is_empty() && expected.len() < places.len());
            assert_eq!(seen(&data, &camera, &zones), expected, "{camera:?}");
        }
    }

    #[test]
    fn a_part_on_screen_is_enough() {
        let mut data = VectorData::default();
        // Un polygone qui déborde de tous les côtés, puis le même percé là où l'on regarde.
        data.polygons.push(vec![square(-1.0, 40.0, 11.0)]);
        data.close_feature();
        data.polygons
            .push(vec![square(-1.0, 40.0, 11.0), square(1.5, 41.0, 8.0)]);
        data.close_feature();
        // Une ligne qui traverse l'écran sans y avoir de sommet, une autre qui le contourne.
        data.lines.push(vec![[2.0, 43.95], [8.5, 43.95]]);
        data.close_feature();
        data.lines
            .push(vec![[2.0, 43.95], [2.0, 46.5], [8.5, 46.5]]);
        data.close_feature();
        // Rien à montrer, puis un morceau sur deux.
        data.close_feature();
        data.polygons.push(vec![square(1.0, 48.0, 0.1)]);
        data.polygons.push(vec![square(5.45, 43.95, 0.001)]);
        data.close_feature();
        for camera in cameras() {
            assert_eq!(seen(&data, &camera, &[SCREEN]), [0, 2, 5], "{camera:?}");
            assert!(seen(&data, &camera, &[]).is_empty());
            assert!(seen(&data, &camera, &[[300.0, 200.0, 300.0, 400.0]]).is_empty());
        }
    }

    #[test]
    fn every_copy_of_the_world_counts() {
        let mut data = VectorData::default();
        for lon in [178.0, -178.0, 0.0] {
            data.points.push([lon, -17.0]);
            data.close_feature();
        }
        let camera = |lon: f64, zoom| Camera {
            zoom,
            center: Projection::WebMercator.to_world(lon, -17.0),
            ..Camera::default()
        };
        assert_eq!(seen(&data, &camera(-179.0, 5.0), &[SCREEN]), [0, 1]);
        assert_eq!(seen(&data, &camera(179.0, 5.0), &[SCREEN]), [0, 1]);
        assert_eq!(seen(&data, &camera(0.0, 0.0), &[SCREEN]), [0, 1, 2]);
        // Pendant un changement de projection, la couche n'est pas encore en place.
        let placer = Placer::new(Crs::WGS_84, Projection::WebMercator);
        let sight = Sight::new(&Camera::new(Projection::Wgs84), VIEW, &[SCREEN]);
        let found = index(&data, &placer, false).seen(&data, &placer, &sight);
        assert!(found.is_empty());
    }
}
