//! Couches vecteur : préparation des géométries, puis dessin.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::sync_channel;
use std::thread;

use earcut::Earcut;
use gisele_core::camera::GroundView;
use gisele_core::crs::{Placed, Placer};
use gisele_core::layer::{Position, VectorData, WorldBounds};
use gisele_core::projection::Projection;

use crate::{DEPTH_FORMAT, srgb_to_linear};

/// Taille maximale d'un tampon garantie par toutes les cartes graphiques visées : 256 Mo.
const MAX_BUFFER: usize = 1 << 28;
/// Nombre de positions préparées d'un seul tenant, soit quelques millisecondes de travail.
const PIECE: usize = 1 << 15;
/// Écart entre deux réglages dans un même tampon, imposé par les cartes graphiques.
const UNIFORM_STEP: u64 = 256;
const VIEW_SIZE: u64 = 96;
const PAINT_SIZE: u64 = 48;

/// Opacité de l'intérieur des polygones : le fond de carte reste lisible dessous.
const FILL_OPACITY: f64 = 0.55;
const OUTLINE_WIDTH: f64 = 1.0;
const LINE_WIDTH: f64 = 2.0;
const POINT_SIZE: f64 = 9.0;
const POINT_RING: f64 = 1.5;
const RING_COLOR: [u8; 3] = [252, 249, 240];
/// Le contour reprend la couleur de la couche, assombrie.
const OUTLINE_SHADE: f64 = 0.35;

/// Partie d'une couche, préparée par un seul fil.
#[derive(Clone, Copy, Default)]
struct Piece<'a> {
    polygons: &'a [Vec<Vec<Position>>],
    lines: &'a [Vec<Position>],
    points: &'a [Position],
}

impl<'a> Piece<'a> {
    /// Découpe une couche, dans l'ordre du fichier.
    fn all(data: &'a VectorData) -> Vec<Self> {
        let polygons = cut(&data.polygons, |rings| rings.iter().map(Vec::len).sum());
        let lines = cut(&data.lines, Vec::len);
        let empty = Self::default();
        (polygons.map(|polygons| Self { polygons, ..empty }))
            .chain(lines.map(|lines| Self { lines, ..empty }))
            .chain((data.points.chunks(PIECE)).map(|points| Self { points, ..empty }))
            .collect()
    }
}

/// Coupe une liste dès que le morceau atteint `PIECE` positions.
fn cut<T>(items: &[T], positions: impl Fn(&T) -> usize) -> impl Iterator<Item = &[T]> {
    let mut total = 0;
    items.chunk_by(move |item, _| {
        total += positions(item);
        let full = total >= PIECE;
        if full {
            total = 0;
        }
        !full
    })
}

/// Géométries prêtes pour la carte graphique. Long à préparer : à faire hors du fil de rendu.
#[derive(Debug, Default, PartialEq)]
pub struct LayerMesh {
    /// Surfaces découpées en triangles : sommets, puis trois numéros de sommet par triangle.
    vertices: Vec<u8>,
    indices: Vec<u8>,
    /// Segments : contours des polygones, puis lignes.
    outlines: Vec<u8>,
    lines: Vec<u8>,
    points: Vec<u8>,
    /// Emprise dans le monde de la carte. `None` : toute la couche est hors de la carte.
    pub bounds: Option<WorldBounds>,
}

