//! Rendu dans une image en mémoire, puis lecture de pixels choisis.
//! Sans carte graphique ni rendu logiciel disponible, le test est sauté (message affiché).

use gisele_render::{BACKGROUND, DEMO_COLORS, Scene, render_to_image, srgb_to_linear};

fn gpu() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).ok()?;
    pollster::block_on(adapter.request_device(&Default::default())).ok()
}

fn pixel(image: &[u8], width: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * width + x) * 4) as usize;
    [image[i], image[i + 1], image[i + 2]]
}

fn close(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 2)
}

#[test]
fn draws_the_triangle_over_the_background() {
    let Some((device, queue)) = gpu() else {
        eprintln!("Aucun adaptateur graphique : test sauté.");
        return;
    };
    let (w, h) = (64, 64);
    for color in DEMO_COLORS {
        let scene = Scene {
            triangle: srgb_to_linear(color),
            ..Scene::default()
        };
        let image = render_to_image(&device, &queue, w, h, &scene);
        assert_eq!(image.len(), (w * h * 4) as usize);
        assert!(close(pixel(&image, w, 32, 32), color), "centre : triangle");
        assert!(close(pixel(&image, w, 1, 1), BACKGROUND), "coin : fond");
    }
}

#[test]
fn srgb_conversion_keeps_black_and_white() {
    assert_eq!(srgb_to_linear([0, 0, 0]), [0.0, 0.0, 0.0]);
    assert_eq!(srgb_to_linear([255, 255, 255]), [1.0, 1.0, 1.0]);
}
