//! Couches vecteur : envoi des géométries à la carte graphique, puis dessin.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gisele_core::camera::{FixedArea, GroundView};
use gisele_core::circles::{Circles, HIDING, Share};
use gisele_core::layer::Shape;
use gisele_core::style::{LayerStyle, srgb_to_linear};

use crate::heat::{GpuHeat, Heat, HeatTools, Seen};
use crate::mesh::{LayerMesh, MAX_CORNERS, Mesh};
use crate::{DEPTH_FORMAT, Scene};

/// Écart entre deux réglages, ou deux listes, dans un même tampon : les cartes graphiques
/// l'imposent.
pub(crate) const UNIFORM_STEP: u64 = 256;
const VIEW_SIZE: u64 = 128;
const PAINT_SIZE: u64 = 48;
/// Les maillages partagent des tampons de cette taille, au moins.
const PACKET: u64 = 1 << 20;
/// Taille des cases d'une version simplifiée, au plus, en pixels de l'écran. Au premier réglage,
/// l'écart ne se voit pas ; les suivants servent si l'image demande trop de travail.
const TOLERANCES: [f64; 5] = [1.0, 1.5, 2.0, 3.0, 6.0];
/// Triangles que la plus modeste des cartes graphiques visées dessine en une image, soixante
/// fois par seconde.
const MAX_WORK: f64 = 3e6;
/// Rapport entre le côté d'un polygone et l'épaisseur de son contour. Quand on s'éloigne, entre le
/// second et le premier, le contour prend la couleur de l'entité : sinon, il la cacherait.
const OUTLINE_FADE: [f64; 2] = [4.0, 10.0];
/// Épaisseur d'un contour, en pixels, à partir de laquelle on voit ses coins : ils demandent alors un
/// second dessin quand la couleur change d'un côté à l'autre.
const THICK_OUTLINE: f32 = 2.0;
/// Écart entre deux hachures, en pixels. Il varie avec le zoom, de part et d'autre de celui-ci.
const HATCH_STEP: f64 = 7.0;
/// Octets d'un cercle : sa place, sa taille et son entité.
const CIRCLE_SIZE: u64 = 16;
/// Diamètre, en pixels, sous lequel un cercle ne change plus aucune couleur.
const UNSEEN: f32 = 0.05;
/// Valeur du pochoir là où l'entité choisie est découpée ; zéro ailleurs.
const CUT: u32 = 1;

/// Ajouté au rang de la teinte d'une entité qui a sa taille, il la marque : des hachures sur son
/// cercle, de la couleur du contour, ou un filet au milieu de sa ligne. Le même que dans vector.wgsl.
pub const MARKED: u32 = 1 << 31;

/// Couleurs d'une entité.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tint {
    pub fill: [u8; 3],
    /// Contour des polygones et des points.
    pub outline: [u8; 3],
    /// Des hachures, de la couleur du contour, sur l'intérieur des polygones.
    pub hatched: bool,
}

/// Teinte de chaque entité d'une couche.
#[derive(Debug, Clone, PartialEq)]
pub struct Classes {
    /// Rang de la teinte de chaque entité, avec [`MARKED`] pour certaines.
    pub of: Arc<Vec<u32>>,
    pub tints: Arc<Vec<Tint>>,
}

/// Tailles des entités d'une couche, quand elles suivent une valeur. Des cercles remplacent ses
/// points ; ses polygones n'ont plus que les couleurs du style.
#[derive(Debug, Clone)]
pub struct Sizes {
    pub circles: Arc<Circles>,
    /// Épaisseur des lignes de chaque entité.
    pub widths: Arc<Vec<Share>>,
    /// Diamètre du plus grand cercle, et épaisseur du trait le plus large, en pixels.
    pub largest: f32,
    pub widest: f32,
    /// Opacité des cercles, en pour cent.
    pub opacity: u8,
    /// Des entités sont marquées : voir [`MARKED`].
    pub marked: bool,
}

impl PartialEq for Sizes {
    /// Les listes sont longues : les mêmes si elles sont au même endroit.
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.circles, &other.circles)
            && Arc::ptr_eq(&self.widths, &other.widths)
            && (self.largest, self.widest, self.opacity, self.marked)
                == (other.largest, other.widest, other.opacity, other.marked)
    }
}

/// Couche à dessiner.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawnLayer {
    pub id: u32,
    pub style: LayerStyle,
    /// Remplacent les couleurs du style, si les entités ont chacune les leurs.
    pub classes: Option<Classes>,
    /// Demandent aussi des `classes`.
    pub sizes: Option<Sizes>,
    /// Remplace les points par leur densité.
    pub heat: Option<Heat>,
    /// En pour cent, pour la couche entière. À 100, elle garde ses propres transparences.
    pub opacity: u8,
}

/// Entité à montrer autrement que le reste de sa couche. Elle y prend la place de l'originale,
/// avec la même opacité de couche.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Chosen {
    /// Couche où elle se trouve.
    pub layer: u32,
    /// Couche qui ne contient qu'elle.
    pub id: u32,
    pub style: LayerStyle,
    /// Opacité de ses points, en pour cent. Leur contour reste opaque.
    pub opacity: u8,
}

/// Ce que chaque réglage de couleur sert à peindre, dans l'ordre du dessin.
#[derive(Clone, Copy)]
enum Part {
    Fill,
    Outline,
    Line,
    Point,
    /// Cercles de [`Sizes`].
    Circle,
}

const PARTS: [Part; 4] = [Part::Fill, Part::Outline, Part::Line, Part::Point];

impl Part {
    fn kind(self) -> Shape {
        match self {
            Self::Fill | Self::Outline => Shape::Polygons,
            Self::Line => Shape::Lines,
            Self::Point | Self::Circle => Shape::Points,
        }
    }

    /// Faux si le style ne laisse rien à voir.
    fn is_seen(self, style: &LayerStyle) -> bool {
        match self {
            Self::Fill => style.fill_opacity > 0,
            Self::Outline => style.outline_width > 0.0,
            Self::Line | Self::Point | Self::Circle => true,
        }
    }

