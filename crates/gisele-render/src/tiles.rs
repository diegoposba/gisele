//! Couche de tuiles raster : textures en mémoire graphique et choix des remplaçantes.

use std::collections::HashMap;
use std::ops::Range;

use gisele_core::camera::VisibleTile;
use gisele_core::tile::{TileId, TileImage};

use crate::{DEPTH_FORMAT, instance_buffer, view_group};

/// Place des images gardées en mémoire graphique, en octets.
const MAX_BYTES: u64 = 128 * 1024 * 1024;
/// Quatre coins au sol puis rectangle dans la texture, douze nombres de 4 octets.
const INSTANCE_SIZE: u64 = 48;
/// Débord des tuiles, en pixels, quand plusieurs niveaux de détail se côtoient. Là où une grande
/// tuile en touche deux petites, les arrondis de la carte graphique laissent sinon des trous.
const OVERLAP: f64 = 0.25;
const WHOLE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

/// Teintes du fond de carte. Les tuiles gardées en mémoire ne changent pas : le réglage
/// s'applique au moment de dessiner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TileFilter {
    /// Couleurs d'origine.
    #[default]
    None,
    /// Couleurs atténuées, pour laisser la place aux données.
    Soft,
    /// Couleurs atténuées et clarté inversée, pour le thème sombre.
    SoftDark,
}

impl TileFilter {
    /// Saturation, facteur et décalage, appliqués aux couleurs sRGB. Ce sont les filtres de
    /// la planche (`design/source/planche.css`) réunis en un seul calcul. Une saturation
    /// négative fait tourner les teintes d'un demi-tour : elle compense l'inversion.
    fn values(self) -> [f32; 4] {
        match self {
            Self::None => [1.0, 1.0, 0.0, 0.0],
            Self::Soft => [0.38, 0.975, 0.04, 0.0],
            Self::SoftDark => [-0.3, -0.648, 0.789, 0.0],
        }
    }
}

/// Images d'un service à dessiner.
#[derive(Debug, Clone, Copy)]
pub struct Tiles<'a> {
    /// Numéro du service. Deux services ont des images différentes pour une même tuile.
    pub source: u32,
    pub visible: &'a [VisibleTile],
}

/// Service, et tuile.
type Key = (u32, TileId);

struct TileTexture {
    bind_group: wgpu::BindGroup,
    bytes: u64,
    last_used: u64,
}

/// Images d'un service, prêtes à dessiner.
struct Sheet {
    /// Image à appliquer, et facettes à dessiner avec elle.
    draws: Vec<(Key, Range<u32>)>,
}

/// Morceau de tuile à dessiner, avec la partie de l'image qui le remplit.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Piece {
    texture: TileId,
    /// Rang de la tuile visible, et partie de cette tuile à couvrir : `[x0, y0, x1, y1]`.
    tile: usize,
    part: [f32; 4],
    uv: [f32; 4],
}

pub struct TileLayer {
    pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    view_group: wgpu::BindGroup,
    /// Teintes du fond de carte, puis couleurs d'origine.
    filter: wgpu::Buffer,
    filters: [wgpu::BindGroup; 2],
    instances: wgpu::Buffer,
    textures: HashMap<Key, TileTexture>,
    sheets: Vec<Sheet>,
    frame: u64,
}

