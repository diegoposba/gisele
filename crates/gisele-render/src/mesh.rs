//! Préparation d'une couche vecteur pour la carte graphique, hors du fil de rendu.
//!
//! La couche est découpée en groupes d'entités voisines, pour ne dessiner que ceux qui sont à
//! l'écran. Chaque groupe existe en plusieurs versions, de plus en plus simples : un seul sommet
//! est gardé par case d'une grille, à sa vraie place. Il vaut pour toutes les entités du groupe :
//! leurs limites communes le restent. Les données de la couche ne changent pas.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::hash::{BuildHasherDefault, Hasher};
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::thread;

use earcut::Earcut;
use gisele_core::camera::FixedArea;
use gisele_core::crs::{Placed, Placer};
use gisele_core::layer::{Position, Shape, VectorData, WorldBounds};
use gisele_core::pick::{PickGroup, PickIndex};

/// Mémoire maximale d'une couche sur la carte graphique, toutes versions comprises : 1 Go.
const MAX_SIZE: usize = 1 << 30;
/// Nombre de positions d'un groupe d'entités.
const GROUP: usize = 1 << 15;
/// Un maillage numérote ses sommets sur 16 bits, et reste assez petit pour partir d'un coup.
pub const MAX_CORNERS: usize = 1 << 16;
const MAX_ITEMS: usize = 1 << 16;
/// Grille la plus grossière : le monde y tient en 256 cases de côté.
const MAX_GRID: u32 = 24;
/// Un groupe plus petit n'a pas besoin de version plus simple.
const SMALL: usize = 500;
/// Au-delà, le partage du travail entre les cœurs en vaut la peine.
const MANY: usize = 50_000;
/// Sommet qui ne dit l'entité d'aucune forme.
const NOBODY: u32 = u32::MAX;

/// Géométries prêtes pour la carte graphique.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayerMesh {
    pub(crate) groups: Vec<Group>,
    /// Emprise dans le monde de la carte. `None` : toute la couche est hors de la carte.
    pub bounds: Option<WorldBounds>,
    /// Mêmes groupes, pour retrouver les entités sous un point.
    pub index: Arc<PickIndex>,
}

/// Entités voisines, d'un même type.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Group {
    pub kind: Shape,
    pub area: FixedArea,
    /// Nombre de polygones, et côté de celui du milieu, en unités entières.
    pub polygons: (usize, f64),
    /// De la version exacte à la plus simple. Chacune a au plus 60 % des traits de la précédente.
    pub levels: Vec<Level>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Level {
    /// Côté d'une case de la grille : 2 puissance `grid` unités entières. 0 : version exacte.
    pub grid: u32,
    /// Plusieurs seulement pour une très grande entité. Partagés : copier une couche ne copie rien.
    pub meshes: Vec<Arc<Mesh>>,
}

/// Sommets et ce qui les relie, dans le format de la carte graphique.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Mesh {
    pub area: FixedArea,
    /// Deux entiers de 32 bits par sommet.
    pub corners: Vec<u8>,
    /// Rang d'une entité par sommet, sur 32 bits. Le premier sommet d'un triangle ou d'un point dit
    /// à laquelle il appartient : les autres peuvent servir à plusieurs.
    pub owners: Vec<u8>,
    /// Trois numéros de sommet par triangle, sur 16 bits.
    pub triangles: Vec<u8>,
    /// Deux numéros de sommet par trait. Les mêmes, le trait est un point.
    pub strokes: Vec<u8>,
    /// Rangs des entités à gauche puis à droite de chaque trait, sur 32 bits. Deux polygones voisins
    /// se partagent leur limite commune ; ailleurs, c'est deux fois la même.
    pub sides: Vec<u8>,
}

impl Mesh {
    /// Décale les numéros de sommets, pour dessiner ce maillage à la suite d'un autre.
    pub fn shift(&mut self, by: u16) {
        for list in [&mut self.triangles, &mut self.strokes] {
            for bytes in list.as_chunks_mut().0 {
                *bytes = (u16::from_le_bytes(*bytes) + by).to_le_bytes();
            }
        }
    }

    pub fn size(&self) -> usize {
        let lists = [&self.corners, &self.owners, &self.triangles, &self.strokes];
        lists.map(Vec::len).iter().sum::<usize>() + self.sides.len()
    }
}