impl LayerMesh {
    /// Travaille sur tous les cœurs sauf un, laissé à l'affichage.
    /// `None` si la couche dépasse ce qu'une carte graphique accepte en un bloc.
    pub fn new(data: &VectorData, placer: &Placer) -> Option<Self> {
        let pieces = Piece::all(data);
        let cores = thread::available_parallelism().map_or(1, |cores| cores.get() - 1);
        let next = AtomicUsize::new(0);
        thread::scope(|scope| {
            // Peu de morceaux en attente : la mémoire reste mesurée si la couche est trop lourde.
            let (sender, receiver) = sync_channel(cores);
            for _ in 0..cores.clamp(1, pieces.len().max(1)) {
                let sender = sender.clone();
                let (next, pieces) = (&next, &pieces);
                scope.spawn(move || {
                    loop {
                        let rank = next.fetch_add(1, Ordering::Relaxed);
                        let Some(piece) = pieces.get(rank) else { break };
                        if sender.send((rank, Self::prepare(*piece, placer))).is_err() {
                            break; // couche trop lourde : inutile de continuer
                        }
                    }
                });
            }
            drop(sender);
            // Les morceaux arrivent dans le désordre, mais l'ordre du fichier est celui du dessin.
            let mut mesh = Self::default();
            let mut early = BTreeMap::new();
            let mut rank = 0;
            for (arrived, piece) in receiver {
                early.insert(arrived, piece);
                while let Some(piece) = early.remove(&rank) {
                    mesh.append(piece);
                    rank += 1;
                }
                if mesh.is_too_large() {
                    return None;
                }
            }
            Some(mesh)
        })
    }

    fn prepare(piece: Piece, placer: &Placer) -> Self {
        let map = placer.target();
        let mut mesh = Self::default();
        let mut earcut = Earcut::new();
        let mut triangles: Vec<u32> = Vec::new();
        for rings in piece.polygons {
            let mut corners: Vec<[f64; 2]> = Vec::new();
            let mut holes: Vec<u32> = Vec::new();
            for (i, ring) in rings.iter().enumerate() {
                let ring = mesh.place(placer, ring);
                add_segments(&mut mesh.outlines, map, &ring, true);
                // Le dernier sommet répète le premier : inutile pour les triangles.
                let ring = match ring.as_slice() {
                    [start @ .., last] if start.first() == Some(last) => start,
                    all => all,
                };
                if i > 0 {
                    if ring.len() < 3 {
                        continue; // trou sans surface
                    }
                    holes.push(corners.len() as u32);
                }
                corners.extend(ring.iter().map(|p| p.world));
            }
            earcut.earcut(corners.iter().copied(), &holes, &mut triangles);
            let first = (mesh.vertices.len() / 8) as u32;
            for corner in corners {
                push(&mut mesh.vertices, map.to_fixed(corner));
            }
            for corner in &triangles {
                push(&mut mesh.indices, [first + corner]);
            }
        }
        for line in piece.lines {
            let line = mesh.place(placer, line);
            add_segments(&mut mesh.lines, map, &line, false);
        }
        let points = mesh.place(placer, piece.points);
        for point in points.into_iter().filter(|p| p.is_visible()) {
            push(&mut mesh.points, map.to_fixed(point.world));
        }
        mesh
    }

    fn append(&mut self, next: Self) {
        let first = (self.vertices.len() / 8) as u32;
        self.vertices.extend(next.vertices);
        let (indices, _) = next.indices.as_chunks();
        for index in indices {
            push(&mut self.indices, [first + u32::from_le_bytes(*index)]);
        }
        self.outlines.extend(next.outlines);
        self.lines.extend(next.lines);
        self.points.extend(next.points);
        let bounds = self.bounds.into_iter().chain(next.bounds);
        self.bounds = bounds.reduce(WorldBounds::union);
    }

    /// Place des positions sur la carte et agrandit l'emprise si l'une d'elles s'y voit.
    fn place(&mut self, placer: &Placer, positions: &[[f64; 2]]) -> Vec<Placed> {
        let placed = placer.place(positions);
        if placed.iter().any(|p| p.is_visible()) {
            let bounds = placed.iter().map(|p| WorldBounds::point(p.world));
            self.bounds = self
                .bounds
                .into_iter()
                .chain(bounds)
                .reduce(WorldBounds::union);
        }
        placed
    }

    fn is_too_large(&self) -> bool {
        [
            &self.vertices,
            &self.indices,
            &self.outlines,
            &self.lines,
            &self.points,
        ]
        .iter()
        .any(|bytes| bytes.len() > MAX_BUFFER)
    }
}