impl TileLayer {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target_format: wgpu::TextureFormat,
        view: &wgpu::Buffer,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("tuiles"),
            source: wgpu::ShaderSource::Wgsl(include_str!("tiles.wgsl").into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("tuiles"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: INSTANCE_SIZE,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4],
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            // Le fond est à plat sous tout le reste : il ne lit ni n'écrit la profondeur.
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
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("tuiles"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            // Garde les tuiles lisibles quand on les voit de biais ; sans effet en 2D.
            anisotropy_clamp: 16,
            ..Default::default()
        });
        let [filter, plain] = [0, 1].map(|_| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("teintes"),
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        queue.write_buffer(&plain, 0, &bytes(TileFilter::None.values()));
        let filters = [&filter, &plain].map(|buffer| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("teintes"),
                layout: &pipeline.get_bind_group_layout(2),
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffer.as_entire_binding(),
                }],
            })
        });
        Self {
            view_group: view_group(device, &pipeline, view),
            filter,
            filters,
            pipeline,
            sampler,
            instances: instance_buffer(device, 128 * INSTANCE_SIZE),
            textures: HashMap::new(),
            sheets: Vec::new(),
            frame: 0,
        }
    }

    pub fn contains(&self, source: u32, id: TileId) -> bool {
        self.textures.contains_key(&(source, id))
    }

    /// Oublie les images d'un service.
    pub fn forget(&mut self, source: u32) {
        self.textures.retain(|(own, _), _| *own != source);
    }

    pub fn add(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, key: Key, image: &TileImage) {
        let size = wgpu::Extent3d {
            width: image.width,
            height: image.height,
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("tuile"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        queue.write_texture(
            texture.as_image_copy(),
            &image.rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(image.width * 4),
                rows_per_image: None,
            },
            size,
        );
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tuile"),
            layout: &self.pipeline.get_bind_group_layout(1),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(
                        &texture.create_view(&Default::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        self.textures.insert(
            key,
            TileTexture {
                bind_group,
                bytes: image.rgba.len() as u64,
                last_used: self.frame,
            },
        );
    }

    /// Choisit ce qui sera dessiné et l'envoie à la carte graphique. Le premier service est le fond
    /// de carte : lui seul prend les teintes de `filter`.
    pub fn prepare<'a>(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        services: impl Iterator<Item = Tiles<'a>>,
        filter: TileFilter,
    ) {
        queue.write_buffer(&self.filter, 0, &bytes(filter.values()));
        self.frame += 1;
        let mut data: Vec<u8> = Vec::new();
        self.sheets.clear();
        for Tiles { source, visible } in services {
            let pieces = choose_pieces(visible, |id| self.textures.contains_key(&(source, id)));
            let mixed = visible.iter().any(|t| t.id.z != visible[0].id.z);
            let overlap = if mixed { OVERLAP } else { 0.0 };
            let mut draws = Vec::with_capacity(pieces.len());
            for piece in &pieces {
                let first = data.len() as u64 / INSTANCE_SIZE;
                add_facets(&mut data, &visible[piece.tile], piece, overlap);
                let end = data.len() as u64 / INSTANCE_SIZE;
                let key = (source, piece.texture);
                draws.push((key, first as u32..end as u32));
                if let Some(texture) = self.textures.get_mut(&key) {
                    texture.last_used = self.frame;
                }
            }
            self.sheets.push(Sheet { draws });
        }
        self.evict();

        let needed = data.len() as u64;
        if needed > self.instances.size() {
            self.instances = instance_buffer(device, needed.next_power_of_two());
        }
        queue.write_buffer(&self.instances, 0, &data);
    }

    /// Dessine un des services préparés, d'après son rang.
    pub fn draw(&self, pass: &mut wgpu::RenderPass, rank: usize) {
        let Some(sheet) = self
            .sheets
            .get(rank)
            .filter(|sheet| !sheet.draws.is_empty())
        else {
            return;
        };
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.view_group, &[]);
        pass.set_bind_group(2, &self.filters[rank.min(1)], &[]);
        pass.set_vertex_buffer(0, self.instances.slice(..));
        for (texture, facets) in &sheet.draws {
            pass.set_bind_group(1, &self.textures[texture].bind_group, &[]);
            pass.draw(0..4, facets.clone());
        }
    }

    /// Libère les images inutilisées depuis le plus longtemps, jamais celles de l'image en cours.
    fn evict(&mut self) {
        let mut total: u64 = self.textures.values().map(|texture| texture.bytes).sum();
        if total <= MAX_BYTES {
            return;
        }
        let unused = self.textures.iter();
        let unused = unused.filter(|(_, texture)| texture.last_used < self.frame);
        let mut unused: Vec<(u64, Key)> = unused.map(|(key, t)| (t.last_used, *key)).collect();
        unused.sort_unstable();
        for (_, key) in unused {
            if total <= MAX_BYTES {
                break;
            }
            total -= self
                .textures
                .remove(&key)
                .map_or(0, |texture| texture.bytes);
        }
    }
}

