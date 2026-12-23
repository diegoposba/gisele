// Volumes : un bloc droit par instance, cinq faces (le dessous ne se voit jamais).

struct View {
    // Positions locales (x est, y sud, hauteur, en pixels logiques) vers l'écran.
    matrix: mat4x4<f32>,
}

@group(0) @binding(0) var<uniform> view: View;

struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) color: vec3<f32>,
}

// `rect` : coin nord-ouest (xy) et coin sud-est (zw). `shape` : couleur (rgb) et hauteur (a).
@vertex
fn vs_main(
    @builtin(vertex_index) index: u32,
    @location(0) rect: vec4<f32>,
    @location(1) shape: vec4<f32>,
) -> Corner {
    var corners = array<u32, 6>(0u, 1u, 2u, 2u, 1u, 3u);
    let corner = corners[index % 6u];
    let a = f32(corner & 1u);
    let b = f32(corner >> 1u);

    // Position dans le cube unité, et lumière fixe : chaque face a son éclairement.
    var p = vec3<f32>(a, b, 1.0);
    var light = 1.0;
    switch index / 6u {
        case 1u: { p = vec3<f32>(a, 0.0, b); light = 0.45; }
        case 2u: { p = vec3<f32>(1.0, a, b); light = 0.55; }
        case 3u: { p = vec3<f32>(a, 1.0, b); light = 0.75; }
        case 4u: { p = vec3<f32>(0.0, a, b); light = 0.65; }
        default: {}
    }

    var out: Corner;
    let ground = mix(rect.xy, rect.zw, p.xy);
    out.position = view.matrix * vec4<f32>(ground, p.z * shape.a, 1.0);
    out.color = shape.rgb * light;
    return out;
}

@fragment
fn fs_main(in: Corner) -> @location(0) vec4<f32> {
    return vec4<f32>(in.color, 1.0);
}
