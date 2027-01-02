//! Moteur de rendu de Gisèle.
//!
//! Il dessine dans n'importe quelle texture wgpu : la fenêtre de l'application
//! ou une image en mémoire (tests, export). Il ne connaît pas Tauri.

mod along;
mod blocks;
mod heat;
mod letters;
mod mesh;
mod names;
mod naming;
mod tiles;
mod vector;
mod veil;

use std::time::Duration;

use blocks::BlockLayer;
use gisele_core::block::LocalBlock;
use gisele_core::camera::GroundView;
use gisele_core::style::srgb_to_linear;
use gisele_core::tile::{TileId, TileImage};
use names::NameLayer;
use tiles::TileLayer;
use vector::VectorLayers;
use veil::Veil;

pub use heat::Heat;
pub use letters::{FAMILY, FontFamily, families, has_family};
pub use mesh::LayerMesh;
pub use naming::{
    LayerLabels, Name, NameKey, Namer, Naming, Request, Shapes, Span, Symbols, Wording,
};
pub use tiles::{TileFilter, Tiles};
pub use vector::{Chosen, Classes, DrawnLayer, MARKED, Sizes, Tint};

/// Couleur de la carte vide, en sRGB 8 bits, selon le thème.
pub const BACKGROUND: [u8; 3] = [233, 228, 216];
pub const DARK_BACKGROUND: [u8; 3] = [48, 42, 37];

/// Profondeur, pour les volumes, et pochoir, pour l'entité choisie.
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;

/// Ce que le moteur doit dessiner. Les positions sont locales : voir `gisele_core::camera`.
#[derive(Debug, Clone, Copy)]
pub struct Scene<'a> {
    /// Matrice de la caméra, par colonnes.
    pub matrix: [[f32; 4]; 4],
    /// Couleur là où rien n'est dessiné, en sRGB.
    pub background: [u8; 3],
    /// Fond de carte, et ses teintes.
    pub base: Tiles<'a>,
    pub filter: TileFilter,
    pub ground: &'a GroundView,
    /// Couches vecteur, de bas en haut.
    pub layers: &'a [DrawnLayer],
    /// Couches d'images, de bas en haut.
    pub images: &'a [DrawnImages<'a>],
    pub chosen: Option<Chosen>,
    pub blocks: &'a [LocalBlock],
}

/// Couche d'images à dessiner.
#[derive(Debug, Clone, Copy)]
pub struct DrawnImages<'a> {
    pub tiles: Tiles<'a>,
    /// Nombre de couches de [`Scene::layers`] qui sont dessous.
    pub above: usize,
    /// En pour cent.
    pub opacity: u8,
}

/// Couche à dessiner, d'après son rang parmi celles de son genre.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Item {
    Images(usize),
    Vector(usize),
}

/// Tampon de positions, une entrée par objet dessiné.
fn instance_buffer(device: &wgpu::Device, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("positions"),
        size,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Relie la matrice de la caméra au groupe 0 d'un programme graphique.
fn view_group(
    device: &wgpu::Device,
    pipeline: &wgpu::RenderPipeline,
    view: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("vue"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: view.as_entire_binding(),
        }],
    })
}

/// Commence à dessiner dans `view`. La profondeur, qui ne sert qu'aux volumes, et le pochoir
/// repartent de zéro.
fn begin_pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    depth: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("scène"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: depth,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(1.0),
                store: wgpu::StoreOp::Discard,
            }),
            stencil_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(0),
                store: wgpu::StoreOp::Discard,
            }),
        }),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

pub struct Renderer {
    matrix: wgpu::Buffer,
    tiles: TileLayer,
    vectors: VectorLayers,
    veil: Veil,
    blocks: BlockLayer,
    names: NameLayer,
    /// Tampon de profondeur, à la taille de la dernière image.
    depth: Option<wgpu::Texture>,
}

