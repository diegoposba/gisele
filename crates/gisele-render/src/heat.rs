//! Cartes de densité : les taches d'une couche s'ajoutent dans une image à part, puis elle est
//! posée sur la carte avec ses couleurs.
//!
//! Une tache est floue : l'image à part peut être bien plus petite que l'écran, sans différence
//! visible. C'est ce qui rend le dessin assez rapide.

use std::ops::Range;
use std::sync::Arc;

use gisele_core::camera::GroundView;
use gisele_core::density::{Density, Level, Spot};
use gisele_core::projection::Projection;
use gisele_core::style::srgb_to_linear;

use crate::DEPTH_FORMAT;
use crate::vector::{UNIFORM_STEP, floats};

/// Le mélange de nombres sur 32 bits n'est pas permis partout.
const SHEET_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R16Float;
/// Couleurs d'un dégradé, au plus.
const COLORS: usize = 65;
const PAINT_SIZE: u64 = 16 * COLORS as u64 + 32;
/// Octets d'un point : sa place et ce qu'il compte.
const SPOT_SIZE: u64 = 12;
/// Rayon d'une tache dans l'image à part, en pixels.
const FINE: f64 = 10.0;
/// Le même, au moins, s'il y a trop à dessiner.
const COARSE: f64 = 4.0;
/// Réduction de l'image à part, au plus.
const SMALLEST: f64 = 8.0;
/// Rayon d'une tache à l'écran, au moins, en pixels logiques. Des mètres vus de loin feraient moins.
const LEAST: f64 = 2.0;
/// Pixels que les taches peuvent recouvrir en une image.
const MAX_WORK: f64 = 4e7;

/// Points d'une couche, étalés en taches qui s'ajoutent.
#[derive(Debug, Clone)]
pub struct Heat {
    pub density: Arc<Density>,
    /// En mètres si la densité est comptée ainsi, en pixels sinon.
    pub radius: f32,
    /// À 1, l'endroit le plus dense de la couche prend la dernière couleur, et lui seul.
    pub intensity: f32,
    /// Dégradé, à intervalles réguliers.
    pub ramp: Arc<Vec<[u8; 3]>>,
    /// Les entités restent visibles, par-dessus.
    pub shown: bool,
}

impl PartialEq for Heat {
    /// Les listes sont longues : les mêmes si elles sont au même endroit.
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.density, &other.density)
            && self.ramp == other.ramp
            && (self.radius, self.intensity, self.shown)
                == (other.radius, other.intensity, other.shown)
    }
}

/// Ce qu'il faut dessiner d'une carte de densité pour cette vue.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Seen {
    /// Rayon d'une tache, en unités entières.
    radius: f64,
    /// Rang de la copie du monde, et points à y dessiner.
    draws: Vec<(u32, Range<u32>)>,
    /// Réduction de l'image à part.
    scale: f64,
}

impl Heat {
    /// `None` : rien n'est à l'écran.
    pub(crate) fn seen(&self, ground: &GroundView) -> Option<Seen> {
        let density = &self.density;
        let pixel = 32f64.exp2() / ground.fixed_size;
        let wanted = f64::from(self.radius);
        let radius = if density.metric {
            (wanted * density.projection.fixed_per_meter()).max(LEAST * pixel)
        } else {
            wanted * pixel
        };
        let level = density.level(radius)?;
        let first = first_spot(density, level);
        let mut draws: Vec<(u32, Range<u32>)> = Vec::new();
        for (copy, turn) in (0..).zip(ground.copies.clone()) {
            for (range, area) in &level.chunks {
                if !ground.reaches(*area, turn, density.widest(radius, *area) / pixel) {
                    continue;
                }
                let range = first + range.start..first + range.end;
                match draws.last_mut() {
                    Some((last, own)) if *last == copy && own.end == range.start => {
                        own.end = range.end;
                    }
                    _ => draws.push((copy, range)),
                }
            }
        }
        let spots = draws.iter().map(|(_, range)| range.len()).sum::<usize>();
        let across = radius / pixel * ground.viewport.scale;
        // Moins fine s'il le faut, mais jamais au point que cela se voie.
        let work = spots as f64 * (2.0 * FINE).powi(2);
        let fine = FINE * (MAX_WORK / work).sqrt().min(1.0);
        (!draws.is_empty()).then_some(Seen {
            radius,
            draws,
            scale: (across / fine.max(COARSE)).clamp(1.0, SMALLEST),
        })
    }
}