fn push<const N: usize>(bytes: &mut Vec<u8>, values: [u32; N]) {
    bytes.extend(values.into_iter().flat_map(u32::to_le_bytes));
}

fn add_segments(bytes: &mut Vec<u8>, map: Projection, line: &[Placed], closed: bool) {
    let mut add = |a: Placed, b: Placed| {
        if !a.both_beyond(b) {
            let ([ax, ay], [bx, by]) = (map.to_fixed(a.world), map.to_fixed(b.world));
            push(bytes, [ax, ay, bx, by]);
        }
    };
    for pair in line.windows(2) {
        add(pair[0], pair[1]);
    }
    if let (true, Some(last), Some(first)) = (closed, line.last(), line.first())
        && map.to_fixed(last.world) != map.to_fixed(first.world)
    {
        add(*last, *first);
    }
}

/// Couche à dessiner, avec sa couleur en sRGB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrawnLayer {
    pub id: u32,
    pub color: [u8; 3],
}

/// Ce que chaque réglage de couleur sert à peindre, dans l'ordre du dessin.
#[derive(Clone, Copy)]
enum Part {
    Fill,
    Outline,
    Line,
    Point,
}

const PARTS: [Part; 4] = [Part::Fill, Part::Outline, Part::Line, Part::Point];

impl Part {
    /// Couleur, liseré, taille et épaisseur du liseré, comme `Paint` dans vector.wgsl.
    fn paint(self, color: [u8; 3]) -> [f64; 12] {
        let [r, g, b] = srgb_to_linear(color);
        let [ring_r, ring_g, ring_b] = srgb_to_linear(RING_COLOR);
        let (shade, opacity, size) = match self {
            Self::Fill => (1.0, FILL_OPACITY, 0.0),
            Self::Outline => (OUTLINE_SHADE, 1.0, OUTLINE_WIDTH),
            Self::Line => (1.0, 1.0, LINE_WIDTH),
            Self::Point => (1.0, 1.0, POINT_SIZE),
        };
        [
            r * shade,
            g * shade,
            b * shade,
            opacity,
            ring_r,
            ring_g,
            ring_b,
            1.0,
            size,
            POINT_RING,
            0.0,
            0.0,
        ]
    }
}

/// Un tampon et le nombre d'éléments à dessiner. Vide, il n'est pas créé.
#[derive(Clone)]
struct Items {
    buffer: wgpu::Buffer,
    count: u32,
}

struct GpuLayer {
    vertices: Option<Items>,
    indices: Option<Items>,
    outlines: Option<Items>,
    lines: Option<Items>,
    points: Option<Items>,
    paints: wgpu::Buffer,
    paint_group: wgpu::BindGroup,
}

pub struct VectorLayers {
    fill: wgpu::RenderPipeline,
    line: wgpu::RenderPipeline,
    point: wgpu::RenderPipeline,
    view_layout: wgpu::BindGroupLayout,
    paint_layout: wgpu::BindGroupLayout,
    /// Un réglage de vue par copie visible du monde.
    views: wgpu::Buffer,
    view_group: wgpu::BindGroup,
    copies: u32,
    layers: HashMap<u32, GpuLayer>,
    /// Couches à dessiner, de bas en haut.
    order: Vec<u32>,
}