    /// Couleur, contour, taille et épaisseur du contour, comme `Paint` dans vector.wgsl.
    /// `outline` : part du contour des polygones qui garde sa propre couleur.
    fn paint(self, style: &LayerStyle, outline: f64) -> [f64; 11] {
        let (color, opacity, size) = match self {
            Self::Fill => (style.color, f64::from(style.fill_opacity) / 100.0, 0.0),
            Self::Outline => (style.outline, 1.0, style.outline_width),
            Self::Line => (style.color, 1.0, style.line_width),
            Self::Point | Self::Circle => (style.color, 1.0, style.point_size),
        };
        // Sans épaisseur, le contour teinterait quand même le bord lissé du point.
        let ring = if style.ring_width > 0.0 {
            style.ring
        } else {
            color
        };
        let [r, g, b] = srgb_to_linear(color);
        let [ring_r, ring_g, ring_b] = srgb_to_linear(ring);
        let (size, ring_size) = (f64::from(size), f64::from(style.ring_width));
        let faded = 1.0 - outline;
        [
            r, g, b, opacity, ring_r, ring_g, ring_b, 1.0, size, ring_size, faded,
        ]
    }
}

/// Réglages d'une couche dont les entités ont chacune leur taille : les lignes, puis les cercles.
fn sized_paints(style: &LayerStyle, sizes: &Sizes) -> [Vec<u8>; 2] {
    let mut lines = Part::Line.paint(style, 1.0);
    lines[8] = f64::from(sizes.widest);
    let mut circles = Part::Circle.paint(style, 1.0);
    circles[3] = f64::from(sizes.opacity) / 100.0;
    circles[8] = f64::from(sizes.largest);
    [lines, circles].map(|paint| floats(&paint))
}

/// Cercles d'une couche, sur la carte graphique.
struct GpuCircles {
    source: Arc<Circles>,
    /// Toutes les listes, l'une après l'autre.
    buffer: wgpu::Buffer,
}

impl GpuCircles {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, source: &Arc<Circles>) -> Self {
        let lists = || {
            let thinned = source.thinned.iter().map(|thinned| &thinned.list);
            [&source.list].into_iter().chain(thinned)
        };
        let size = lists().map(Vec::len).sum::<usize>() as u64 * CIRCLE_SIZE;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cercles"),
            size: size.max(CIRCLE_SIZE),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // `None` : aucun cercle, ou la carte graphique ne répond plus.
        let whole = wgpu::BufferSize::new(size);
        if let Some(mut bytes) = whole.and_then(|size| queue.write_buffer_with(&buffer, 0, size)) {
            let mut place = 0;
            for circle in lists().flatten() {
                let [x, y] = circle.at.map(u32::to_le_bytes);
                let share = circle.share.to_le_bytes();
                let parts = [x, y, share, circle.owner.to_le_bytes()];
                let end = place + CIRCLE_SIZE as usize;
                bytes
                    .slice(place..end)
                    .copy_from_slice(parts.as_flattened());
                place = end;
            }
        }
        Self {
            source: source.clone(),
            buffer,
        }
    }

    /// Ceux qui peuvent changer un pixel : les plus grands, puis ceux dont la taille est fixe.
    /// `wide` : place que prend le plus grand cercle sur la carte, en unités entières.
    fn seen(&self, sizes: &Sizes, wide: f64) -> [Range<u32>; 2] {
        let Circles { list, thinned, .. } = &*self.source;
        let thinned = if hides(sizes.opacity) {
            thinned
        } else {
            &[][..]
        };
        let (mut start, mut chosen) = (0, list);
        let mut next = list.len();
        for thinned in thinned.iter().take_while(|thinned| thinned.from <= wide) {
            (start, chosen) = (next, &thinned.list);
            next += thinned.list.len();
        }
        let fixed = chosen.partition_point(|circle| circle.share > 0.0);
        let seen = chosen.partition_point(|circle| circle.share * sizes.largest >= UNSEEN);
        [0..seen, fixed..chosen.len()]
            .map(|range| (start + range.start) as u32..(start + range.end) as u32)
    }
}

/// Vrai si assez de cercles de cette opacité cachent ce qui est dessous. Très pâles, ils le laissent
/// deviner : il faut alors tout dessiner.
fn hides(opacity: u8) -> bool {
    (1.0 - f64::from(opacity) / 100.0).powi(i32::from(HIDING)) < 0.01
}

/// Maillages envoyés ensemble : leurs sommets, leurs traits, leurs triangles, l'entité de chaque
/// sommet, puis celles de chaque trait.
struct Packet {
    buffer: wgpu::Buffer,
    /// Où commence chaque liste, en octets.
    starts: [u64; 5],
    /// Sommets et traits, tels que les lit le dessin des traits.
    strokes: wgpu::BindGroup,
}

/// Maillage sur la carte graphique : ses parts des trois listes de son paquet, comptées en
/// sommets, en traits et en numéros de sommet.
#[derive(Clone)]
struct GpuMesh {
    area: FixedArea,
    packet: usize,
    /// Sommet à partir duquel comptent ses traits et ses triangles. Des maillages voisins ont le
    /// même : ils se dessinent d'un coup.
    base: u32,
    corners: Range<u32>,
    strokes: Range<u32>,
    triangles: Range<u32>,
}

struct GpuLevel {
    grid: u32,
    meshes: Vec<GpuMesh>,
    /// Nombre de maillages pas encore envoyés : la version ne sert qu'une fois complète.
    missing: usize,
}

struct GpuGroup {
    kind: Shape,
    area: FixedArea,
    /// De la version exacte à la plus simple.
    levels: Vec<GpuLevel>,
}

impl GpuGroup {
    /// Version la plus simple dont l'écart ne se voit pas. Si elle n'est pas encore envoyée,
    /// une plus simple la remplace.
    fn level(&self, unit_size: f64, tolerance: f64) -> Option<&GpuLevel> {
        let simple = |level: &GpuLevel| f64::from(level.grid).exp2() * unit_size <= tolerance;
        let wanted = self.levels.iter().rposition(simple).unwrap_or(0);
        self.levels[wanted..]
            .iter()
            .find(|level| level.missing == 0)
    }
}

/// Maillage à envoyer, et sa place.
struct Waiting {
    group: usize,
    level: usize,
    /// La dernière part en premier.
    order: (bool, u32),
    /// Voir [`GpuMesh::base`].
    base: u32,
    mesh: Arc<Mesh>,
}

/// Écart que l'on peut accepter, en pixels. Au-delà de 3, il se verrait, sauf sous un trait épais.
fn coarsest(kind: Shape, style: &LayerStyle) -> f64 {
    let width = match kind {
        Shape::Polygons => style.outline_width,
        Shape::Lines => style.line_width,
        Shape::Points => 0.0,
    };
    (f64::from(width) * 0.6).max(3.0)
}