impl LayerMesh {
    /// Travaille sur tous les cœurs sauf un, laissé à l'affichage. `kept` : rangs des entités à
    /// montrer, si ce n'est pas toute la couche.
    /// `None` si la couche demande trop de mémoire à la carte graphique.
    pub fn new(data: &VectorData, kept: Option<&[u32]>, placer: &Placer) -> Option<Self> {
        let groups = split_layer(data, kept);
        let cores = thread::available_parallelism().map_or(1, |cores| cores.get() - 1);
        let next = AtomicUsize::new(0);
        let mut prepared: Vec<Option<Group>> = groups.iter().map(|_| None).collect();
        let mut bounds = None;
        let mut size = 0;
        thread::scope(|scope| {
            let (sender, receiver) = channel();
            for _ in 0..cores.clamp(1, groups.len().max(1)) {
                let sender = sender.clone();
                let (next, groups) = (&next, &groups);
                scope.spawn(move || {
                    loop {
                        let rank = next.fetch_add(1, Ordering::Relaxed);
                        let Some((kind, members)) = groups.get(rank) else {
                            break;
                        };
                        let (shapes, seen) = Shapes::new(data, *kind, members, placer);
                        if sender.send((rank, seen, shapes.group())).is_err() {
                            break; // couche trop lourde : inutile de continuer
                        }
                    }
                });
            }
            drop(sender);
            for (rank, seen, group) in receiver {
                bounds = unite(bounds, seen, WorldBounds::union);
                let meshes = group.iter().flat_map(|g| &g.levels).flat_map(|l| &l.meshes);
                size += meshes.map(|mesh| mesh.size()).sum::<usize>();
                if size > MAX_SIZE {
                    return None;
                }
                prepared[rank] = group;
            }
            Some(())
        })?;
        let members = groups.into_iter().zip(&prepared);
        let index = members.filter_map(|((shape, members), group)| {
            // Rien ne s'en dessine : rien à trouver.
            let area = group.as_ref()?.area;
            Some(PickGroup {
                shape,
                area,
                members,
            })
        });
        let index = Arc::new(PickIndex {
            projection: placer.target(),
            groups: index.collect(),
        });
        Some(Self {
            groups: prepared.into_iter().flatten().collect(),
            bounds,
            index,
        })
    }
}

/// Mélange rapide pour ranger des positions, déjà réunies en un seul nombre. Celui de Rust protège
/// de données choisies pour le ralentir : inutile ici, et cinq fois plus long.
#[derive(Default)]
struct Mix(u64);

