//! Moteur de rendu de Gisèle.
//!
//! Il dessine dans n'importe quelle texture wgpu : la fenêtre de l'application
//! ou une image en mémoire (tests, export). Il ne connaît pas Tauri.

/// Couleur RVB linéaire, composantes entre 0 et 1.
pub type Rgb = [f32; 3];

/// Couleurs proposées pour le triangle de démonstration, en sRGB 8 bits.
pub const DEMO_COLORS: [[u8; 3]; 3] = [[176, 122, 48], [127, 145, 114], [130, 56, 40]];

/// Couleur du fond, en sRGB 8 bits.
pub const BACKGROUND: [u8; 3] = [233, 228, 216];

/// Ce que le moteur doit dessiner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scene {
    pub background: Rgb,
    pub triangle: Rgb,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            background: srgb_to_linear(BACKGROUND),
            triangle: srgb_to_linear(DEMO_COLORS[0]),
        }
    }
}

/// Convertit une couleur sRGB 8 bits (celle des maquettes) en valeurs linéaires (celles du calcul).
pub fn srgb_to_linear(rgb: [u8; 3]) -> Rgb {
    rgb.map(|c| {
        let c = f32::from(c) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    })
}

/// Ressources graphiques qui ne dépendent pas de la taille de la cible.
pub struct Renderer {
    pipeline: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    target_format: wgpu::TextureFormat,
}

impl Renderer {
    /// `target_format` est le format des vues dans lesquelles on dessinera.
    pub fn new(device: &wgpu::Device, target_format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("triangle"),
            source: wgpu::ShaderSource::Wgsl(include_str!("triangle.wgsl").into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("triangle"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(target_format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("uniforms"),
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("uniforms"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            }],
        });
        Self {
            pipeline,
            uniforms,
            bind_group,
            target_format,
        }
    }

    pub fn target_format(&self) -> wgpu::TextureFormat {
        self.target_format
    }

    /// Dessine la scène dans `view`, de taille `width` × `height` pixels, puis soumet le travail.
    pub fn render(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        view: &wgpu::TextureView,
        (width, height): (u32, u32),
        scene: &Scene,
    ) {
        let [r, g, b] = scene.triangle;
        let (w, h) = (width as f32, height as f32);
        let bytes: Vec<u8> = [r, g, b, 1.0, w, h, 0.0, 0.0]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        queue.write_buffer(&self.uniforms, 0, &bytes);

        let [br, bg, bb] = scene.background.map(f64::from);
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scène"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: br,
                            g: bg,
                            b: bb,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        queue.submit([encoder.finish()]);
    }
}

/// Dessine la scène dans une image en mémoire et renvoie ses pixels RGBA (sRGB).
/// Sert aux tests ; plus tard, à l'export.
pub fn render_to_image(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    width: u32,
    height: u32,
    scene: &Scene,
) -> Vec<u8> {
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("image"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let renderer = Renderer::new(device, format);
    renderer.render(
        device,
        queue,
        &texture.create_view(&Default::default()),
        (width, height),
        scene,
    );

    // Les lignes copiées doivent être alignées sur 256 octets.
    let row = width * 4;
    let padded_row = row.div_ceil(256) * 256;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("lecture"),
        size: u64::from(padded_row * height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_row),
                rows_per_image: None,
            },
        },
        texture.size(),
    );
    queue.submit([encoder.finish()]);
    buffer.map_async(wgpu::MapMode::Read, .., |result| {
        result.expect("lecture de l'image impossible");
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("la carte graphique ne répond pas");

    let data = buffer
        .slice(..)
        .get_mapped_range()
        .expect("image non lisible");
    data.chunks(padded_row as usize)
        .flat_map(|line| &line[..row as usize])
        .copied()
        .collect()
}