/// Géométries d'une couche, partagées avec ses copies.
struct Geometry {
    groups: Vec<GpuGroup>,
    /// Côté habituel d'un polygone, en unités entières.
    side: f64,
    packets: Vec<Packet>,
    /// La version la plus simple de chaque groupe est à la fin, et part en premier : la couche
    /// apparaît tout de suite en entier, puis se précise.
    waiting: Vec<Waiting>,
}

impl Geometry {
    fn new(mesh: LayerMesh) -> Self {
        let mut waiting = Vec::new();
        let mut groups = Vec::new();
        let side = usual_side(mesh.groups.iter().map(|group| group.polygons).collect());
        for (group, shapes) in mesh.groups.into_iter().enumerate() {
            let mut levels = Vec::new();
            let simplest = shapes.levels.len() - 1;
            for (level, version) in shapes.levels.into_iter().enumerate() {
                let grid = version.grid;
                levels.push(GpuLevel {
                    grid,
                    meshes: Vec::new(),
                    missing: version.meshes.len(),
                });
                waiting.extend(version.meshes.into_iter().map(|mesh| Waiting {
                    group,
                    level,
                    order: (level == simplest, grid),
                    base: 0,
                    mesh,
                }));
            }
            groups.push(GpuGroup {
                kind: shapes.kind,
                area: shapes.area,
                levels,
            });
        }
        waiting.sort_by_key(|waiting| waiting.order);
        Self {
            groups,
            side,
            packets: Vec::new(),
            waiting,
        }
    }

    /// Ce qui est à l'écran, dans la version qui convient à son éloignement, paquet par paquet.
    fn shown(&self, ground: &GroundView, style: &LayerStyle, tolerance: f64) -> Vec<Shown> {
        let mut shown = Vec::new();
        for (copy, turn) in (0..).zip(ground.copies.clone()) {
            for group in &self.groups {
                let size = ground.unit_size(group.area, turn);
                let tolerance = tolerance.min(coarsest(group.kind, style));
                let Some(level) = size.and_then(|size| group.level(size, tolerance)) else {
                    continue;
                };
                let meshes = level.meshes.iter();
                let seen = meshes.filter(|mesh| ground.unit_size(mesh.area, turn).is_some());
                shown.extend(seen.map(|mesh| Shown {
                    copy,
                    kind: group.kind,
                    mesh: mesh.clone(),
                }));
            }
        }
        shown.sort_by_key(|shown| (shown.copy, shown.mesh.packet, shown.mesh.corners.start));
        shown.dedup_by(|next, last| last.extend(next));
        shown
    }

    /// Envoie quelques maillages, dans un même tampon.
    fn send(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, layout: &wgpu::BindGroupLayout) {
        let mut size = 0;
        let mut meshes = Vec::new();
        while size < PACKET
            && let Some(next) = self.waiting.pop()
        {
            size += next.mesh.size() as u64;
            meshes.push(next);
        }
        let (mut base, mut end) = (0, 0);
        for waiting in &mut meshes {
            let start = end;
            end += (waiting.mesh.corners.len() / 8) as u32;
            if end - base > MAX_CORNERS as u32 {
                base = start;
            }
            waiting.base = base;
            Arc::make_mut(&mut waiting.mesh).shift((start - base) as u16);
        }
        let lists: [fn(&Mesh) -> &[u8]; 5] = [
            |m| &m.corners,
            |m| &m.strokes,
            |m| &m.triangles,
            |m| &m.owners,
            |m| &m.sides,
        ];
        let mut size = 0;
        let ranges = lists.map(|list| {
            let start = size;
            size += meshes
                .iter()
                .map(|m| list(&m.mesh).len() as u64)
                .sum::<u64>();
            let range = start..size;
            // Une liste vide garde une place : la carte graphique refuse une part sans octet.
            size = (size + 1).next_multiple_of(UNIFORM_STEP);
            range
        });
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("couche"),
            size,
            usage: wgpu::BufferUsages::VERTEX
                | wgpu::BufferUsages::INDEX
                | wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // `None` : la carte graphique ne répond plus, ce que l'affichage signale de son côté.
        let whole = wgpu::BufferSize::new(size);
        if let Some(mut bytes) = whole.and_then(|size| queue.write_buffer_with(&buffer, 0, size)) {
            for (list, range) in lists.iter().zip(&ranges) {
                let mut start = range.start as usize;
                for part in meshes.iter().map(|waiting| list(&waiting.mesh)) {
                    let end = start + part.len();
                    bytes.slice(start..end).copy_from_slice(part);
                    start = end;
                }
            }
        }
        let entry = |binding: u32, list: usize| wgpu::BindGroupEntry {
            binding,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &buffer,
                offset: ranges[list].start,
                size: wgpu::BufferSize::new((ranges[list].end - ranges[list].start).max(8)),
            }),
        };
        let strokes = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("traits"),
            layout,
            entries: &[entry(0, 0), entry(1, 1), entry(2, 4)],
        });
        let mut ends = [0; 3];
        for waiting in meshes {
            // Octets par sommet, par trait et par numéro de sommet.
            let base = waiting.base;
            let [corners, strokes, triangles] = [(0, 8), (1, 4), (2, 2)].map(|(i, item)| {
                let start = ends[i];
                ends[i] += (lists[i](&waiting.mesh).len() / item) as u32;
                start..ends[i]
            });
            let level = &mut self.groups[waiting.group].levels[waiting.level];
            level.missing -= 1;
            level.meshes.push(GpuMesh {
                area: waiting.mesh.area,
                packet: self.packets.len(),
                base,
                corners,
                strokes,
                triangles,
            });
        }
        self.packets.push(Packet {
            starts: ranges.map(|range| range.start),
            buffer,
            strokes,
        });
    }
}

/// Côté du polygone du milieu d'une couche, d'après ses groupes : nombre de polygones, et côté.
fn usual_side(mut groups: Vec<(usize, f64)>) -> f64 {
    groups.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut left = groups.iter().map(|(count, _)| count).sum::<usize>() / 2;
    let middle = groups.iter().find(|(count, _)| {
        let found = left < *count;
        left = left.saturating_sub(*count);
        found
    });
    middle.map_or(0.0, |(_, side)| *side)
}

/// Part que garde le contour de polygones de ce côté, en pixels : voir [`Part::paint`].
fn outline_share(side: f64, width: f32) -> f64 {
    let [none, whole] = OUTLINE_FADE.map(|times| times * f64::from(width));
    ((side - none) / (whole - none).max(f64::MIN_POSITIVE)).clamp(0.0, 1.0)
}

/// Teintes des entités, sur la carte graphique.
struct GpuClasses {
    source: Classes,
    widths: Option<Arc<Vec<Share>>>,
    tints: wgpu::Buffer,
    group: wgpu::BindGroup,
}

