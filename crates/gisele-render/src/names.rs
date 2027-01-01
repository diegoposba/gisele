//! Dessin des étiquettes choisies : tous les contours, puis toutes les lettres, pour qu'un contour
//! ne couvre pas la lettre d'à côté.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use gisele_core::labels::LabelStyle;

use crate::along::{Manner, Stance};
use crate::letters::{AtlasPatch, Letter, REACH_SHARE, WIDEST_HALO};
use crate::naming::{BASELINE, Name, NameKey, Naming};
use crate::{DEPTH_FORMAT, Scene, instance_buffer};

/// Durée du fondu d'une étiquette qui paraît ou disparaît.
const FADE: Duration = Duration::from_millis(150);
/// Nombres de 4 octets par lettre.
const LETTER: usize = 19;
const UNIFORMS: u64 = 112;
/// D'un texte droit, à son lieu.
const UPRIGHT: Stance = Stance {
    at: [0.0; 2],
    turn: [1.0, 0.0],
};

/// Étiquette à l'écran.
struct Shown {
    name: Name,
    /// Début du fondu, compté en durées de fondu depuis `built`. Négatif s'il était en cours.
    start: f32,
    leaving: bool,
    /// Sur une ligne, le texte la parcourt depuis sa fin. Il se retourne quand la carte tourne.
    reversed: bool,
}

/// Lettres telles que la carte graphique les lit.
#[derive(Default)]
struct Sheet(Vec<u32>);

impl Sheet {
    /// `corner` : coin haut gauche de son image. `stance` : autour de quoi elle tourne, en pixels
    /// depuis son lieu.
    fn push(
        &mut self,
        shown: &Shown,
        style: &LabelStyle,
        letter: &Letter,
        corner: [f32; 2],
        stance: Stance,
    ) {
        let [color, halo] = [style.color, style.halo]
            .map(|[red, green, blue]| u32::from_le_bytes([red, green, blue, 255]));
        let halo_width = style.halo_width.min(WIDEST_HALO * style.size);
        let way = if shown.leaving { -1.0f32 } else { 1.0 };
        let letters = &mut self.0;
        letters.extend(shown.name.at);
        letters.push(shown.name.copy.cast_unsigned());
        letters.extend([shown.start, way].map(f32::to_bits));
        letters.extend(corner.map(f32::to_bits));
        letters.extend(letter.size.map(|side| (side * style.size).to_bits()));
        let [left, top, width, height] = letter.image.map(u32::from);
        letters.extend([left | top << 16, width | height << 16]);
        letters.extend([color, halo]);
        letters.extend([style.size, halo_width].map(f32::to_bits));
        letters.extend(stance.at.map(f32::to_bits));
        letters.extend(stance.turn.map(f32::to_bits));
    }

