//! Moteur de rendu de Gisèle.
//!
//! Il dessine dans n'importe quelle texture wgpu : la fenêtre de l'application
//! ou une image en mémoire (tests, export). Il ne connaît pas Tauri.

mod tiles;

use gisele_core::camera::VisibleTile;
use gisele_core::tile::{TileId, TileImage};
use tiles::TileLayer;

/// Couleur du fond, en sRGB 8 bits.
pub const BACKGROUND: [u8; 3] = [233, 228, 216];

/// Ce que le moteur doit dessiner.
#[derive(Debug, Clone, Copy)]
pub struct Scene<'a> {
    /// Taille de la vue en pixels logiques. L'image peut avoir plus de pixels sur un écran dense.
    pub size: [f64; 2],
    pub tiles: &'a [VisibleTile],
}

/// Convertit une couleur sRGB 8 bits (celle des maquettes) en valeurs linéaires (celles du calcul).
fn srgb_to_linear(rgb: [u8; 3]) -> [f64; 3] {
    rgb.map(|c| {
        let c = f64::from(c) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    })
}

pub struct Renderer {
    tiles: TileLayer,
}

impl Renderer {
    /// `target_format` est le format des vues dans lesquelles on dessinera.
    pub fn new(device: &wgpu::Device, target_format: wgpu::TextureFormat) -> Self {
        Self {
            tiles: TileLayer::new(device, target_format),
        }
    }

    /// Envoie une tuile à la carte graphique, en remplaçant l'éventuelle version précédente.
    pub fn add_tile(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        id: TileId,
        image: &TileImage,
    ) {
        self.tiles.add(device, queue, id, image);
    }

    pub fn has_tile(&self, id: TileId) -> bool {
        self.tiles.contains(id)
    }

    /// Dessine la scène dans `view`, puis soumet le travail à la carte graphique.
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        view: &wgpu::TextureView,
        scene: &Scene,
    ) {
        self.tiles.prepare(device, queue, scene);
        let [r, g, b] = srgb_to_linear(BACKGROUND);
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scène"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            self.tiles.draw(&mut pass);
        }
        queue.submit([encoder.finish()]);
    }
}

/// Dessine la scène dans une image en mémoire et renvoie ses pixels RVBA (sRGB).
/// Le moteur doit avoir été créé pour le format `Rgba8UnormSrgb`.
/// Sert aux tests ; plus tard, à l'export.
pub fn render_to_image(
    renderer: &mut Renderer,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    (width, height): (u32, u32),
    scene: &Scene,
) -> Vec<u8> {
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
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    renderer.render(
        device,
        queue,
        &texture.create_view(&Default::default()),
        scene,
    );

    // Les lignes copiées doivent être alignées sur 256 octets.
    let row = width * 4;
    let padded_row = row.next_multiple_of(256);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("lecture"),
        size: u64::from(padded_row) * u64::from(height),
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
