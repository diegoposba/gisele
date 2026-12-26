//! Couche de volumes. Le tampon de profondeur décide de ce qui cache quoi.

use gisele_core::block::LocalBlock;
use gisele_core::style::srgb_to_linear;

use crate::{DEPTH_FORMAT, instance_buffer, view_group};

/// Rectangle au sol, puis couleur et hauteur : huit nombres de 4 octets.
const INSTANCE_SIZE: u64 = 32;
/// Cinq faces de deux triangles.
const VERTICES: u32 = 30;

pub struct BlockLayer {
    pipeline: wgpu::RenderPipeline,
    view_group: wgpu::BindGroup,
    instances: wgpu::Buffer,
    count: u32,
}

impl BlockLayer {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, view: &wgpu::Buffer) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("volumes"),
            source: wgpu::ShaderSource::Wgsl(include_str!("blocks.wgsl").into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("volumes"),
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
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            view_group: view_group(device, &pipeline, view),
            pipeline,
            instances: instance_buffer(device, 16 * INSTANCE_SIZE),
            count: 0,
        }
    }

    pub fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, blocks: &[LocalBlock]) {
        let data: Vec<u8> = blocks
            .iter()
            .flat_map(|b| {
                let [r, g, blue] = srgb_to_linear(b.color);
                [b.min[0], b.min[1], b.max[0], b.max[1], r, g, blue, b.height]
            })
            .flat_map(|v| (v as f32).to_le_bytes())
            .collect();
        if data.len() as u64 > self.instances.size() {
            self.instances = instance_buffer(device, data.len().next_power_of_two() as u64);
        }
        queue.write_buffer(&self.instances, 0, &data);
        self.count = blocks.len() as u32;
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass) {
        if self.count == 0 {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.view_group, &[]);
        pass.set_vertex_buffer(0, self.instances.slice(..));
        pass.draw(0..VERTICES, 0..self.count);
    }
}