/// Rang du premier point d'une liste, toutes étant l'une après l'autre.
fn first_spot(density: &Density, level: &Level) -> u32 {
    let before = density
        .levels
        .iter()
        .take_while(|other| other.cell < level.cell);
    before.map(|level| level.spots.len() as u32).sum()
}

/// Image où s'ajoutent les taches.
struct Sheet {
    size: wgpu::Extent3d,
    view: wgpu::TextureView,
    group: wgpu::BindGroup,
}

/// Carte de densité d'une couche, sur la carte graphique.
pub(crate) struct GpuHeat {
    source: Arc<Density>,
    /// Points de toutes les listes, l'une après l'autre.
    spots: wgpu::Buffer,
    paint: wgpu::Buffer,
    paint_group: wgpu::BindGroup,
    sheet: Option<Sheet>,
    draws: Vec<(u32, Range<u32>)>,
}

/// Ce que partagent toutes les cartes de densité.
pub(crate) struct HeatTools {
    paint_layout: wgpu::BindGroupLayout,
    sheet_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    spread: wgpu::RenderPipeline,
    lay: wgpu::RenderPipeline,
}

impl HeatTools {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        view_layout: &wgpu::BindGroupLayout,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("densité"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(include_str!("view.wgsl"), include_str!("heat.wgsl")).into(),
            ),
        });
        let paint_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("densité"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(PAINT_SIZE),
                },
                count: None,
            }],
        });
        let sheet_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("taches"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let layout = |sheet| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("densité"),
                bind_group_layouts: &[Some(view_layout), Some(&paint_layout), sheet],
                immediate_size: 0,
            })
        };
        let pipeline =
            |vertex, fragment, layout, buffers: &[_], topology, depth_stencil, target| {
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
                    depth_stencil,
                    multisample: Default::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some(fragment),
                        compilation_options: Default::default(),
                        targets: &[Some(target)],
                    }),
                    multiview_mask: None,
                    cache: None,
                })
            };
        let added = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        Self {
            spread: pipeline(
                "vs_spread",
                "fs_spread",
                &layout(None),
                &[Some(wgpu::VertexBufferLayout {
                    array_stride: SPOT_SIZE,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Uint32x2, 1 => Float32],
                })],
                wgpu::PrimitiveTopology::TriangleStrip,
                None,
                wgpu::ColorTargetState {
                    format: SHEET_FORMAT,
                    blend: Some(wgpu::BlendState {
                        color: added,
                        alpha: added,
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                },
            ),
            lay: pipeline(
                "vs_lay",
                "fs_lay",
                &layout(Some(&sheet_layout)),
                &[],
                wgpu::PrimitiveTopology::TriangleList,
                // Posée au sol, comme les autres couches.
                Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::Always),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                },
            ),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("densité"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            paint_layout,
            sheet_layout,
        }
    }

    fn sheet(&self, device: &wgpu::Device, size: wgpu::Extent3d) -> Sheet {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("taches"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: SHEET_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&Default::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("taches"),
            layout: &self.sheet_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        Sheet { size, view, group }
    }

    /// Ajoute les taches d'une couche dans son image à part. `views` : voir [`crate::vector`].
    pub fn spread(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        views: &wgpu::BindGroup,
        heat: &GpuHeat,
    ) {
        let Some(sheet) = &heat.sheet else { return };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("taches"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &sheet.view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.spread);
        pass.set_bind_group(1, &heat.paint_group, &[]);
        pass.set_vertex_buffer(0, heat.spots.slice(..));
        for (copy, range) in &heat.draws {
            pass.set_bind_group(0, views, &[copy * UNIFORM_STEP as u32]);
            pass.draw(0..4, range.clone());
        }
    }

    /// Pose la dernière image faite pour cette couche.
    pub fn lay(&self, pass: &mut wgpu::RenderPass, views: &wgpu::BindGroup, heat: &GpuHeat) {
        if let Some(sheet) = &heat.sheet {
            pass.set_pipeline(&self.lay);
            pass.set_bind_group(0, views, &[0]);
            pass.set_bind_group(1, &heat.paint_group, &[]);
            pass.set_bind_group(2, &sheet.group, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

impl GpuHeat {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        tools: &HeatTools,
        source: &Arc<Density>,
    ) -> Self {
        let lists = || source.levels.iter().map(|level| &level.spots);
        let size = lists().map(Vec::len).sum::<usize>() as u64 * SPOT_SIZE;
        let spots = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("points étalés"),
            size: size.max(SPOT_SIZE),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // `None` : aucun point, ou la carte graphique ne répond plus.
        let whole = wgpu::BufferSize::new(size);
        if let Some(mut bytes) = whole.and_then(|size| queue.write_buffer_with(&spots, 0, size)) {
            for (rank, Spot { at: [x, y], weight }) in lists().flatten().enumerate() {
                let place = rank * SPOT_SIZE as usize;
                let parts = [x.to_le_bytes(), y.to_le_bytes(), weight.to_le_bytes()];
                bytes
                    .slice(place..place + SPOT_SIZE as usize)
                    .copy_from_slice(parts.as_flattened());
            }
        }
        let paint = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("densité"),
            size: PAINT_SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let paint_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("densité"),
            layout: &tools.paint_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: paint.as_entire_binding(),
            }],
        });
        Self {
            source: source.clone(),
            spots,
            paint,
            paint_group,
            sheet: None,
            draws: Vec::new(),
        }
    }

    pub fn is_from(&self, density: &Arc<Density>) -> bool {
        Arc::ptr_eq(&self.source, density)
    }

    /// Prépare l'image suivante. `size` : celle de l'écran, en pixels.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        tools: &HeatTools,
        (heat, seen): (&Heat, &Seen),
        ground: &GroundView,
        size: wgpu::Extent3d,
    ) {
        let part = |length: u32| (f64::from(length) / seen.scale).ceil().max(1.0) as u32;
        let size = wgpu::Extent3d {
            width: part(size.width),
            height: part(size.height),
            depth_or_array_layers: 1,
        };
        if self.sheet.as_ref().is_none_or(|sheet| sheet.size != size) {
            self.sheet = Some(tools.sheet(device, size));
        }
        let colors = &heat.ramp[..heat.ramp.len().min(COLORS)];
        let mut paint = Vec::with_capacity(PAINT_SIZE as usize / 4);
        for color in colors {
            paint.extend(srgb_to_linear(*color));
            paint.push(1.0);
        }
        paint.resize(4 * COLORS, 0.0);
        let peak = self.source.peak(seen.radius);
        let unit = ground.fixed_size / 32f64.exp2();
        paint.extend(ground.toward);
        paint.extend([
            colors.len().saturating_sub(1) as f64,
            seen.radius * unit,
            f64::from(heat.intensity) / peak,
            ground.viewport.width / f64::from(size.width),
            ground.flatness,
        ]);
        let mut paint = floats(&paint);
        let metric: u32 = match (self.source.metric, self.source.projection) {
            (true, Projection::WebMercator) => 1,
            (true, Projection::Wgs84) => 2,
            _ => 0,
        };
        paint.extend(metric.to_le_bytes());
        queue.write_buffer(&self.paint, 0, &paint);
        self.draws.clone_from(&seen.draws);
    }
}