impl GpuClasses {
    fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        source: &Classes,
        widths: Option<&Arc<Vec<Share>>>,
    ) -> Self {
        let list = |label, bytes: &[u8]| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: (bytes.len() as u64).max(32),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&buffer, 0, bytes);
            buffer
        };
        let of: Vec<u8> = source.of.iter().flat_map(|c| c.to_le_bytes()).collect();
        let of = list("classes", &of);
        let tints = list("teintes", &tint_bytes(&source.tints));
        let shares = widths.iter().flat_map(|widths| widths.iter());
        let shares: Vec<u8> = shares.flat_map(|share| share.to_le_bytes()).collect();
        let shares = list("épaisseurs", &shares);
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("classes"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: of.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: tints.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: shares.as_entire_binding(),
                },
            ],
        });
        Self {
            source: source.clone(),
            widths: widths.cloned(),
            tints,
            group,
        }
    }

    /// Changer une couleur ne renvoie qu'elles. Faux s'il faut tout refaire.
    fn follow(
        &mut self,
        queue: &wgpu::Queue,
        source: &Classes,
        widths: Option<&Arc<Vec<Share>>>,
    ) -> bool {
        let same_widths = match (&self.widths, widths) {
            (Some(known), Some(widths)) => Arc::ptr_eq(known, widths),
            (known, widths) => known.is_none() && widths.is_none(),
        };
        let same = self.source.tints.len() == source.tints.len() && self.source.of == source.of;
        if !same_widths || !same {
            return false;
        }
        if self.source.tints != source.tints {
            queue.write_buffer(&self.tints, 0, &tint_bytes(&source.tints));
            self.source.tints = source.tints.clone();
        }
        true
    }
}

fn tint_bytes(tints: &[Tint]) -> Vec<u8> {
    let colors = tints.iter().flat_map(|tint| {
        let hatched = f64::from(u8::from(tint.hatched));
        [(tint.fill, hatched), (tint.outline, 1.0)]
    });
    colors
        .flat_map(|(color, last)| {
            let [r, g, b] = srgb_to_linear(color);
            floats(&[r, g, b, last])
        })
        .collect()
}

/// `hatch_across` et `hatch_depth`, dans vector.wgsl : de l'écran vers le sol, puis vers le rang
/// d'une hachure. Leur écart au sol double ou se divise par deux quand on change de zoom, pour
/// qu'elles ne glissent pas sur la carte.
fn hatching(matrix: &[[f32; 4]; 4], ground: &GroundView) -> [f64; 8] {
    // Ce que la vue fait d'un point du sol, sans la profondeur.
    let [x, y, _, origin] = matrix.map(|[x, y, _, w]| [x, y, w].map(f64::from));
    let cross =
        |a: [f64; 3], b: [f64; 3]| [(1, 2), (2, 0), (0, 1)].map(|(i, j)| a[i] * b[j] - a[j] * b[i]);
    // L'inverse, à un facteur près.
    let [east, south, depth] = [cross(y, origin), cross(origin, x), cross(x, y)];
    // De biais, vers le sud-est. Un tour du monde en contient un nombre entier.
    let widest = ground.fixed_size / 2f64.sqrt();
    let halvings = (widest / HATCH_STEP).log2().round().clamp(0.0, 31.0);
    let step = widest / halvings.exp2();
    let center = ground.center[0].wrapping_add(ground.center[1]);
    let first = f64::from(center << halvings as u32) / 32f64.exp2();
    let across = |k: usize| (east[k] + south[k]) / 2f64.sqrt() / step + first * depth[k];
    let scaled = |value: f64| value / depth[2];
    let ([a, b, c], [d, e, f]) = ([0, 1, 2].map(across).map(scaled), depth.map(scaled));
    [a, b, c, 0.0, d, e, f, 0.0]
}

struct GpuLayer {
    /// Numéro de ses géométries.
    geometry: u32,
    paints: wgpu::Buffer,
    paint_group: wgpu::BindGroup,
    classes: Option<GpuClasses>,
    circles: Option<GpuCircles>,
    heat: Option<GpuHeat>,
}

/// Vrai si une couche dont les entités ont chacune leur taille montre ces géométries.
fn is_seen(kind: Shape, style: &LayerStyle) -> bool {
    match kind {
        Shape::Polygons => Part::Fill.is_seen(style) || Part::Outline.is_seen(style),
        Shape::Lines => true,
        Shape::Points => false,
    }
}

/// Maillage à dessiner sur cette image.
struct Shown {
    copy: u32,
    kind: Shape,
    mesh: GpuMesh,
}

impl Shown {
    /// Ajoute le maillage suivant, si un seul dessin suffit pour les deux.
    fn extend(&mut self, next: &Self) -> bool {
        let follows = |a: &Range<u32>, b: &Range<u32>| a.end == b.start;
        let (last, mesh) = (&mut self.mesh, &next.mesh);
        let joined = (self.copy, self.kind, last.packet, last.base)
            == (next.copy, next.kind, mesh.packet, mesh.base)
            && follows(&last.corners, &mesh.corners)
            && follows(&last.strokes, &mesh.strokes)
            && follows(&last.triangles, &mesh.triangles);
        if joined {
            last.area = last.area.union(mesh.area);
            last.corners.end = mesh.corners.end;
            last.strokes.end = mesh.strokes.end;
            last.triangles.end = mesh.triangles.end;
        }
        joined
    }

    /// Travail demandé à la carte graphique, en triangles. Un trait épais ou un gros point en
    /// vaut plusieurs, selon les pixels qu'il couvre : de loin, un trait est plus large que long.
    fn work(&self, style: &LayerStyle) -> f64 {
        let mesh = &self.mesh;
        let strokes = |width: f32| match width {
            0.0 => 0.0,
            // Avec le pixel qui lisse chaque bord.
            width => mesh.strokes.len() as f64 * (f64::from(width + 2.0) / 3.0).powi(2),
        };
        match self.kind {
            Shape::Polygons => strokes(style.outline_width) + mesh.triangles.len() as f64 / 3.0,
            Shape::Lines => strokes(style.line_width),
            Shape::Points => {
                let width = f64::from(style.point_size + 2.0 * style.ring_width);
                mesh.corners.len() as f64 * (width * width / 18.0).max(1.0)
            }
        }
    }
}

/// Programmes d'une couche : polygones, traits, points.
struct Pipelines {
    fill: wgpu::RenderPipeline,
    /// Si les polygones ont chacun leur contour : ce qui le dessine, puis ce qui reprend ses coins.
    outline: Option<[wgpu::RenderPipeline; 2]>,
    line: wgpu::RenderPipeline,
    point: wgpu::RenderPipeline,
}