impl Hasher for Mix {
    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.write_u64(u64::from(*byte));
        }
    }

    fn write_u64(&mut self, value: u64) {
        let mixed = (self.0.rotate_left(32) ^ value).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        self.0 = mixed ^ mixed >> 32;
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<Mix>>;

fn key([x, y]: [u32; 2]) -> u64 {
    u64::from(x) << 32 | u64::from(y)
}

fn unite<T>(a: Option<T>, b: Option<T>, union: impl Fn(T, T) -> T) -> Option<T> {
    a.into_iter().chain(b).reduce(union)
}

/// Entité à ranger dans un groupe.
#[derive(Debug, Clone, Copy)]
struct Item {
    rank: u32,
    positions: u32,
    /// Une de ses positions, dans le système de la couche.
    place: [f32; 2],
}

impl Item {
    fn new(rank: usize, positions: usize, place: Option<&Position>) -> Option<Self> {
        Some(Self {
            rank: rank as u32,
            positions: positions as u32,
            place: place?.map(|v| v as f32),
        })
    }
}

/// Groupes d'entités voisines, avec leurs rangs dans la couche.
fn split_layer(data: &VectorData, kept: Option<&[u32]>) -> Vec<(Shape, Vec<u32>)> {
    let kept = kept.map(|kept| {
        let mut wanted = vec![false; data.features];
        kept.iter().for_each(|rank| wanted[*rank as usize] = true);
        wanted
    });
    let wanted = |shape, rank| {
        let owner = || data.owner(shape, rank);
        (kept.as_ref()).is_none_or(|kept| owner().is_some_and(|owner| kept[owner]))
    };
    let polygons = (data.polygons.iter().enumerate())
        .filter(|(rank, _)| wanted(Shape::Polygons, *rank))
        .filter_map(|(rank, rings)| {
            let positions = rings.iter().map(Vec::len).sum();
            Item::new(rank, positions, rings.iter().flatten().next())
        });
    let lines = (data.lines.iter().enumerate())
        .filter(|(rank, _)| wanted(Shape::Lines, *rank))
        .filter_map(|(rank, line)| Item::new(rank, line.len(), line.first()));
    let points = (data.points.iter().enumerate())
        .filter(|(rank, _)| wanted(Shape::Points, *rank))
        .filter_map(|(rank, point)| Item::new(rank, 1, Some(point)));
    let mut groups = Vec::new();
    for (kind, mut items) in [
        (Shape::Polygons, polygons.collect::<Vec<_>>()),
        (Shape::Lines, lines.collect()),
        (Shape::Points, points.collect()),
    ] {
        groups.extend(split(&mut items).into_iter().map(|ranks| (kind, ranks)));
    }
    groups
}

/// Coupe en deux dans le sens le plus long, jusqu'à obtenir des groupes assez petits.
fn split(items: &mut [Item]) -> Vec<Vec<u32>> {
    if items.is_empty() {
        return Vec::new();
    }
    let positions: usize = items.iter().map(|item| item.positions as usize).sum();
    if items.len() == 1 || positions <= GROUP {
        let mut ranks: Vec<u32> = items.iter().map(|item| item.rank).collect();
        // L'ordre du fichier est celui du dessin.
        ranks.sort_unstable();
        return vec![ranks];
    }
    let extent = |k: usize| {
        let values = items.iter().map(|item| item.place[k]);
        let ends = values.fold((f32::INFINITY, f32::NEG_INFINITY), |(min, max), v| {
            (min.min(v), max.max(v))
        });
        ends.1 - ends.0
    };
    let axis = usize::from(extent(1) > extent(0));
    let middle = items.len() / 2;
    items.select_nth_unstable_by(middle, |a, b| a.place[axis].total_cmp(&b.place[axis]));
    let (before, after) = items.split_at_mut(middle);
    let (mut groups, rest) = if before.len() > MANY {
        thread::scope(|scope| {
            let before = scope.spawn(|| split(before));
            let after = split(after);
            (before.join().expect("découpage interrompu"), after)
        })
    } else {
        (split(before), split(after))
    };
    groups.extend(rest);
    groups
}

/// Position en entiers, et côtés de la carte qu'elle dépasse : voir [`gisele_core::crs::Placed`].
#[derive(Debug, Clone, Copy, PartialEq)]
struct Corner {
    at: [u32; 2],
    beyond: u8,
}

/// Géométries d'un groupe, placées sur la carte. Un sommet commun à plusieurs entités n'y figure
/// qu'une fois.
struct Shapes {
    kind: Shape,
    corners: Vec<Corner>,
    /// Anneaux, lignes ou points, mis bout à bout : numéros de leurs sommets.
    route: Vec<u32>,
    /// Pour chaque anneau, ligne ou point, sa part de `route`.
    paths: Vec<Range<usize>>,
    /// Pour chaque polygone, sa part de `paths`.
    polygons: Vec<Range<usize>>,
    /// Pour chaque polygone, ligne ou point, le rang de son entité.
    owners: Vec<u32>,
}

impl Shapes {
    /// Place des entités, et donne l'emprise de celles qui se voient.
    fn new(
        data: &VectorData,
        kind: Shape,
        members: &[u32],
        placer: &Placer,
    ) -> (Self, Option<WorldBounds>) {
        let mut shapes = Self::empty(kind);
        let mut positions: Vec<Position> = Vec::new();
        let mut known: FastMap<(u64, u64), u32> = FastMap::default();
        let mut add = |shapes: &mut Self, path: &[Position]| {
            shapes.add_path(path.iter().map(|position| {
                let [x, y] = position.map(f64::to_bits);
                *known.entry((x, y)).or_insert_with(|| {
                    positions.push(*position);
                    positions.len() as u32 - 1
                })
            }));
        };
        for &rank in members {
            let rank = rank as usize;
            let owner = data.owner(kind, rank).map_or(NOBODY, |owner| owner as u32);
            shapes.owners.push(owner);
            match kind {
                Shape::Polygons => {
                    let first = shapes.paths.len();
                    for ring in &data.polygons[rank] {
                        add(&mut shapes, ring);
                    }
                    shapes.polygons.push(first..shapes.paths.len());
                }
                Shape::Lines => add(&mut shapes, &data.lines[rank]),
                Shape::Points => add(&mut shapes, &data.points[rank..=rank]),
            }
        }
        // Projeter est le plus long : une seule fois par sommet.
        let placed = placer.place(&positions);
        let mut bounds = None;
        let worlds = |path: &Range<usize>| {
            let corners = shapes.route[path.clone()].iter();
            corners.filter_map(|corner| placed[*corner as usize])
        };
        for path in &shapes.paths {
            if worlds(path).any(|p| p.is_visible()) {
                let seen = worlds(path).map(|p| WorldBounds::point(p.world));
                bounds = unite(bounds, seen.reduce(WorldBounds::union), WorldBounds::union);
            }
        }
        let map = placer.target();
        if placed.iter().any(Option::is_none) {
            // Des positions n'ont pas de sens : les tracés s'en passent.
            shapes = shapes.rebuilt(|corner| placed[corner as usize].map(|_| corner));
        }
        let corner = |placed: &Option<Placed>| {
            placed.map_or(
                Corner {
                    at: [0; 2],
                    beyond: u8::MAX,
                },
                |p| Corner {
                    at: map.to_fixed(p.world),
                    beyond: p.beyond,
                },
            )
        };
        shapes.corners = placed.iter().map(corner).collect();
        (shapes, bounds)
    }

    fn empty(kind: Shape) -> Self {
        Self {
            kind,
            corners: Vec::new(),
            route: Vec::new(),
            paths: Vec::new(),
            polygons: Vec::new(),
            owners: Vec::new(),
        }
    }

    fn add_path(&mut self, corners: impl Iterator<Item = u32>) {
        let first = self.route.len();
        for corner in corners {
            // Deux fois de suite le même sommet : rien à dessiner.
            if self.route.len() == first || self.route.last() != Some(&corner) {
                self.route.push(corner);
            }
        }
        self.paths.push(first..self.route.len());
    }

    /// Mêmes tracés, dont chaque sommet est remplacé, ou abandonné. Les sommets restent à fournir.
    fn rebuilt(&self, replace: impl Fn(u32) -> Option<u32>) -> Self {
        let mut shapes = Self::empty(self.kind);
        for path in &self.paths {
            let corners = self.route[path.clone()].iter();
            shapes.add_path(corners.filter_map(|corner| replace(*corner)));
        }
        shapes.polygons.clone_from(&self.polygons);
        shapes.owners.clone_from(&self.owners);
        shapes
    }

    /// Le groupe et ses versions simplifiées. `None` : rien ne s'y dessine.
    fn group(mut self) -> Option<Group> {
        let mut levels = vec![self.level(0)];
        let areas = levels[0].meshes.iter().map(|mesh| mesh.area);
        let area = areas.reduce(FixedArea::union)?;
        let polygons = (self.polygons.len(), self.side());
        let mut last = self.weight(0);
        for grid in 1..=MAX_GRID {
            if last <= SMALL {
                break;
            }
            let weight = self.weight(grid);
            if weight * 10 <= last * 6 {
                self = self.simplified(grid);
                levels.push(self.level(grid));
                last = weight;
            }
        }
        Some(Group {
            kind: self.kind,
            area,
            polygons,
            levels,
        })
    }

    /// Deux fois la surface d'un anneau. Négative s'il tourne à l'inverse des aiguilles d'une montre :
    /// l'intérieur est alors à gauche. Le sud est vers le bas.
    fn turn(&self, ring: &[u32]) -> f64 {
        let place = |corner: &u32| self.corners[*corner as usize].at.map(f64::from);
        let first = ring.first().map_or([0.0; 2], place);
        let from = |corner: &u32| {
            let at = place(corner);
            [at[0] - first[0], at[1] - first[1]]
        };
        let pairs = ring.windows(2).map(|pair| (from(&pair[0]), from(&pair[1])));
        pairs.map(|(a, b)| a[0] * b[1] - a[1] * b[0]).sum()
    }

    /// Côté du polygone du milieu, du plus petit au plus grand, comme s'il était carré.
    fn side(&self) -> f64 {
        let surface = |rings: &Range<usize>| {
            let ring = &self.route[self.paths.get(rings.start)?.clone()];
            (!ring.is_empty()).then(|| self.turn(ring).abs() / 2.0)
        };
        let mut surfaces: Vec<f64> = self.polygons.iter().filter_map(surface).collect();
        if surfaces.is_empty() {
            return 0.0;
        }
        let middle = surfaces.len() / 2;
        surfaces
            .select_nth_unstable_by(middle, f64::total_cmp)
            .1
            .sqrt()
    }

    /// Nombre de traits et de points à dessiner sur une grille, limites communes comptées deux fois.
    fn weight(&self, grid: u32) -> usize {
        let cells = self.corners.iter().map(|c| key(c.at.map(|v| v >> grid)));
        let cells: Vec<u64> = cells.collect();
        let mut strokes = 0;
        let mut dots = Vec::new();
        for path in &self.paths {
            let route = &self.route[path.clone()];
            let changed = |pair: &&[u32]| cells[pair[0] as usize] != cells[pair[1] as usize];
            let changes = route.windows(2).filter(changed).count();
            strokes += changes;
            if let (0, Some(first)) = (changes, route.first()) {
                dots.push(cells[*first as usize]);
            }
        }
        dots.sort_unstable();
        dots.dedup();
        strokes + dots.len()
    }

    /// Garde un sommet par case de la grille, à sa vraie place. Il vaut pour toutes les entités du
    /// groupe : leurs limites communes le restent.
    fn simplified(&self, grid: u32) -> Self {
        let mut kept: FastMap<u64, u32> = FastMap::default();
        let mut corners: Vec<Corner> = Vec::new();
        let moved: Vec<u32> = (self.corners.iter())
            .map(|corner| {
                let next = corners.len() as u32;
                let cell = key(corner.at.map(|v| v >> grid));
                let place = *kept.entry(cell).or_insert(next);
                match corners.get_mut(place as usize) {
                    Some(same) => same.beyond &= corner.beyond,
                    None => corners.push(*corner),
                }
                place
            })
            .collect();
        let mut shapes = self.rebuilt(|corner| Some(moved[corner as usize]));
        shapes.corners = corners;
        if self.kind == Shape::Points {
            // Le dernier de chaque case : c'est lui qui cache les autres.
            let mut seen = vec![false; shapes.corners.len()];
            let points = shapes.paths.drain(..).zip(shapes.owners.drain(..)).rev();
            let mut last: Vec<_> = points
                .filter(|(path, _)| {
                    let corner = shapes.route[path.clone()].first();
                    corner.is_some_and(|c| !std::mem::replace(&mut seen[*c as usize], true))
                })
                .collect();
            last.reverse();
            (shapes.paths, shapes.owners) = last.into_iter().unzip();
        }
        shapes
    }

    fn level(&self, grid: u32) -> Level {
        let mut builder = Builder::new(&self.corners);
        match self.kind {
            Shape::Polygons => {
                let mut earcut = Earcut::new();
                let mut triangles: Vec<u32> = Vec::new();
                for (rings, owner) in self.polygons.iter().zip(&self.owners) {
                    let mut corners: Vec<u32> = Vec::new();
                    let mut holes: Vec<u32> = Vec::new();
                    for rank in rings.clone() {
                        let ring = &self.route[self.paths[rank].clone()];
                        // Le dernier sommet répète le premier : inutile pour les triangles.
                        let ring = match ring {
                            [start @ .., last] if start.first() == Some(last) => start,
                            all => all,
                        };
                        if ring.len() < 3 {
                            if rank == rings.start {
                                break; // polygone sans surface : son contour suffit
                            }
                            continue;
                        }
                        if rank > rings.start {
                            holes.push(corners.len() as u32);
                        }
                        corners.extend(ring);
                    }
                    let place = |corner: &u32| self.corners[*corner as usize].at.map(f64::from);
                    earcut.earcut(corners.iter().map(place), &holes, &mut triangles);
                    let (triangles, _) = triangles.as_chunks();
                    for triangle in triangles {
                        builder.triangle(triangle.map(|i| corners[i as usize]), *owner);
                    }
                }
                for (rings, owner) in self.polygons.iter().zip(&self.owners) {
                    for rank in rings.clone() {
                        let ring = &self.route[self.paths[rank].clone()];
                        // Autour d'un trou, l'intérieur du polygone est de l'autre côté.
                        let inner = if (self.turn(ring) < 0.0) == (rank == rings.start) {
                            Side::Left
                        } else {
                            Side::Right
                        };
                        builder.path(ring, *owner, Some(inner));
                    }
                }
            }
            Shape::Lines => {
                for (path, owner) in self.paths.iter().zip(&self.owners) {
                    builder.path(&self.route[path.clone()], *owner, None);
                }
            }
            Shape::Points => {
                for (path, owner) in self.paths.iter().zip(&self.owners) {
                    for corner in &self.route[path.clone()] {
                        builder.point(*corner, *owner);
                    }
                }
            }
        }
        Level {
            grid,
            meshes: builder.finish(),
        }
    }
}

/// Côté d'un trait, en allant de son premier bout au second.
#[derive(Clone, Copy, PartialEq)]
enum Side {
    Left,
    Right,
}

/// Assemble des maillages. Chaque trait n'y figure qu'une fois.
struct Builder<'a> {
    source: &'a [Corner],
    /// Pour chaque sommet : le dernier maillage qui le contient, et son numéro dedans.
    ranks: Vec<(u32, u16)>,
    meshes: Vec<Arc<Mesh>>,
    corners: Vec<u8>,
    owners: Vec<u32>,
    triangles: Vec<u8>,
    /// Bouts de chaque trait.
    strokes: Vec<[u16; 2]>,
    sides: Vec<[u32; 2]>,
    area: Option<FixedArea>,
    /// Place de chaque trait, d'après ses deux bouts.
    drawn: FastMap<u64, usize>,
}