impl VectorLayers {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vecteur"),
            source: wgpu::ShaderSource::Wgsl(include_str!("vector.wgsl").into()),
        });
        let view_layout = uniform_layout(device, VIEW_SIZE);
        let paint_layout = uniform_layout(device, PAINT_SIZE);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vecteur"),
            bind_group_layouts: &[Some(&view_layout), Some(&paint_layout)],
            immediate_size: 0,
        });
        let pipeline = |vertex, fragment, buffer| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(vertex),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vertex),
                    compilation_options: Default::default(),
                    buffers: &[Some(buffer)],
                },
                primitive: Default::default(),
                // Posé au sol, comme le fond : c'est l'ordre des couches qui compte.
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::Always),
                    stencil: Default::default(),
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
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let one = wgpu::vertex_attr_array![0 => Uint32x2];
        let two = wgpu::vertex_attr_array![0 => Uint32x2, 1 => Uint32x2];
        let buffer = |array_stride, step_mode, attributes| wgpu::VertexBufferLayout {
            array_stride,
            step_mode,
            attributes,
        };
        let (each, shared) = (wgpu::VertexStepMode::Vertex, wgpu::VertexStepMode::Instance);
        let (views, view_group) = uniforms(device, &view_layout, VIEW_SIZE, 4);
        Self {
            fill: pipeline("vs_fill", "fs_fill", buffer(8, each, &one)),
            line: pipeline("vs_line", "fs_line", buffer(16, shared, &two)),
            point: pipeline("vs_point", "fs_point", buffer(8, shared, &one)),
            view_layout,
            paint_layout,
            views,
            view_group,
            copies: 0,
            layers: HashMap::new(),
            order: Vec::new(),
        }
    }

    pub fn add(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, id: u32, mesh: &LayerMesh) {
        let items = |data: &[u8], size: usize, usage| {
            if data.is_empty() {
                return None;
            }
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("couche"),
                size: data.len() as u64,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&buffer, 0, data);
            Some(Items {
                buffer,
                count: (data.len() / size) as u32,
            })
        };
        let vertex = wgpu::BufferUsages::VERTEX;
        let (paints, paint_group) =
            uniforms(device, &self.paint_layout, PAINT_SIZE, PARTS.len() as u64);
        self.layers.insert(
            id,
            GpuLayer {
                vertices: items(&mesh.vertices, 8, vertex),
                indices: items(&mesh.indices, 4, wgpu::BufferUsages::INDEX),
                outlines: items(&mesh.outlines, 16, vertex),
                lines: items(&mesh.lines, 16, vertex),
                points: items(&mesh.points, 8, vertex),
                paints,
                paint_group,
            },
        );
    }

    pub fn duplicate(&mut self, device: &wgpu::Device, id: u32, copy: u32) {
        let Some(layer) = self.layers.get(&id) else {
            return;
        };
        // Les géométries sont partagées, pas les couleurs : chaque couche a les siennes.
        let (paints, paint_group) =
            uniforms(device, &self.paint_layout, PAINT_SIZE, PARTS.len() as u64);
        let layer = GpuLayer {
            vertices: layer.vertices.clone(),
            indices: layer.indices.clone(),
            outlines: layer.outlines.clone(),
            lines: layer.lines.clone(),
            points: layer.points.clone(),
            paints,
            paint_group,
        };
        self.layers.insert(copy, layer);
    }

    pub fn remove(&mut self, id: u32) {
        self.layers.remove(&id);
    }

    /// Envoie la vue et les couleurs à la carte graphique.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        matrix: &[u8],
        ground: &GroundView,
        layers: &[DrawnLayer],
    ) {
        self.order.clear();
        for DrawnLayer { id, color } in layers {
            let Some(layer) = self.layers.get(id) else {
                continue;
            };
            self.order.push(*id);
            for (i, part) in PARTS.iter().enumerate() {
                let paint = floats(&part.paint(*color));
                queue.write_buffer(&layer.paints, i as u64 * UNIFORM_STEP, &paint);
            }
        }
        if self.order.is_empty() {
            return;
        }
        self.copies = ground.copies.len() as u32;
        let needed = u64::from(self.copies) * UNIFORM_STEP;
        if needed > self.views.size() {
            (self.views, self.view_group) =
                uniforms(device, &self.view_layout, VIEW_SIZE, u64::from(self.copies));
        }
        let view = ground.viewport;
        for (i, copy) in ground.copies.clone().enumerate() {
            let mut data = matrix.to_vec();
            push(&mut data, ground.center);
            data.extend(floats(&[view.width / 2.0, view.height / 2.0]));
            data.extend(copy.to_le_bytes());
            data.extend(floats(&[
                ground.fixed_size / 32f64.exp2(),
                ground.fixed_size,
                1.0 / view.scale,
            ]));
            queue.write_buffer(&self.views, i as u64 * UNIFORM_STEP, &data);
        }
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass) {
        for id in &self.order {
            let layer = &self.layers[id];
            for (i, part) in PARTS.iter().enumerate() {
                let (pipeline, items) = match part {
                    Part::Fill => (&self.fill, &layer.vertices),
                    Part::Outline => (&self.line, &layer.outlines),
                    Part::Line => (&self.line, &layer.lines),
                    Part::Point => (&self.point, &layer.points),
                };
                let Some(items) = items else { continue };
                pass.set_pipeline(pipeline);
                pass.set_bind_group(1, &layer.paint_group, &[i as u32 * UNIFORM_STEP as u32]);
                pass.set_vertex_buffer(0, items.buffer.slice(..));
                for copy in 0..self.copies {
                    pass.set_bind_group(0, &self.view_group, &[copy * UNIFORM_STEP as u32]);
                    match (part, &layer.indices) {
                        (Part::Fill, Some(indices)) => {
                            pass.set_index_buffer(
                                indices.buffer.slice(..),
                                wgpu::IndexFormat::Uint32,
                            );
                            pass.draw_indexed(0..indices.count, 0, 0..1);
                        }
                        // Polygones sans surface : seul le contour se voit.
                        (Part::Fill, None) => {}
                        _ => pass.draw(0..6, 0..items.count),
                    }
                }
            }
        }
    }
}