/// Ce qu'il y a d'une couche à l'écran.
struct Ready {
    layer: DrawnLayer,
    /// Son rang parmi toutes celles de la scène.
    place: usize,
    shown: Vec<Shown>,
    /// Copies du monde où ses cercles sont à l'écran, et place qu'y prend le plus grand, en unités
    /// entières.
    circles: Vec<(u32, f64)>,
    heat: Option<Seen>,
    /// Voir [`Part::paint`].
    outline: f64,
}

pub struct VectorLayers {
    plain: Pipelines,
    /// Quand chaque entité a sa couleur.
    own: Pipelines,
    /// Quand chaque entité a sa taille : lignes, puis cercles.
    sized_line: wgpu::RenderPipeline,
    /// Filet des lignes marquées, posé sur elles.
    sized_core: wgpu::RenderPipeline,
    circle: wgpu::RenderPipeline,
    heat: HeatTools,
    /// Découpe un polygone dans le pochoir, sans rien peindre.
    stencil: wgpu::RenderPipeline,
    view_layout: wgpu::BindGroupLayout,
    paint_layout: wgpu::BindGroupLayout,
    strokes_layout: wgpu::BindGroupLayout,
    classes_layout: wgpu::BindGroupLayout,
    /// Un réglage de vue par copie visible du monde.
    views: wgpu::Buffer,
    view_group: wgpu::BindGroup,
    layers: HashMap<u32, GpuLayer>,
    geometries: HashMap<u32, Geometry>,
    next_geometry: u32,
    /// Couches à dessiner, de bas en haut.
    order: Vec<Ready>,
    chosen: Option<(Chosen, Vec<Shown>)>,
}