impl<'a> Builder<'a> {
    fn new(source: &'a [Corner]) -> Self {
        Self {
            source,
            ranks: vec![(u32::MAX, 0); source.len()],
            meshes: Vec::new(),
            corners: Vec::new(),
            owners: Vec::new(),
            triangles: Vec::new(),
            strokes: Vec::new(),
            sides: Vec::new(),
            area: None,
            drawn: FastMap::default(),
        }
    }

    /// Commence un nouveau maillage s'il ne reste plus de place pour trois sommets.
    fn make_room(&mut self) {
        if self.corners.len() / 8 + 3 > MAX_CORNERS
            || self.triangles.len() / 6 >= MAX_ITEMS
            || self.strokes.len() >= MAX_ITEMS
        {
            self.close();
        }
    }

    fn close(&mut self) {
        self.drawn.clear();
        if let Some(area) = self.area.take() {
            self.meshes.push(Arc::new(Mesh {
                area,
                corners: std::mem::take(&mut self.corners),
                owners: (self.owners.drain(..)).flat_map(u32::to_le_bytes).collect(),
                triangles: std::mem::take(&mut self.triangles),
                strokes: (self.strokes.drain(..).flatten())
                    .flat_map(u16::to_le_bytes)
                    .collect(),
                sides: (self.sides.drain(..))
                    .flat_map(|[left, right]| match (left, right) {
                        (NOBODY, _) => [right; 2],
                        (_, NOBODY) => [left; 2],
                        both => both.into(),
                    })
                    .flat_map(u32::to_le_bytes)
                    .collect(),
            }));
        }
    }