fn bytes(values: [f32; 4]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// Pour chaque tuile visible : elle-même si elle est chargée. Sinon, un morceau agrandi de la
/// plus proche tuile moins détaillée, puis par-dessus les tuiles plus détaillées disponibles.
fn choose_pieces(visible: &[VisibleTile], loaded: impl Fn(TileId) -> bool) -> Vec<Piece> {
    let mut pieces = Vec::with_capacity(visible.len());
    for (tile, VisibleTile { id, .. }) in visible.iter().enumerate() {
        let mut add = |texture, part, uv| {
            pieces.push(Piece {
                texture,
                tile,
                part,
                uv,
            });
        };
        if loaded(*id) {
            add(*id, WHOLE, WHOLE);
            continue;
        }
        let mut ancestors = std::iter::successors(id.parent(), |id| id.parent());
        if let Some(ancestor) = ancestors.find(|id| loaded(*id)) {
            add(ancestor, WHOLE, id.rect_in(ancestor));
        }
        for child in id.children().into_iter().filter(|id| loaded(*id)) {
            add(child, child.rect_in(*id), WHOLE);
        }
    }
    pieces
}

/// Ajoute les facettes d'un morceau de tuile : quatre coins au sol, puis le rectangle d'image.
/// `overlap` : débord du contour, en pixels.
fn add_facets(data: &mut Vec<u8>, tile: &VisibleTile, piece: &Piece, overlap: f64) {
    let [u0, v0, u1, v1] = piece.part.map(f64::from);
    // Un quart de tuile a deux fois moins de facettes par côté, une au moins.
    let n = ((tile.cells as f64 * (u1 - u0)).round() as usize).max(1);
    let step = |i: usize| i as f64 / n as f64;
    let center = tile.at([(u0 + u1) / 2.0, (v0 + v1) / 2.0]);
    let corner = |i: usize, j: usize| {
        let [x, y] = tile.at([u0 + (u1 - u0) * step(i), v0 + (v1 - v0) * step(j)]);
        let border = i == 0 || j == 0 || i == n || j == n;
        if overlap == 0.0 || !border {
            return [x, y].map(|v| v as f32);
        }
        // Le contour s'écarte du centre : de `overlap` sur chaque axe pour un coin de carré.
        let (dx, dy) = (x - center[0], y - center[1]);
        let push = overlap * std::f64::consts::SQRT_2 / dx.hypot(dy).max(1.0);
        [x + dx * push, y + dy * push].map(|v| v as f32)
    };
    let along = |a: f32, b: f32, i: usize| a + (b - a) * step(i) as f32;
    let [s0, t0, s1, t1] = piece.uv;
    for j in 0..n {
        for i in 0..n {
            let [nw, ne] = [corner(i, j), corner(i + 1, j)];
            let [sw, se] = [corner(i, j + 1), corner(i + 1, j + 1)];
            let uv = [
                along(s0, s1, i),
                along(t0, t1, j),
                along(s0, s1, i + 1),
                along(t0, t1, j + 1),
            ];
            data.extend(bytes([nw[0], nw[1], ne[0], ne[1]]));
            data.extend(bytes([sw[0], sw[1], se[0], se[1]]));
            data.extend(bytes(uv));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: TileId = TileId::new(5, 17, 11);

    fn tile() -> VisibleTile {
        VisibleTile::flat(ID, [100.0, 200.0], [356.0, 456.0])
    }

    fn pieces(loaded: &[TileId]) -> Vec<Piece> {
        choose_pieces(&[tile()], |id| loaded.contains(&id))
    }

    /// Nombres envoyés à la carte graphique, facette par facette.
    fn facets(tile: &VisibleTile, piece: &Piece, overlap: f64) -> Vec<Vec<f32>> {
        let mut data = Vec::new();
        add_facets(&mut data, tile, piece, overlap);
        let numbers: Vec<f32> = data
            .chunks(4)
            .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
            .collect();
        numbers.chunks(12).map(<[f32]>::to_vec).collect()
    }

    #[test]
    fn a_loaded_tile_is_drawn_alone() {
        let result = pieces(&[ID, ID.parent().unwrap()]);
        assert_eq!(result.len(), 1);
        assert_eq!((result[0].texture, result[0].uv), (ID, WHOLE));
        let expected = [
            100.0, 200.0, 356.0, 200.0, 100.0, 456.0, 356.0, 456.0, 0.0, 0.0, 1.0, 1.0,
        ];
        assert_eq!(facets(&tile(), &result[0], 0.0), [expected]);
        let grown = facets(&tile(), &result[0], 0.25);
        assert_eq!(grown[0][..4], [99.75, 199.75, 356.25, 199.75]);
    }

    #[test]
    fn a_missing_tile_borrows_from_its_neighbours_in_detail() {
        assert!(pieces(&[]).is_empty());
        let parent = ID.parent().unwrap();
        let child = ID.children()[3];
        let result = pieces(&[parent, child, TileId::new(0, 0, 0)]);
        assert_eq!(result.len(), 2);
        // Le parent le plus proche couvre toute la tuile, puis l'enfant couvre son quart.
        assert_eq!(result[0].texture, parent);
        assert_eq!(result[0].uv, [0.5, 0.5, 1.0, 1.0]);
        let quarter = facets(&tile(), &result[1], 0.0);
        assert_eq!(
            quarter[0][..8],
            [228.0, 328.0, 356.0, 328.0, 228.0, 456.0, 356.0, 456.0]
        );
    }

    #[test]
    fn a_bent_tile_is_cut_into_facets() {
        // Une tuile de quatre facettes, dont le milieu est décalé.
        let mut bent = VisibleTile {
            id: ID,
            cells: 2,
            points: (0..9)
                .map(|i| [f64::from(i % 3) * 128.0, f64::from(i / 3) * 128.0])
                .collect(),
        };
        bent.points[4] = [130.0, 125.0];
        let whole = Piece {
            texture: ID,
            tile: 0,
            part: WHOLE,
            uv: WHOLE,
        };
        let result = facets(&bent, &whole, 0.0);
        assert_eq!(result.len(), 4);
        assert_eq!(result[0][6..], [130.0, 125.0, 0.0, 0.0, 0.5, 0.5]);
        // Un quart de la tuile n'est fait que d'une facette, exactement la même.
        let quarter = Piece {
            part: [0.5, 0.5, 1.0, 1.0],
            ..whole
        };
        assert_eq!(facets(&bent, &quarter, 0.0)[0][..8], result[3][..8]);
    }
}