impl VectorLayers {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vecteur"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(include_str!("view.wgsl"), include_str!("vector.wgsl")).into(),
            ),
        });
        let view_layout = uniform_layout(device, VIEW_SIZE);
        let paint_layout = uniform_layout(device, PAINT_SIZE);
        let strokes_layout = lists_layout(device, "traits", 3);
        let classes_layout = lists_layout(device, "classes", 3);
        let groups = [
            Some(&view_layout),
            Some(&paint_layout),
            Some(&strokes_layout),
            Some(&classes_layout),
        ];
        // Les cercles ont leurs propres sommets, qui ne sont ceux d'aucun trait.
        let circles = [groups[0], groups[1], None, groups[3]];
        let [plain, own, alone] = [&groups[..3], &groups, &circles].map(|groups| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("vecteur"),
                bind_group_layouts: groups,
                immediate_size: 0,
            })
        });
        let pipeline = |layout, vertex, fragment, topology, buffers: &[_], stencil, write_mask| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(vertex),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vertex),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: wgpu::PrimitiveState {
                    topology,
                    ..Default::default()
                },
                // Posé au sol, comme le fond : c'est l'ordre des couches qui compte.
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::Always),
                    stencil: wgpu::StencilState {
                        front: stencil,
                        back: stencil,
                        read_mask: 0xff,
                        write_mask: 0xff,
                    },
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let place = wgpu::vertex_attr_array![0 => Uint32x2];
        let places = |step_mode| {
            Some(wgpu::VertexBufferLayout {
                array_stride: 8,
                step_mode,
                attributes: &place,
            })
        };
        let owner = wgpu::vertex_attr_array![1 => Uint32];
        let owners = |step_mode| {
            Some(wgpu::VertexBufferLayout {
                array_stride: 4,
                step_mode,
                attributes: &owner,
            })
        };
        let (each, shared) = (wgpu::VertexStepMode::Vertex, wgpu::VertexStepMode::Instance);
        let (list, strip) = (
            wgpu::PrimitiveTopology::TriangleList,
            wgpu::PrimitiveTopology::TriangleStrip,
        );
        let (ignore, all) = (wgpu::StencilFaceState::IGNORE, wgpu::ColorWrites::ALL);
        let cut = wgpu::StencilFaceState {
            pass_op: wgpu::StencilOperation::Replace,
            ..ignore
        };
        let inside = wgpu::StencilFaceState {
            compare: wgpu::CompareFunction::Equal,
            ..ignore
        };
        let (views, view_group) = uniforms(device, &view_layout, VIEW_SIZE, 4);
        Self {
            heat: HeatTools::new(device, format, &view_layout),
            plain: Pipelines {
                fill: pipeline(
                    &plain,
                    "vs_fill",
                    "fs_fill",
                    list,
                    &[places(each)],
                    inside,
                    all,
                ),
                outline: None,
                line: pipeline(&plain, "vs_line", "fs_line", list, &[], ignore, all),
                point: pipeline(
                    &plain,
                    "vs_point",
                    "fs_point",
                    strip,
                    &[places(shared)],
                    ignore,
                    all,
                ),
            },
            own: Pipelines {
                fill: pipeline(
                    &own,
                    "vs_own_fill",
                    "fs_own_fill",
                    list,
                    &[places(each), owners(each)],
                    inside,
                    all,
                ),
                outline: Some(["fs_outline", "fs_outline_body"].map(|fragment| {
                    pipeline(&own, "vs_own_outline", fragment, list, &[], ignore, all)
                })),
                line: pipeline(&own, "vs_own_line", "fs_line", list, &[], ignore, all),
                point: pipeline(
                    &own,
                    "vs_own_point",
                    "fs_point",
                    strip,
                    &[places(shared), owners(shared)],
                    ignore,
                    all,
                ),
            },
            sized_line: pipeline(&own, "vs_sized_line", "fs_line", list, &[], ignore, all),
            sized_core: pipeline(&own, "vs_sized_core", "fs_line", list, &[], ignore, all),
            circle: pipeline(
                &alone,
                "vs_circle",
                "fs_circle",
                strip,
                &[Some(wgpu::VertexBufferLayout {
                    array_stride: CIRCLE_SIZE,
                    step_mode: shared,
                    attributes: &wgpu::vertex_attr_array![0 => Uint32x2, 1 => Float32, 2 => Uint32],
                })],
                ignore,
                all,
            ),
            stencil: pipeline(
                &plain,
                "vs_fill",
                "fs_fill",
                list,
                &[places(each)],
                cut,
                wgpu::ColorWrites::empty(),
            ),
            view_layout,
            paint_layout,
            strokes_layout,
            classes_layout,
            views,
            view_group,
            layers: HashMap::new(),
            geometries: HashMap::new(),
            next_geometry: 0,
            order: Vec::new(),
            chosen: None,
        }
    }

    /// Ajoute ou remplace une couche. Ses géométries partent ensuite avec [`Self::upload`].
    pub fn add(&mut self, device: &wgpu::Device, id: u32, mesh: LayerMesh) {
        let geometry = self.next_geometry;
        self.next_geometry += 1;
        self.geometries.insert(geometry, Geometry::new(mesh));
        self.insert(device, id, geometry);
    }

    pub fn duplicate(&mut self, device: &wgpu::Device, id: u32, copy: u32) {
        if let Some(layer) = self.layers.get(&id) {
            self.insert(device, copy, layer.geometry);
        }
    }

    /// Les géométries peuvent être partagées, pas les couleurs : chaque couche a les siennes.
    fn insert(&mut self, device: &wgpu::Device, id: u32, geometry: u32) {
        let (paints, paint_group) = uniforms(
            device,
            &self.paint_layout,
            PAINT_SIZE,
            PARTS.len() as u64 + 1,
        );
        let layer = GpuLayer {
            geometry,
            paints,
            paint_group,
            classes: None,
            circles: None,
            heat: None,
        };
        self.layers.insert(id, layer);
        self.forget_unused();
    }

    pub fn remove(&mut self, id: u32) {
        self.layers.remove(&id);
        self.forget_unused();
    }

    fn forget_unused(&mut self) {
        let layers = &self.layers;
        self.geometries
            .retain(|id, _| layers.values().any(|layer| layer.geometry == *id));
    }

    /// Envoie des géométries en attente, les plus simples d'abord, pendant `budget`.
    /// Vrai s'il en reste.
    pub fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, budget: Duration) -> bool {
        let started = Instant::now();
        loop {
            let next = self.geometries.values_mut();
            let next = next.max_by_key(|geometry| geometry.waiting.last().map(|w| w.order));
            let Some(geometry) = next.filter(|geometry| !geometry.waiting.is_empty()) else {
                return false;
            };
            geometry.send(device, queue, &self.strokes_layout);
            if started.elapsed() > budget {
                return self.geometries.values().any(|g| !g.waiting.is_empty());
            }
        }
    }

    /// Envoie la vue et les couleurs à la carte graphique. `size` : celle de l'écran, en pixels.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &Scene,
        size: wgpu::Extent3d,
    ) {
        let Scene { matrix, ground, .. } = scene;
        let (layers, chosen) = (scene.layers, scene.chosen);
        for tolerance in TOLERANCES {
            let known = layers.iter().enumerate().filter_map(|(place, layer)| {
                let geometry = &self.geometries[&self.layers.get(&layer.id)?.geometry];
                let side = geometry.side * ground.fixed_size / 32f64.exp2();
                let mut shown = geometry.shown(ground, &layer.style, tolerance);
                if layer.sizes.is_some() {
                    // Les cercles remplacent les points.
                    shown.retain(|shown| is_seen(shown.kind, &layer.style));
                }
                if layer.heat.as_ref().is_some_and(|heat| !heat.shown) {
                    shown.clear();
                }
                let sizes = layer.sizes.as_ref();
                let circles = sizes.and_then(|sizes| Some((sizes.circles.area?, sizes.largest)));
                let circles = circles.into_iter().flat_map(|(area, largest)| {
                    let largest = f64::from(largest) * ground.viewport.scale;
                    let copies = (0..).zip(ground.copies.clone());
                    copies.filter_map(move |(copy, turn)| {
                        Some((copy, largest / ground.unit_size(area, turn)?))
                    })
                });
                Some(Ready {
                    layer: layer.clone(),
                    place,
                    shown,
                    circles: circles.collect(),
                    heat: layer.heat.as_ref().and_then(|heat| heat.seen(ground)),
                    outline: outline_share(side, layer.style.outline_width),
                })
            });
            // Une couche hors de l'écran ne coûte rien, même transparente.
            self.order = (known.filter(|ready| {
                !ready.shown.is_empty() || !ready.circles.is_empty() || ready.heat.is_some()
            }))
            .collect();
            let work = |ready: &Ready| -> f64 {
                let shown = ready.shown.iter();
                shown.map(|shown| shown.work(&ready.layer.style)).sum()
            };
            // Une seule entité : son travail ne compte pas.
            self.chosen = chosen.and_then(|chosen| {
                let geometry = &self.geometries[&self.layers.get(&chosen.id)?.geometry];
                Some((chosen, geometry.shown(ground, &chosen.style, tolerance)))
            });
            if self.order.iter().map(work).sum::<f64>() <= MAX_WORK {
                break;
            }
        }
        let drawn = self.order.iter();
        let drawn = drawn.map(|ready| (&ready.layer, ready.outline));
        let styles = drawn.map(|(layer, outline)| (layer.id, &layer.style, outline));
        let own = chosen.iter().map(|chosen| (chosen.id, &chosen.style, 1.0));
        for (id, style, outline) in styles.chain(own) {
            let Some(layer) = self.layers.get(&id) else {
                continue;
            };
            for (i, part) in PARTS.iter().enumerate() {
                let paint = floats(&part.paint(style, outline));
                queue.write_buffer(&layer.paints, i as u64 * UNIFORM_STEP, &paint);
            }
        }
        let own = chosen.and_then(|chosen| Some((chosen, self.layers.get(&chosen.id)?)));
        if let Some((chosen, layer)) = own {
            let mut paint = Part::Point.paint(&chosen.style, 1.0);
            paint[3] = f64::from(chosen.opacity) / 100.0;
            let place = Part::Point as u64 * UNIFORM_STEP;
            queue.write_buffer(&layer.paints, place, &floats(&paint));
        }
        for ready in &self.order {
            let drawn = &ready.layer;
            let Some(layer) = self.layers.get_mut(&drawn.id) else {
                continue;
            };
            if let (Some(heat), Some(seen)) = (&drawn.heat, &ready.heat) {
                if !(layer.heat.as_ref()).is_some_and(|known| known.is_from(&heat.density)) {
                    layer.heat = Some(GpuHeat::new(device, queue, &self.heat, &heat.density));
                }
                if let Some(own) = &mut layer.heat {
                    own.prepare(device, queue, &self.heat, (heat, seen), ground, size);
                }
            } else {
                layer.heat = None;
            }
            let sizes = drawn.sizes.as_ref();
            if let Some(sizes) = sizes {
                let known = layer.circles.as_ref();
                if !known.is_some_and(|known| Arc::ptr_eq(&known.source, &sizes.circles)) {
                    layer.circles = Some(GpuCircles::new(device, queue, &sizes.circles));
                }
                let paints = sized_paints(&drawn.style, sizes);
                for (part, paint) in [Part::Line, Part::Circle].iter().zip(paints) {
                    queue.write_buffer(&layer.paints, *part as u64 * UNIFORM_STEP, &paint);
                }
            } else {
                layer.circles = None;
            }
            let Some(classes) = &drawn.classes else {
                layer.classes = None;
                continue;
            };
            let widths = sizes.map(|sizes| &sizes.widths);
            let known = layer.classes.as_mut();
            if !known.is_some_and(|known| known.follow(queue, classes, widths)) {
                let new = GpuClasses::new(device, queue, &self.classes_layout, classes, widths);
                layer.classes = Some(new);
            }
        }
        if self.order.is_empty() {
            return;
        }
        let copies = ground.copies.len() as u64;
        let needed = copies * UNIFORM_STEP;
        if needed > self.views.size() {
            (self.views, self.view_group) = uniforms(device, &self.view_layout, VIEW_SIZE, copies);
        }
        let view = ground.viewport;
        let hatching = floats(&hatching(matrix, ground));
        for (i, copy) in ground.copies.clone().enumerate() {
            let mut data = bytes(matrix);
            data.extend(ground.center.into_iter().flat_map(u32::to_le_bytes));
            data.extend(floats(&[view.width / 2.0, view.height / 2.0]));
            data.extend(copy.to_le_bytes());
            data.extend(floats(&[
                ground.fixed_size / 32f64.exp2(),
                ground.fixed_size,
                1.0 / view.scale,
            ]));
            data.extend(&hatching);
            queue.write_buffer(&self.views, i as u64 * UNIFORM_STEP, &data);
        }
    }

    /// Prépare les cartes de densité, avant le dessin des couches.
    pub fn spread(&self, encoder: &mut wgpu::CommandEncoder) {
        for heat in self.order.iter().filter_map(|ready| self.heat_of(ready)) {
            self.heat.spread(encoder, &self.view_group, heat);
        }
    }

    fn heat_of(&self, ready: &Ready) -> Option<&GpuHeat> {
        ready.heat.as_ref()?;
        self.layers.get(&ready.layer.id)?.heat.as_ref()
    }

    /// Couches à dessiner, de bas en haut : leur rang dans la scène, et leur opacité.
    pub fn order(&self) -> impl Iterator<Item = (usize, u8)> {
        let order = self.order.iter();
        order.map(|ready| (ready.place, ready.layer.opacity))
    }

    /// Dessine une couche, désignée par sa place dans [`Self::order`], sans tenir compte de son
    /// opacité.
    pub fn draw(&self, pass: &mut wgpu::RenderPass, rank: usize) {
        if let Some(ready) = self.order.get(rank) {
            let Ready { layer, shown, .. } = ready;
            if let Some(heat) = self.heat_of(ready) {
                self.heat.lay(pass, &self.view_group, heat);
            }
            let sized = layer.sizes.is_some() && layer.classes.is_some();
            let pipelines = match layer.classes {
                // Ses polygones ne sont qu'un fond, de la même couleur partout.
                Some(_) if !sized => &self.own,
                _ => &self.plain,
            };
            let marked = layer.sizes.as_ref().is_some_and(|sizes| sizes.marked);
            let lines = match (sized, marked) {
                (true, true) => &[&self.sized_line, &self.sized_core][..],
                (true, false) => &[&self.sized_line],
                _ => &[&pipelines.line],
            };
            let chosen = self.chosen.as_ref();
            let chosen = chosen.filter(|(chosen, _)| chosen.layer == layer.id);
            if let Some((chosen, own)) = chosen {
                // L'intérieur de la couche s'arrête au bord de l'entité choisie : le sien n'est pas
                // posé par-dessus un autre, et le fond se voit autant qu'ailleurs.
                let cut = |pass: &mut wgpu::RenderPass, reference| {
                    pass.set_stencil_reference(reference);
                    self.draw_part(pass, chosen.id, own, Part::Fill, &self.stencil);
                };
                cut(pass, CUT);
                pass.set_stencil_reference(0);
                self.draw_parts(
                    pass,
                    layer.id,
                    &layer.style,
                    shown,
                    (pipelines, lines),
                    &PARTS,
                );
                pass.set_stencil_reference(CUT);
                // Un trait recouvre l'original.
                let plain = (&self.plain, &[&self.plain.line][..]);
                self.draw_parts(pass, chosen.id, &chosen.style, own, plain, &PARTS[..3]);
                cut(pass, 0);
            } else {
                self.draw_parts(
                    pass,
                    layer.id,
                    &layer.style,
                    shown,
                    (pipelines, lines),
                    &PARTS,
                );
            }
            if let Some(sizes) = &layer.sizes {
                self.draw_circles(pass, layer.id, sizes, &ready.circles);
            }
            // Un point ou un cercle aussi : au-dessus de tous les autres, même s'il était caché.
            if let Some((chosen, own)) = chosen {
                self.draw_part(pass, chosen.id, own, Part::Point, &self.plain.point);
            }
        }
    }

    fn draw_circles(
        &self,
        pass: &mut wgpu::RenderPass,
        id: u32,
        sizes: &Sizes,
        copies: &[(u32, f64)],
    ) {
        let layer = &self.layers[&id];
        let (Some(circles), Some(classes)) = (&layer.circles, &layer.classes) else {
            return;
        };
        pass.set_pipeline(&self.circle);
        let paint = Part::Circle as u32 * UNIFORM_STEP as u32;
        pass.set_bind_group(1, &layer.paint_group, &[paint]);
        pass.set_bind_group(3, &classes.group, &[]);
        pass.set_vertex_buffer(0, circles.buffer.slice(..));
        for (copy, wide) in copies {
            pass.set_bind_group(0, &self.view_group, &[copy * UNIFORM_STEP as u32]);
            for range in circles.seen(sizes, *wide) {
                pass.draw(0..4, range);
            }
        }
    }

    /// `lines` : dessins des lignes, l'un sur l'autre.
    fn draw_parts(
        &self,
        pass: &mut wgpu::RenderPass,
        id: u32,
        style: &LayerStyle,
        shown: &[Shown],
        (pipelines, lines): (&Pipelines, &[&wgpu::RenderPipeline]),
        parts: &[Part],
    ) {
        for part in (parts.iter().copied()).filter(|part| part.is_seen(style)) {
            let outlines;
            let drawings = match (part, &pipelines.outline) {
                (Part::Fill, _) => &[&pipelines.fill][..],
                (Part::Outline, Some(both)) => {
                    outlines = both.each_ref();
                    let thick = style.outline_width > THICK_OUTLINE;
                    if thick { &outlines } else { &outlines[..1] }
                }
                (Part::Outline, _) => &[&pipelines.line],
                (Part::Line, _) => lines,
                (Part::Point | Part::Circle, _) => &[&pipelines.point],
            };
            for pipeline in drawings {
                self.draw_part(pass, id, shown, part, pipeline);
            }
        }
    }

    fn draw_part(
        &self,
        pass: &mut wgpu::RenderPass,
        id: u32,
        shown: &[Shown],
        part: Part,
        pipeline: &wgpu::RenderPipeline,
    ) {
        let mut shown = shown
            .iter()
            .filter(|shown| shown.kind == part.kind())
            .peekable();
        if shown.peek().is_none() {
            return;
        }
        let layer = &self.layers[&id];
        let packets = &self.geometries[&layer.geometry].packets;
        pass.set_pipeline(pipeline);
        pass.set_bind_group(1, &layer.paint_group, &[part as u32 * UNIFORM_STEP as u32]);
        if let Some(classes) = &layer.classes {
            pass.set_bind_group(3, &classes.group, &[]);
        }
        let (mut copy, mut packet) = (None, None);
        for Shown {
            mesh, copy: turn, ..
        } in shown
        {
            // Changer de réglage coûte plus cher que dessiner.
            if copy.replace(*turn) != Some(*turn) {
                pass.set_bind_group(0, &self.view_group, &[turn * UNIFORM_STEP as u32]);
            }
            if packet.replace(mesh.packet) != Some(mesh.packet) {
                packets[mesh.packet].bind(pass, part);
            }
            mesh.draw(pass, part);
        }
    }
}

