// Pose sur la carte une couche dessinée à part, avec son opacité.

@group(0) @binding(0) var layer: texture_2d<f32>;

struct Veil {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) opacity: f32,
}

// Un seul triangle, qui déborde de l'écran. Le numéro de l'instance est l'opacité, en pour cent.
@vertex
fn vs_veil(
    @builtin(vertex_index) index: u32,
    @builtin(instance_index) percent: u32,
) -> Veil {
    let corner = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    var out: Veil;
    out.position = vec4<f32>(corner * 4.0 - 1.0, 0.0, 1.0);
    out.opacity = f32(percent) / 100.0;
    return out;
}

@fragment
fn fs_veil(in: Veil) -> @location(0) vec4<f32> {
    return textureLoad(layer, vec2<i32>(in.position.xy), 0) * in.opacity;
}