    fn finish(mut self) -> Vec<Arc<Mesh>> {
        self.close();
        self.meshes
    }

    fn add_corner(&mut self, corner: u32) -> u16 {
        let at = self.source[corner as usize].at;
        let rank = (self.corners.len() / 8) as u16;
        self.corners
            .extend(at.into_iter().flat_map(u32::to_le_bytes));
        self.owners.push(NOBODY);
        let place = Some(FixedArea::point(at));
        self.area = unite(self.area, place, FixedArea::union);
        rank
    }

    fn rank(&mut self, corner: u32) -> u16 {
        let mesh = self.meshes.len() as u32;
        let (last, rank) = self.ranks[corner as usize];
        if last == mesh {
            return rank;
        }
        let rank = self.add_corner(corner);
        self.ranks[corner as usize] = (mesh, rank);
        rank
    }

    /// Numéros des sommets d'un triangle, dont le premier dit l'entité. Un sommet n'en dit qu'une :
    /// s'ils sont tous pris, l'un d'eux est copié.
    fn held(&mut self, corners: [u32; 3], owner: u32) -> [u16; 3] {
        let mut ranks = corners.map(|corner| self.rank(corner));
        let holder = |wanted| (ranks.iter()).position(|rank| self.owners[*rank as usize] == wanted);
        let first = holder(owner).or_else(|| holder(NOBODY));
        let first = first.unwrap_or_else(|| {
            ranks[0] = self.add_corner(corners[0]);
            self.ranks[corners[0] as usize] = (self.meshes.len() as u32, ranks[0]);
            0
        });
        self.owners[ranks[first] as usize] = owner;
        ranks.rotate_left(first);
        ranks
    }