impl Packet {
    fn bind(&self, pass: &mut wgpu::RenderPass, part: Part) {
        let [corners, _, triangles, owners, _] = self.starts;
        pass.set_bind_group(2, &self.strokes, &[]);
        pass.set_vertex_buffer(0, self.buffer.slice(corners..));
        pass.set_vertex_buffer(1, self.buffer.slice(owners..));
        if let Part::Fill = part {
            pass.set_index_buffer(self.buffer.slice(triangles..), wgpu::IndexFormat::Uint16);
        }
    }
}

impl GpuMesh {
    fn draw(&self, pass: &mut wgpu::RenderPass, part: Part) {
        let first = self.base;
        match part {
            Part::Fill => pass.draw_indexed(self.triangles.clone(), first as i32, 0..1),
            // Un triangle par trait. Le rang de l'instance dit où commencent les sommets.
            Part::Outline | Part::Line => {
                let corners = self.strokes.start * 3..self.strokes.end * 3;
                pass.draw(corners, first..first + 1);
            }
            Part::Point | Part::Circle => pass.draw(0..4, self.corners.clone()),
        }
    }
}

pub(crate) fn bytes(matrix: &[[f32; 4]; 4]) -> Vec<u8> {
    let values = matrix.iter().flatten();
    values.flat_map(|v| v.to_le_bytes()).collect()
}

