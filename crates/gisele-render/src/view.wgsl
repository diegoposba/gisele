// Place des couches à l'écran, commune à vector.wgsl et à heat.wgsl.

struct View {
    // Positions locales (voir la caméra) vers l'écran.
    matrix: mat4x4<f32>,
    // Centre de la vue, sur 32 bits par axe.
    center: vec2<u32>,
    // Moitié de l'écran, en pixels logiques.
    half_size: vec2<f32>,
    // Copie du monde à dessiner : 0 pour celle du centre.
    copy: i32,
    // Pixels logiques par unité entière, puis pour tout le carré que couvrent ces entiers.
    unit: f32,
    world_size: f32,
    // Taille d'un pixel de l'écran, en pixels logiques.
    pixel: f32,
    // Rang d'une hachure à un endroit de l'écran : le premier produit divisé par le second.
    hatch_across: vec3<f32>,
    hatch_depth: vec3<f32>,
}

@group(0) @binding(0) var<uniform> view: View;

// Soustraire des entiers est exact : la précision reste bonne à fort zoom, partout sur Terre.
fn to_ground(p: vec2<u32>) -> vec2<f32> {
    let east = p.x - view.center.x;
    let turns = view.copy - select(1, 0, p.x >= view.center.x);
    var x = f32(east) * view.unit + f32(turns) * view.world_size;
    if turns < 0 && east != 0u {
        x = -f32(view.center.x - p.x) * view.unit + f32(turns + 1) * view.world_size;
    }
    let south = select(
        -f32(view.center.y - p.y),
        f32(p.y - view.center.y),
        p.y >= view.center.y,
    );
    return vec2<f32>(x, south * view.unit);
}

fn to_screen(p: vec2<u32>) -> vec4<f32> {
    return view.matrix * vec4<f32>(to_ground(p), 0.0, 1.0);
}