    fn bytes(&self) -> Vec<u8> {
        self.0.iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    fn count(&self) -> u32 {
        (self.0.len() / LETTER) as u32
    }
}

struct Atlas {
    side: u32,
    texture: wgpu::Texture,
    group: wgpu::BindGroup,
}

pub struct NameLayer {
    halo: wgpu::RenderPipeline,
    text: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    uniforms: wgpu::Buffer,
    atlas: Option<Atlas>,
    shown: Vec<Shown>,
    styles: HashMap<u32, LabelStyle>,
    /// D'abord les lettres qui ne changent pas, `still`, puis celles qui suivent des lignes,
    /// replacées à chaque image.
    letters: wgpu::Buffer,
    still: u32,
    count: u32,
    /// Moment où les étiquettes ont été reçues.
    built: Instant,
    /// Certaines paraissent ou disparaissent.
    changing: bool,
}

/// Part d'une étiquette déjà visible.
fn strength(shown: &Shown, now: f32) -> f32 {
    let age = (now - shown.start).clamp(0.0, 1.0);
    if shown.leaving { 1.0 - age } else { age }
}

impl NameLayer {
    pub fn new(device: &wgpu::Device, target_format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("étiquettes"),
            source: wgpu::ShaderSource::Wgsl(include_str!("names.wgsl").into()),
        });
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty,
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("étiquettes"),
            entries: &[
                entry(
                    0,
                    wgpu::ShaderStages::VERTEX,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    1,
                    wgpu::ShaderStages::FRAGMENT,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    2,
                    wgpu::ShaderStages::FRAGMENT,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("étiquettes"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |entry_point| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("étiquettes"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(entry_point),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: LETTER as u64 * 4,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &wgpu::vertex_attr_array![
                            0 => Uint32x2,
                            1 => Sint32,
                            2 => Float32x2,
                            3 => Float32x4,
                            4 => Uint16x4,
                            5 => Unorm8x4,
                            6 => Unorm8x4,
                            7 => Float32x2,
                            8 => Float32x4,
                        ],
                    })],
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleStrip,
                    ..Default::default()
                },
                // Les textes se posent sur tout le reste, volumes compris.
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
            })
        };
        Self {
            halo: pipeline("vs_halo"),
            text: pipeline("vs_text"),
            layout,
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("lettres"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            uniforms: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("étiquettes"),
                size: UNIFORMS,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            atlas: None,
            shown: Vec::new(),
            styles: HashMap::new(),
            letters: instance_buffer(device, 4096),
            still: 0,
            count: 0,
            built: Instant::now(),
            changing: false,
        }
    }

    fn now(&self) -> f32 {
        self.built.elapsed().as_secs_f32() / FADE.as_secs_f32()
    }

    /// Vrai si des étiquettes sont encore en train de paraître ou de disparaître.
    pub fn is_fading(&self) -> bool {
        self.changing && self.now() < 1.0
    }

    /// Montre ces étiquettes à la place des précédentes. `fading` : en douceur.
    pub fn show(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        naming: Naming,
        fading: bool,
    ) {
        if let Some(patch) = &naming.patch {
            self.send(device, queue, patch);
        }
        let now = self.now();
        let before: HashMap<NameKey, f32> = (self.shown.iter())
            .map(|shown| (shown.name.key(), strength(shown, now)))
            .collect();
        let mut leaving = std::mem::take(&mut self.shown);
        self.shown = (naming.names.into_iter())
            .map(|name| {
                let seen = before.get(&name.key()).copied().unwrap_or_default();
                let start = if fading { -seen } else { -1.0 };
                let reversed = name.track.as_ref().is_some_and(|track| track.reversed);
                Shown {
                    name,
                    start,
                    leaving: false,
                    reversed,
                }
            })
            .collect();
        // Une étiquette qui change d'aspect ne laisse pas son ancien texte derrière elle.
        let stays = |layer: u32| {
            naming.styles.iter().any(|(id, _)| *id == layer) && !naming.changed.contains(&layer)
        };
        let kept: HashSet<NameKey> = self.shown.iter().map(|shown| shown.name.key()).collect();
        leaving.retain(|shown| {
            fading
                && !naming.cleared
                && stays(shown.name.layer)
                && !kept.contains(&shown.name.key())
        });
        let leaving = leaving.into_iter().filter_map(|shown| {
            let seen = strength(&shown, now);
            (seen > 0.0).then_some(Shown {
                start: seen - 1.0,
                leaving: true,
                ..shown
            })
        });
        self.shown.extend(leaving);
        self.changing = (self.shown.iter()).any(|shown| shown.leaving || shown.start > -1.0);
        self.built = Instant::now();
        self.styles = naming.styles.into_iter().collect();
        let mut sheet = Sheet::default();
        let mut moving = 0;
        for shown in &self.shown {
            let Some(style) = self.styles.get(&shown.name.layer) else {
                continue;
            };
            let letters = &shown.name.line.letters;
            if shown.name.track.is_some() {
                moving += letters.len() * LETTER * 4;
                continue;
            }
            for (letter, at) in letters {
                let corner = |k: usize| shown.name.start[k] + (at[k] + letter.from[k]) * style.size;
                sheet.push(shown, style, letter, [corner(0), corner(1)], UPRIGHT);
            }
        }
        self.still = sheet.count();
        self.count = self.still;
        let bytes = sheet.bytes();
        let size = (bytes.len() + moving) as u64;
        if size > self.letters.size() {
            self.letters = instance_buffer(device, size.next_power_of_two());
        }
        if !bytes.is_empty() {
            queue.write_buffer(&self.letters, 0, &bytes);
        }
    }

    /// Pose les textes qui suivent des lignes, telles qu'elles sont à l'écran.
    fn follow(&mut self, queue: &wgpu::Queue, scene: &Scene) {
        let sight = scene.ground.sight(&scene.matrix);
        let mut sheet = Sheet::default();
        for shown in &mut self.shown {
            let Some((track, style)) =
                (shown.name.track.clone()).zip(self.styles.get(&shown.name.layer))
            else {
                continue;
            };
            let name = &shown.name;
            let manner = Manner {
                size: style.size,
                shift: track.shift,
                curved: style.curved,
            };
            let points = track.screen(&sight, name.copy);
            let center = sight.place(name.at, name.copy);
            let Some((points, center)) = points.zip(center) else {
                continue;
            };
            let Some(laid) = track.lay(&points, &name.line, manner, Some(shown.reversed)) else {
                continue;
            };
            shown.reversed = laid.reversed;
            for ((letter, at), stance) in shown.name.line.letters.iter().zip(&laid.stances) {
                // Elle tourne autour du milieu de son dessin, à mi-hauteur du texte.
                let corner = [
                    -letter.size[0] / 2.0 * style.size,
                    (BASELINE + at[1] + letter.from[1]) * style.size,
                ];
                let away = [0, 1].map(|k| stance.at[k] - center[k] as f32);
                let stance = Stance {
                    at: away,
                    ..*stance
                };
                sheet.push(shown, style, letter, corner, stance);
            }
        }
        self.count = self.still + sheet.count();
        if sheet.count() > 0 {
            let start = u64::from(self.still) * LETTER as u64 * 4;
            queue.write_buffer(&self.letters, start, &sheet.bytes());
        }
    }

    /// Envoie ce qui change dans l'image des lettres.
    fn send(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, patch: &AtlasPatch) {
        if self
            .atlas
            .as_ref()
            .is_none_or(|atlas| atlas.side != patch.side)
        {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("lettres"),
                size: wgpu::Extent3d {
                    width: patch.side,
                    height: patch.side,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("étiquettes"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.uniforms.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(
                            &texture.create_view(&Default::default()),
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            self.atlas = Some(Atlas {
                side: patch.side,
                texture,
                group,
            });
        }
        let Some(atlas) = &self.atlas else { return };
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &atlas.texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: patch.top,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            &patch.rows,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(patch.side),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width: patch.side,
                height: patch.rows.len() as u32 / patch.side,
                depth_or_array_layers: 1,
            },
        );
    }

    pub fn prepare(&mut self, queue: &wgpu::Queue, scene: &Scene) {
        self.follow(queue, scene);
        let Some(atlas) = self.atlas.as_ref().filter(|_| self.count > 0) else {
            return;
        };
        let ground = scene.ground;
        let mut words: Vec<u32> = (scene.matrix.iter().flatten())
            .map(|value| value.to_bits())
            .collect();
        words.extend(ground.center);
        let view = ground.viewport;
        let floats = [
            view.width / 2.0,
            view.height / 2.0,
            ground.fixed_size / 32f64.exp2(),
            ground.fixed_size,
            view.scale,
            f64::from(self.now()),
            f64::from(atlas.side),
            f64::from(REACH_SHARE),
        ];
        words.extend(floats.map(|value| (value as f32).to_bits()));
        let bytes: Vec<u8> = words.iter().flat_map(|v| v.to_le_bytes()).collect();
        queue.write_buffer(&self.uniforms, 0, &bytes);
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass) {
        let Some(atlas) = self.atlas.as_ref().filter(|_| self.count > 0) else {
            return;
        };
        for pipeline in [&self.halo, &self.text] {
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &atlas.group, &[]);
            pass.set_vertex_buffer(0, self.letters.slice(..));
            pass.draw(0..4, 0..self.count);
        }
    }
}
