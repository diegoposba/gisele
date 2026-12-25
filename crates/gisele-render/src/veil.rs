//! Couches transparentes : chacune est dessinée à part, telle qu'elle serait opaque, puis posée
//! d'un bloc sur la carte. Ses formes qui se chevauchent ne se foncent donc pas entre elles.

use crate::DEPTH_FORMAT;

/// Image où se dessine une couche avant d'être posée.
struct Sheet {
    size: wgpu::Extent3d,
    view: wgpu::TextureView,
    group: wgpu::BindGroup,
}

pub struct Veil {
    format: wgpu::TextureFormat,
    pipeline: wgpu::RenderPipeline,
    sheet: Option<Sheet>,
}

impl Veil {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("transparence"),
            source: wgpu::ShaderSource::Wgsl(include_str!("veil.wgsl").into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("transparence"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_veil"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            // Posée au sol, comme les autres couches.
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
                entry_point: Some("fs_veil"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    // Dessinées sur du vide, les couleurs sont déjà multipliées par leur opacité.
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            format,
            pipeline,
            sheet: None,
        }
    }

    /// Image à la taille de l'écran, où dessiner la couche.
    pub fn sheet(&mut self, device: &wgpu::Device, size: wgpu::Extent3d) -> wgpu::TextureView {
        if let Some(sheet) = self.sheet.as_ref().filter(|sheet| sheet.size == size) {
            return sheet.view.clone();
        }
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("transparence"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&Default::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("transparence"),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            }],
        });
        self.sheet = Some(Sheet {
            size,
            view: view.clone(),
            group,
        });
        view
    }

    /// Libère l'image, quand plus aucune couche n'est transparente.
    pub fn forget(&mut self) {
        self.sheet = None;
    }

    /// Pose la dernière couche dessinée. `opacity` : en pour cent.
    pub fn draw(&self, pass: &mut wgpu::RenderPass, opacity: u8) {
        if let Some(sheet) = &self.sheet {
            let opacity = u32::from(opacity);
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &sheet.group, &[]);
            pass.draw(0..3, opacity..opacity + 1);
        }
    }
}
