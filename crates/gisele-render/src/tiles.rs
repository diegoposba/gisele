//! Couche de tuiles raster : textures en mémoire graphique et choix des remplaçantes.

use std::collections::HashMap;

use gisele_core::camera::VisibleTile;
use gisele_core::tile::{TileId, TileImage};

use crate::{DEPTH_FORMAT, instance_buffer, view_group};

/// Tuiles gardées en mémoire graphique : environ 100 Mo.
const MAX_TILES: usize = 400;
/// Rectangle au sol puis dans la texture, huit nombres de 4 octets.
const INSTANCE_SIZE: u64 = 32;
/// Débord des tuiles, en pixels, quand plusieurs niveaux de détail se côtoient. Là où une grande
/// tuile en touche deux petites, les arrondis de la carte graphique laissent sinon des trous.
const OVERLAP: f32 = 0.25;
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

struct TileTexture {
    bind_group: wgpu::BindGroup,
    last_used: u64,
}

/// Un rectangle à dessiner, avec la partie de la tuile qui le remplit.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Quad {
    texture: TileId,
    rect: [f32; 4],
    uv: [f32; 4],
}

pub struct TileLayer {
    pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    view_group: wgpu::BindGroup,
    filter: wgpu::Buffer,
    filter_group: wgpu::BindGroup,
    instances: wgpu::Buffer,
    textures: HashMap<TileId, TileTexture>,
    quads: Vec<Quad>,
    frame: u64,
}

impl TileLayer {
    pub fn new(
        device: &wgpu::Device,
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
                    attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4],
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
        let filter = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("teintes"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let filter_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("teintes"),
            layout: &pipeline.get_bind_group_layout(2),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: filter.as_entire_binding(),
            }],
        });
        Self {
            view_group: view_group(device, &pipeline, view),
            filter,
            filter_group,
            pipeline,
            sampler,
            instances: instance_buffer(device, 128 * INSTANCE_SIZE),
            textures: HashMap::new(),
            quads: Vec::new(),
            frame: 0,
        }
    }

    pub fn contains(&self, id: TileId) -> bool {
        self.textures.contains_key(&id)
    }

    pub fn add(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        id: TileId,
        image: &TileImage,
    ) {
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
            id,
            TileTexture {
                bind_group,
                last_used: self.frame,
            },
        );
    }

    /// Choisit ce qui sera dessiné et l'envoie à la carte graphique.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        visible: &[VisibleTile],
        filter: TileFilter,
    ) {
        queue.write_buffer(&self.filter, 0, &bytes(filter.values()));
        self.frame += 1;
        self.quads = choose_quads(visible, |id| self.textures.contains_key(&id));
        if visible.iter().any(|t| t.id.z != visible[0].id.z) {
            for quad in &mut self.quads {
                let [x0, y0, x1, y1] = quad.rect;
                quad.rect = [x0 - OVERLAP, y0 - OVERLAP, x1 + OVERLAP, y1 + OVERLAP];
            }
        }
        for quad in &self.quads {
            if let Some(texture) = self.textures.get_mut(&quad.texture) {
                texture.last_used = self.frame;
            }
        }
        self.evict();

        let needed = self.quads.len() as u64 * INSTANCE_SIZE;
        if needed > self.instances.size() {
            self.instances = instance_buffer(device, needed.next_power_of_two());
        }
        let data: Vec<u8> = self
            .quads
            .iter()
            .flat_map(|q| [bytes(q.rect), bytes(q.uv)].concat())
            .collect();
        queue.write_buffer(&self.instances, 0, &data);
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass) {
        if self.quads.is_empty() {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.view_group, &[]);
        pass.set_bind_group(2, &self.filter_group, &[]);
        pass.set_vertex_buffer(0, self.instances.slice(..));
        for (i, quad) in (0u32..).zip(&self.quads) {
            pass.set_bind_group(1, &self.textures[&quad.texture].bind_group, &[]);
            pass.draw(0..4, i..i + 1);
        }
    }

    /// Libère les tuiles inutilisées depuis le plus longtemps, jamais celles de l'image en cours.
    fn evict(&mut self) {
        let excess = self.textures.len().saturating_sub(MAX_TILES);
        if excess == 0 {
            return;
        }
        let mut unused: Vec<(u64, TileId)> = self
            .textures
            .iter()
            .filter(|(_, t)| t.last_used < self.frame)
            .map(|(id, t)| (t.last_used, *id))
            .collect();
        unused.sort_unstable();
        for (_, id) in unused.into_iter().take(excess) {
            self.textures.remove(&id);
        }
    }
}

fn bytes(values: [f32; 4]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// Pour chaque tuile visible : elle-même si elle est chargée. Sinon, un morceau agrandi de la
/// plus proche tuile moins détaillée, puis par-dessus les tuiles plus détaillées disponibles.
fn choose_quads(visible: &[VisibleTile], loaded: impl Fn(TileId) -> bool) -> Vec<Quad> {
    let mut quads = Vec::with_capacity(visible.len());
    for tile in visible {
        let [x0, y0] = tile.min.map(|v| v as f32);
        let [x1, y1] = tile.max.map(|v| v as f32);
        let rect = [x0, y0, x1, y1];
        if loaded(tile.id) {
            quads.push(Quad {
                texture: tile.id,
                rect,
                uv: WHOLE,
            });
            continue;
        }
        let ancestors = std::iter::successors(tile.id.parent(), |id| id.parent());
        if let Some(ancestor) = ancestors.into_iter().find(|id| loaded(*id)) {
            quads.push(Quad {
                texture: ancestor,
                rect,
                uv: tile.id.rect_in(ancestor),
            });
        }
        for child in tile.id.children().into_iter().filter(|id| loaded(*id)) {
            let [u0, v0, u1, v1] = child.rect_in(tile.id);
            let (w, h) = (x1 - x0, y1 - y0);
            quads.push(Quad {
                texture: child,
                rect: [x0 + u0 * w, y0 + v0 * h, x0 + u1 * w, y0 + v1 * h],
                uv: WHOLE,
            });
        }
    }
    quads
}

#[cfg(test)]
mod tests {
    use super::*;

    const TILE: VisibleTile = VisibleTile {
        id: TileId::new(5, 17, 11),
        min: [100.0, 200.0],
        max: [356.0, 456.0],
    };

    fn quads(loaded: &[TileId]) -> Vec<Quad> {
        choose_quads(&[TILE], |id| loaded.contains(&id))
    }

    #[test]
    fn a_loaded_tile_is_drawn_alone() {
        let result = quads(&[TILE.id, TILE.id.parent().unwrap()]);
        assert_eq!(result.len(), 1);
        assert_eq!((result[0].texture, result[0].uv), (TILE.id, WHOLE));
    }

    #[test]
    fn a_missing_tile_borrows_from_its_neighbours_in_detail() {
        assert!(quads(&[]).is_empty());
        let parent = TILE.id.parent().unwrap();
        let child = TILE.id.children()[3];
        let result = quads(&[parent, child, TileId::new(0, 0, 0)]);
        assert_eq!(result.len(), 2);
        // Le parent le plus proche couvre toute la tuile, puis l'enfant couvre son quart.
        assert_eq!(result[0].texture, parent);
        assert_eq!(result[0].uv, [0.5, 0.5, 1.0, 1.0]);
        assert_eq!(result[1].rect, [228.0, 328.0, 356.0, 456.0]);
    }
}