    fn triangle(&mut self, corners: [u32; 3], owner: u32) {
        self.make_room();
        let ranks = self.held(corners, owner);
        (self.triangles).extend(ranks.into_iter().flat_map(u16::to_le_bytes));
    }

    /// Traits d'une ligne, ou d'un anneau : `inner` dit alors de quel côté est son polygone.
    fn path(&mut self, path: &[u32], owner: u32, inner: Option<Side>) {
        let (Some(first), Some(last)) = (path.first(), path.last()) else {
            return;
        };
        for pair in path.windows(2) {
            self.stroke([pair[0], pair[1]], owner, inner);
        }
        if path.len() == 1 || inner.is_some() && first != last {
            self.stroke([*last, *first], owner, inner);
        }
    }

    fn stroke(&mut self, [a, b]: [u32; 2], owner: u32, inner: Option<Side>) {
        let beyond = |corner: u32| self.source[corner as usize].beyond;
        if beyond(a) & beyond(b) != 0 {
            return;
        }
        self.make_room();
        let ends = [self.rank(a), self.rank(b)];
        let place = match self.drawn.entry(key([a.min(b), a.max(b)])) {
            Entry::Vacant(free) => {
                self.strokes.push(ends);
                self.sides.push([NOBODY; 2]);
                *free.insert(self.strokes.len() - 1)
            }
            // Un voisin l'a déjà tracé, ou une autre ligne passe là. Comme pour les points, le
            // dernier cache les autres, mais seulement de son côté si c'est un polygone.
            Entry::Occupied(taken) => *taken.get(),
        };
        let sides = &mut self.sides[place];
        match inner {
            None => *sides = [owner; 2],
            Some(inner) => {
                let left = (inner == Side::Left) == (self.strokes[place] == ends);
                sides[usize::from(!left)] = owner;
            }
        }
    }