pub(crate) fn floats(values: &[f64]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|v| (*v as f32).to_le_bytes())
        .collect()
}

/// Réglage dont on choisit la version au moment de dessiner.
fn uniform_layout(device: &wgpu::Device, size: u64) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("réglages"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: wgpu::BufferSize::new(size),
            },
            count: None,
        }],
    })
}

/// Listes que lit le programme des sommets.
fn lists_layout(device: &wgpu::Device, label: &str, count: u32) -> wgpu::BindGroupLayout {
    let entry = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &(0..count).map(entry).collect::<Vec<_>>(),
    })
}

/// Tampon de `count` versions d'un réglage.
fn uniforms(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    size: u64,
    count: u64,
) -> (wgpu::Buffer, wgpu::BindGroup) {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("réglages"),
        size: count * UNIFORM_STEP,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("réglages"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &buffer,
                offset: 0,
                size: wgpu::BufferSize::new(size),
            }),
        }],
    });
    (buffer, group)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faint_circles_hide_nothing() {
        assert!(hides(100) && hides(75) && hides(50));
        assert!(!hides(40) && !hides(0));
    }

    #[test]
    fn only_a_thick_stroke_hides_a_coarser_version() {
        let mut style = LayerStyle::new([0; 3]);
        assert_eq!(coarsest(Shape::Polygons, &style), 3.0);
        style.line_width = 20.0;
        assert_eq!(coarsest(Shape::Lines, &style), 12.0);
        // Dans une couche mélangée, des lignes épaisses ne cachent rien des polygones.
        assert_eq!(coarsest(Shape::Polygons, &style), 3.0);
        style.outline_width = 10.0;
        assert_eq!(coarsest(Shape::Polygons, &style), 6.0);
    }

    #[test]
    fn an_outline_gives_way_before_it_hides_the_colors() {
        // Beaucoup de petits polygones et quelques grands : ce sont les petits qui comptent.
        let side = usual_side(vec![(3, 500.0), (90, 20.0), (40, 10.0), (0, 0.0)]);
        assert_eq!(side, 20.0);
        assert_eq!(usual_side(Vec::new()), 0.0);
        assert_eq!(
            [3.0, 7.0, 20.0].map(|s| outline_share(s, 1.0)),
            [0.0, 0.5, 1.0]
        );
        assert_eq!(outline_share(20.0, 5.0), 0.0, "un trait épais cache plus");
        assert_eq!(outline_share(20.0, 0.0), 1.0);
    }

    #[test]
    fn thick_strokes_and_big_points_count_as_more_work() {
        let shown = |kind| Shown {
            copy: 0,
            kind,
            mesh: GpuMesh {
                area: FixedArea::point([0; 2]),
                packet: 0,
                base: 0,
                corners: 0..100,
                strokes: 0..100,
                triangles: 0..300,
            },
        };
        let thin = LayerStyle::new([0; 3]);
        let thick = LayerStyle {
            outline_width: 10.0,
            line_width: 20.0,
            point_size: 40.0,
            ..thin
        };
        let bare = LayerStyle {
            outline_width: 0.0,
            ..thin
        };
        for kind in [Shape::Polygons, Shape::Lines, Shape::Points] {
            assert!(shown(kind).work(&thick) > 5.0 * shown(kind).work(&thin));
        }
        assert!(shown(Shape::Polygons).work(&bare) < shown(Shape::Polygons).work(&thin));
    }
}