impl Renderer {
    /// `target_format` est le format des vues dans lesquelles on dessinera.
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target_format: wgpu::TextureFormat,
    ) -> Self {
        let matrix = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("caméra"),
            size: 64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            tiles: TileLayer::new(device, queue, target_format, &matrix),
            vectors: VectorLayers::new(device, target_format),
            veil: Veil::new(device, target_format),
            blocks: BlockLayer::new(device, target_format, &matrix),
            names: NameLayer::new(device, target_format),
            matrix,
            depth: None,
        }
    }

    /// Envoie une tuile d'un service à la carte graphique, en remplaçant l'éventuelle version
    /// précédente.
    pub fn add_tile(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        source: u32,
        id: TileId,
        image: &TileImage,
    ) {
        self.tiles.add(device, queue, (source, id), image);
    }

    pub fn has_tile(&self, source: u32, id: TileId) -> bool {
        self.tiles.contains(source, id)
    }

    /// Oublie les images d'un service.
    pub fn forget_tiles(&mut self, source: u32) {
        self.tiles.forget(source);
    }

    /// Ajoute une couche vecteur, ou remplace ses géométries. Elles partent vers la carte
    /// graphique avec [`Self::upload_layers`].
    pub fn add_layer(&mut self, device: &wgpu::Device, id: u32, mesh: LayerMesh) {
        self.vectors.add(device, id, mesh);
    }

    /// Envoie les géométries en attente pendant `budget`, pour ne pas figer la carte. Les
    /// versions simplifiées partent d'abord : chaque couche se voit vite, puis se précise.
    /// Vrai s'il en reste à envoyer.
    pub fn upload_layers(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        budget: Duration,
    ) -> bool {
        self.vectors.upload(device, queue, budget)
    }

    /// Copie une couche déjà envoyée, sans occuper une seconde fois la mémoire de ses géométries.
    pub fn duplicate_layer(&mut self, device: &wgpu::Device, id: u32, copy: u32) {
        self.vectors.duplicate(device, id, copy);
    }

    /// Oublie une couche. Sa mémoire est libérée si aucune copie ne s'en sert encore.
    pub fn remove_layer(&mut self, id: u32) {
        self.vectors.remove(id);
    }

    /// Montre des étiquettes à la place des précédentes. `fading` : en douceur, voir
    /// [`Self::is_fading`].
    pub fn show_names(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        naming: Naming,
        fading: bool,
    ) {
        self.names.show(device, queue, naming, fading);
    }

    /// Vrai tant que des étiquettes paraissent ou disparaissent : la prochaine image sera
    /// différente, même si rien d'autre ne change.
    pub fn is_fading(&self) -> bool {
        self.names.is_fading()
    }

    /// Vue du tampon de profondeur, recréé si la taille de l'image a changé.
    fn depth_view(&mut self, device: &wgpu::Device, size: wgpu::Extent3d) -> wgpu::TextureView {
        if self.depth.as_ref().is_none_or(|d| d.size() != size) {
            self.depth = Some(device.create_texture(&wgpu::TextureDescriptor {
                label: Some("profondeur"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: DEPTH_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
                texture_binding_view_dimension: None,
            }));
        }
        let depth = self.depth.as_ref().expect("créé juste au-dessus");
        depth.create_view(&Default::default())
    }

    /// Dessine la scène dans `view`, puis soumet le travail à la carte graphique.
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        view: &wgpu::TextureView,
        scene: &Scene,
    ) {
        queue.write_buffer(&self.matrix, 0, &vector::bytes(&scene.matrix));
        let images = scene.images.iter().map(|images| images.tiles);
        let services = std::iter::once(scene.base).chain(images);
        self.tiles.prepare(device, queue, services, scene.filter);
        let size = view.texture().size();
        self.vectors.prepare(device, queue, scene, size);
        self.blocks.prepare(device, queue, scene.blocks);
        self.names.prepare(queue, scene);
        let depth = self.depth_view(device, size);
        let [r, g, b] = srgb_to_linear(scene.background);
        let background = wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 });
        let items = self.items(scene);
        let faded: Vec<usize> = (0..items.len())
            .filter(|rank| items[*rank].1 < 100)
            .collect();
        if faded.is_empty() {
            self.veil.forget();
        }
        let mut encoder = device.create_command_encoder(&Default::default());
        self.vectors.spread(&mut encoder);
        // La carte se dessine d'un trait, sauf si plusieurs couches sont transparentes : chacune
        // passe par la même image à part, juste avant d'être posée.
        let mut next = 0;
        for step in 0..faded.len().max(1) {
            let rank = faded.get(step).copied();
            if let Some(rank) = rank {
                let sheet = self.veil.sheet(device, size);
                let empty = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
                let mut pass = begin_pass(&mut encoder, &sheet, &depth, empty);
                self.draw(&mut pass, &items[rank..=rank]);
            }
            let load = if step == 0 {
                background
            } else {
                wgpu::LoadOp::Load
            };
            let mut pass = begin_pass(&mut encoder, view, &depth, load);
            if step == 0 {
                self.tiles.draw(&mut pass, 0);
            }
            if let Some(rank) = rank {
                self.draw(&mut pass, &items[next..rank]);
                self.veil.draw(&mut pass, items[rank].1);
                next = rank + 1;
            }
            if step + 1 >= faded.len() {
                self.draw(&mut pass, &items[next..]);
                self.blocks.draw(&mut pass);
                self.names.draw(&mut pass);
            }
        }
        queue.submit([encoder.finish()]);
    }

    /// Couches de la scène, de bas en haut, et leur opacité. Celles qui sont hors de l'écran n'y sont
    /// pas.
    fn items(&self, scene: &Scene) -> Vec<(Item, u8)> {
        let mut items = Vec::new();
        // Le fond de carte est le premier service.
        let mut images = (1..).zip(scene.images).peekable();
        for (rank, (place, opacity)) in self.vectors.order().enumerate() {
            while let Some((sheet, own)) = images.next_if(|(_, own)| own.above <= place) {
                items.push((Item::Images(sheet), own.opacity));
            }
            items.push((Item::Vector(rank), opacity));
        }
        items.extend(images.map(|(sheet, own)| (Item::Images(sheet), own.opacity)));
        items
    }

    fn draw(&self, pass: &mut wgpu::RenderPass, items: &[(Item, u8)]) {
        for (item, _) in items {
            match item {
                Item::Images(sheet) => self.tiles.draw(pass, *sheet),
                Item::Vector(rank) => self.vectors.draw(pass, *rank),
            }
        }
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