    fn point(&mut self, corner: u32, owner: u32) {
        if self.source[corner as usize].beyond == 0 {
            self.make_room();
            let rank = self.add_corner(corner);
            self.owners[rank as usize] = owner;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::f64::consts::TAU;

    use gisele_core::crs::Crs;
    use gisele_core::projection::Projection;

    use super::*;

    fn mesh(data: &VectorData) -> LayerMesh {
        LayerMesh::new(
            data,
            None,
            &Placer::new(Crs::WGS_84, Projection::WebMercator),
        )
        .unwrap()
    }

    /// Une entité par polygone.
    fn polygons(polygons: Vec<Vec<Vec<Position>>>) -> VectorData {
        let mut data = VectorData::default();
        for polygon in polygons {
            data.polygons.push(polygon);
            data.close_feature();
        }
        data
    }

    /// Parcelles carrées et jointives, `side` par côté.
    fn parcels(side: usize) -> VectorData {
        let place = |i: usize, j: usize| [2.0 + i as f64 * 1e-3, 47.0 + j as f64 * 1e-3];
        let parcel = |rank: usize| {
            let (i, j) = (rank % side, rank / side);
            let ring = [(0, 0), (1, 0), (1, 1), (0, 1), (0, 0)];
            vec![ring.map(|(x, y)| place(i + x, j + y)).to_vec()]
        };
        polygons((0..side * side).map(parcel).collect())
    }

    fn corners(mesh: &Mesh) -> Vec<[u32; 2]> {
        let (values, _) = mesh.corners.as_chunks();
        let values: Vec<u32> = values.iter().map(|v| u32::from_le_bytes(*v)).collect();
        values.as_chunks().0.to_vec()
    }

    fn strokes(level: &Level) -> usize {
        level.meshes.iter().map(|mesh| mesh.strokes.len() / 4).sum()
    }

    /// Surface couverte par les triangles, en unités entières.
    fn surface(level: &Level) -> f64 {
        let mut total = 0.0;
        for mesh in &level.meshes {
            let corners = corners(mesh);
            let (ranks, _) = mesh.triangles.as_chunks();
            let ranks: Vec<u16> = ranks.iter().map(|v| u16::from_le_bytes(*v)).collect();
            for triangle in ranks.as_chunks().0 {
                let [a, b, c]: [[f64; 2]; 3] =
                    triangle.map(|rank| corners[usize::from(rank)].map(f64::from));
                total +=
                    ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs() / 2.0;
            }
        }
        total
    }

    #[test]
    fn groups_hold_every_feature_once_in_file_order() {
        let mut data = parcels(200);
        data.points = (0..GROUP * 2 + 1)
            .map(|i| [(i % 360) as f64, (i % 90) as f64])
            .collect();
        data.lines = vec![vec![[0.0, 0.0]; GROUP * 3], vec![], vec![[1.0, 1.0]; 2]];
        let groups = split_layer(&data, None);
        for (kind, expected) in [
            (Shape::Polygons, (0..40_000).collect::<Vec<u32>>()),
            (Shape::Lines, vec![0, 2]),
            (Shape::Points, (0..GROUP as u32 * 2 + 1).collect()),
        ] {
            let mut all: Vec<u32> = Vec::new();
            for (_, ranks) in groups.iter().filter(|(k, _)| *k == kind) {
                assert!(ranks.is_sorted(), "{kind:?}");
                all.extend(ranks);
            }
            all.sort_unstable();
            assert_eq!(all, expected, "{kind:?}");
        }
    }

    #[test]
    fn only_the_features_kept_are_drawn() {
        let whole = parcels(3);
        // Deux entités, dont la première a deux points et la dernière une ligne en plus.
        let mut data = VectorData {
            points: vec![[1.0, 1.0], [2.0, 2.0]],
            ..VectorData::default()
        };
        data.close_feature();
        data.points.push([3.0, 3.0]);
        data.lines.push(vec![[3.0, 3.0], [4.0, 4.0]]);
        data.close_feature();
        for polygon in whole.polygons {
            data.polygons.push(polygon);
            data.close_feature();
        }
        let groups = |kept: &[u32]| split_layer(&data, Some(kept));
        assert_eq!(groups(&[0]), [(Shape::Points, vec![0, 1])]);
        let second = [(Shape::Lines, vec![0]), (Shape::Points, vec![2])];
        assert_eq!(groups(&[1]), second);
        // Les rangs restent ceux de la couche entière.
        assert_eq!(groups(&[2, 9]), [(Shape::Polygons, vec![0, 7])]);
        let placer = Placer::new(Crs::WGS_84, Projection::WebMercator);
        let nothing = LayerMesh::new(&data, Some(&[]), &placer).unwrap();
        assert!(nothing.groups.is_empty() && nothing.bounds.is_none());
    }

    #[test]
    fn a_common_border_is_drawn_once() {
        let mesh = mesh(&parcels(2));
        let [group] = &mesh.groups[..] else {
            panic!("un seul groupe attendu");
        };
        assert_eq!(group.levels.len(), 1, "trop petit pour être simplifié");
        assert_eq!(corners(&group.levels[0].meshes[0]).len(), 9);
        assert_eq!(strokes(&group.levels[0]), 12);
        assert_eq!(group.levels[0].meshes[0].triangles.len(), 4 * 2 * 6);
    }

    /// Entité du sommet qui commence chaque triangle.
    fn owners(mesh: &Mesh) -> Vec<u32> {
        let owners = mesh.owners.as_chunks().0;
        let firsts = mesh.triangles.as_chunks().0.iter().step_by(3);
        let owner = |rank: &[u8; 2]| owners[u16::from_le_bytes(*rank) as usize];
        firsts.map(|rank| u32::from_le_bytes(owner(rank))).collect()
    }

    /// Entités à gauche et à droite de chaque trait.
    fn sides(mesh: &Mesh) -> Vec<[u32; 2]> {
        let sides: Vec<_> = mesh.sides.as_chunks().0.iter().collect();
        assert_eq!(mesh.sides.len(), 2 * mesh.strokes.len());
        let pair = |pair: &[&[u8; 4]]| [pair[0], pair[1]].map(|side| u32::from_le_bytes(*side));
        sides.chunks(2).map(pair).collect()
    }

    #[test]
    fn a_common_border_belongs_to_both_neighbors() {
        // Quatre parcelles : quatre limites communes, huit au bord, d'une seule entité.
        let mesh = mesh(&parcels(2));
        let mut pairs = sides(&mesh.groups[0].levels[0].meshes[0]);
        pairs.iter_mut().for_each(|pair| pair.sort_unstable());
        pairs.sort_unstable();
        let alone = |rank: u32| [[rank; 2]; 2];
        let mut expected = [alone(0), alone(1), alone(2), alone(3)].concat();
        expected.extend([[0, 1], [0, 2], [1, 3], [2, 3]]);
        expected.sort_unstable();
        assert_eq!(pairs, expected);
    }

    #[test]
    fn each_triangle_knows_its_feature() {
        let side = 120;
        let mesh = mesh(&parcels(side));
        let mut triangles = vec![0; side * side];
        let mut count = 0;
        for level in mesh.groups.iter().map(|group| &group.levels[0]) {
            for mesh in &level.meshes {
                assert_eq!(mesh.owners.len() * 2, mesh.corners.len());
                count += mesh.owners.len() / 4;
                for owner in owners(mesh) {
                    triangles[owner as usize] += 1;
                }
            }
        }
        assert!(triangles.iter().all(|count| *count == 2));
        // Les sommets restent communs aux voisines : quatre par parcelle s'ils ne l'étaient pas.
        assert!(count < side * side * 11 / 10, "{count} sommets");
        for group in &mesh.groups {
            let known = |mesh: &Arc<Mesh>| {
                let sides = sides(mesh).into_iter().flatten();
                let mut all = owners(mesh).into_iter().chain(sides);
                all.all(|owner| (owner as usize) < side * side)
            };
            assert!(group.levels.iter().flat_map(|l| &l.meshes).all(known));
            // Une parcelle d'un millième de degré, au 47e parallèle.
            let (width, across) = (1e-3 / 360.0 * 32f64.exp2(), 47f64.to_radians().cos());
            let (polygons, size) = group.polygons;
            assert!(polygons > 0 && (size / width * across.sqrt() - 1.0).abs() < 0.01);
        }
    }

    #[test]
    fn the_last_line_covers_the_others() {
        let mut data = VectorData::default();
        let place = |x: f64| [2.0 + x * 1e-3, 47.0];
        for (from, to) in [(0, 3), (1, 2), (2, 4)] {
            data.lines
                .push((from..=to).map(|x| place(f64::from(x))).collect());
            data.close_feature();
        }
        let mesh = mesh(&data);
        let exact = &mesh.groups[0].levels[0].meshes[0];
        assert_eq!(sides(exact), [[0; 2], [1; 2], [2; 2], [2; 2]]);
        // Des points très proches : de loin, il n'en reste que les derniers.
        let mut data = VectorData::default();
        for rank in 0..2000 {
            data.points.push(place(f64::from(rank) * 1e-3));
            data.close_feature();
        }
        let mesh = self::mesh(&data);
        let last = &mesh.groups[0].levels.last().unwrap().meshes[0];
        assert!(last.owners.len() <= 4 * 1000, "la moitié au plus");
        assert!(last.owners.ends_with(&1999u32.to_le_bytes()));
    }

    #[test]
    fn far_away_versions_are_lighter_and_stay_on_real_corners() {
        let mesh = mesh(&parcels(150));
        assert!(mesh.groups.len() > 1);
        for group in &mesh.groups {
            assert!(group.levels.len() > 3, "{} versions", group.levels.len());
            let exact = group.levels[0].meshes.iter().flat_map(|mesh| corners(mesh));
            let exact: HashSet<[u32; 2]> = exact.collect();
            let whole = surface(&group.levels[0]);
            for pair in group.levels.windows(2) {
                assert!(pair[0].grid < pair[1].grid);
                assert!(strokes(&pair[1]) < strokes(&pair[0]));
                assert!(strokes(&pair[1]) > 0, "le groupe ne disparaît jamais");
                let mut simple = pair[1].meshes.iter().flat_map(|mesh| corners(mesh));
                assert!(simple.all(|corner| exact.contains(&corner)));
            }
            // Des parcelles deux fois plus grandes couvrent encore la même surface, à peu près.
            assert!(surface(&group.levels[1]) > 0.9 * whole);
            let last = group.levels.last().unwrap();
            assert!(strokes(last) < strokes(&group.levels[0]) / 20);
        }
    }

    #[test]
    fn a_huge_polygon_is_cut_without_losing_surface() {
        let ring = |size: f64, count: usize| -> Vec<Position> {
            let angle = |i: usize| (i % count) as f64 / count as f64 * TAU;
            let place = |i| [size * angle(i).cos(), size * angle(i).sin()];
            (0..=count).map(place).collect()
        };
        let data = polygons(vec![vec![ring(10.0, 200_000), ring(5.0, 1000)]]);
        let mesh = mesh(&data);
        let exact = &mesh.groups[0].levels[0];
        assert!(exact.meshes.len() > 3);
        assert!(
            exact
                .meshes
                .iter()
                .all(|m| m.corners.len() / 8 <= MAX_CORNERS)
        );
        assert_eq!(strokes(exact), 201_000);
        // Près de l'équateur, un degré mesure la même chose dans les deux sens, ou presque.
        let degree = 32f64.exp2() / 360.0;
        let expected = TAU / 2.0 * (100.0 - 25.0) * degree * degree;
        let found = surface(exact) / expected;
        assert!((found - 1.0).abs() < 0.01, "{found}");
    }

    #[test]
    fn positions_without_meaning_are_skipped() {
        let bad = [f64::NAN, 0.0];
        let data = VectorData {
            features: 3,
            points: vec![bad, [1.0, 1.0]],
            lines: vec![vec![[0.0, 0.0], bad, [1.0, 0.0]], vec![bad]],
            ..VectorData::default()
        };
        let mesh = mesh(&data);
        let [lines, points] = &mesh.groups[..] else {
            panic!("deux groupes attendus");
        };
        assert_eq!(strokes(&lines.levels[0]), 1);
        assert_eq!(corners(&points.levels[0].meshes[0]).len(), 1);
        assert_eq!(
            super::tests::mesh(&VectorData::default()),
            LayerMesh::default()
        );
    }

    #[test]
    fn preparing_twice_gives_the_same_layer() {
        assert!(mesh(&parcels(120)) == mesh(&parcels(120)));
    }
}