fn floats(values: &[f64]) -> Vec<u8> {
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
    use gisele_core::crs::Crs;

    use super::*;

    /// Triangle dont la place et la taille dépendent du rang.
    fn triangle(rank: usize) -> Vec<Position> {
        let (x, y) = ((rank % 300) as f64 * 0.5 - 75.0, (rank / 300) as f64 * 0.2);
        let size = 0.1 + (rank % 7) as f64 * 0.01;
        vec![[x, y], [x + size, y], [x, y + size], [x, y]]
    }

    #[test]
    fn a_layer_cut_in_pieces_stays_the_same() {
        let data = VectorData {
            features: 1,
            polygons: (0..30_000).map(|rank| vec![triangle(rank)]).collect(),
            lines: (0..20_000).map(triangle).collect(),
            points: (0..15_000).flat_map(triangle).collect(),
        };
        let whole = Piece {
            polygons: &data.polygons,
            lines: &data.lines,
            points: &data.points,
        };
        assert!(Piece::all(&data).len() > 8, "le découpage n'est pas essayé");
        for map in [Projection::WebMercator, Projection::Lambert93] {
            let placer = Placer::new(Crs::WGS_84, map);
            let expected = LayerMesh::prepare(whole, &placer);
            assert!(LayerMesh::new(&data, &placer) == Some(expected));
        }
    }

    #[test]
    fn cutting_keeps_every_item_in_order() {
        for sizes in [
            vec![],
            vec![0; 10],
            vec![PIECE; 3],
            vec![1, PIECE * 2, 5, PIECE - 1, 9],
        ] {
            let pieces: Vec<_> = cut(&sizes, |size| *size).collect();
            assert_eq!(pieces.concat(), sizes);
            for piece in pieces {
                let before: usize = piece[..piece.len() - 1].iter().sum();
                assert!(before < PIECE);
            }
        }
    }

    #[test]
    fn a_layer_without_geometry_is_accepted() {
        let placer = Placer::new(Crs::WGS_84, Projection::WebMercator);
        let mesh = LayerMesh::new(&VectorData::default(), &placer);
        assert_eq!(mesh, Some(LayerMesh::default()));
    }
}
