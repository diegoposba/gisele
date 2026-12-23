//! Rendu dans une image en mémoire, puis lecture de pixels choisis.
//! Sans carte graphique ni rendu logiciel disponible, les tests sont sautés (message affiché).

use gisele_core::camera::VisibleTile;
use gisele_core::tile::{TileId, TileImage};
use gisele_render::{BACKGROUND, Renderer, Scene, render_to_image};

const NW: [u8; 3] = [200, 40, 40];
const NE: [u8; 3] = [40, 160, 60];
const SW: [u8; 3] = [50, 70, 190];
const SE: [u8; 3] = [230, 200, 60];

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
}

impl Gpu {
    fn new() -> Option<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).ok();
        let Some(adapter) = adapter else {
            eprintln!("Aucun adaptateur graphique : test sauté.");
            return None;
        };
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let renderer = Renderer::new(&device, wgpu::TextureFormat::Rgba8UnormSrgb);
        Some(Self {
            device,
            queue,
            renderer,
        })
    }

    /// Ajoute une tuile dont chaque quart a sa couleur.
    fn add(&mut self, id: TileId, [nw, ne, sw, se]: [[u8; 3]; 4]) {
        let mut rgba = Vec::new();
        for y in 0..16 {
            for x in 0..16 {
                let [r, g, b] = match (x < 8, y < 8) {
                    (true, true) => nw,
                    (false, true) => ne,
                    (true, false) => sw,
                    (false, false) => se,
                };
                rgba.extend([r, g, b, 255]);
            }
        }
        let image = TileImage {
            width: 16,
            height: 16,
            rgba,
        };
        self.renderer
            .add_tile(&self.device, &self.queue, id, &image);
    }

    fn draw(&mut self, pixels: (u32, u32), size: [f64; 2], tiles: &[VisibleTile]) -> Image {
        let scene = Scene { size, tiles };
        let rgba = render_to_image(
            &mut self.renderer,
            &self.device,
            &self.queue,
            pixels,
            &scene,
        );
        Image {
            rgba,
            width: pixels.0,
        }
    }
}

struct Image {
    rgba: Vec<u8>,
    width: u32,
}

impl Image {
    fn is(&self, x: u32, y: u32, expected: [u8; 3]) -> bool {
        let i = ((y * self.width + x) * 4) as usize;
        self.rgba[i..i + 3]
            .iter()
            .zip(expected)
            .all(|(a, b)| a.abs_diff(b) <= 2)
    }
}

fn visible(id: TileId, min: [f64; 2], max: [f64; 2]) -> VisibleTile {
    VisibleTile { id, min, max }
}

#[test]
fn draws_a_tile_the_right_way_up_and_in_place() {
    let Some(mut gpu) = Gpu::new() else { return };
    let id = TileId::new(1, 0, 0);
    gpu.add(id, [NW, NE, SW, SE]);
    let tiles = [visible(id, [100.0, 50.0], [300.0, 250.0])];
    let image = gpu.draw((400, 300), [400.0, 300.0], &tiles);
    assert!(image.is(120, 70, NW), "nord-ouest");
    assert!(image.is(280, 70, NE), "nord-est");
    assert!(image.is(120, 230, SW), "sud-ouest");
    assert!(image.is(280, 230, SE), "sud-est");
    assert!(image.is(90, 70, BACKGROUND) && image.is(120, 260, BACKGROUND));

    // Écran dense : deux fois plus de pixels, même disposition.
    let dense = gpu.draw((800, 600), [400.0, 300.0], &tiles);
    assert!(dense.is(240, 140, NW) && dense.is(180, 140, BACKGROUND));
}

#[test]
fn neighbouring_tiles_leave_no_gap() {
    let Some(mut gpu) = Gpu::new() else { return };
    let (left, right) = (TileId::new(1, 0, 0), TileId::new(1, 1, 0));
    gpu.add(left, [NW; 4]);
    gpu.add(right, [NW; 4]);
    // Bord commun entre deux pixels, comme pendant un zoom.
    for edge in [100.0, 100.3, 100.5, 100.77] {
        let tiles = [
            visible(left, [0.0, 0.0], [edge, 100.0]),
            visible(right, [edge, 0.0], [200.0, 100.0]),
        ];
        let image = gpu.draw((200, 100), [200.0, 100.0], &tiles);
        assert!((0..200).all(|x| image.is(x, 50, NW)), "bord à {edge}");
    }
}

#[test]
fn a_missing_tile_shows_the_enlarged_parent() {
    let Some(mut gpu) = Gpu::new() else { return };
    let parent = TileId::new(4, 8, 5);
    gpu.add(parent, [NW, NE, SW, SE]);
    let missing = parent.children()[1];
    let tiles = [visible(missing, [0.0, 0.0], [200.0, 200.0])];
    let image = gpu.draw((200, 200), [200.0, 200.0], &tiles);
    assert!(image.is(100, 100, NE));
}
