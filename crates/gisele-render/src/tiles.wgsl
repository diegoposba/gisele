// Tuiles raster : un rectangle texturé par tuile, placé en pixels logiques depuis le coin supérieur gauche.

struct View {
    // Taille de l'écran en pixels logiques (les deux dernières valeurs sont du remplissage).
    size: vec4<f32>,
}

@group(0) @binding(0) var<uniform> view: View;
@group(1) @binding(0) var tile: texture_2d<f32>;
@group(1) @binding(1) var tile_sampler: sampler;

struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

// `rect` et `uv` : coin supérieur gauche (xy) et coin inférieur droit (zw).
@vertex
fn vs_main(
    @builtin(vertex_index) index: u32,
    @location(0) rect: vec4<f32>,
    @location(1) uv: vec4<f32>,
) -> Corner {
    // Bande de deux triangles : (0,0) (1,0) (0,1) (1,1).
    let right = (index & 1u) == 1u;
    let bottom = (index & 2u) == 2u;
    // On choisit les bords au lieu de les recalculer : deux tuiles voisines se touchent exactement.
    let pixel = vec2<f32>(select(rect.x, rect.z, right), select(rect.y, rect.w, bottom));
    let ndc = pixel / view.size.xy * 2.0 - 1.0;

    var out: Corner;
    out.position = vec4<f32>(ndc.x, -ndc.y, 0.0, 1.0);
    out.uv = vec2<f32>(select(uv.x, uv.z, right), select(uv.y, uv.w, bottom));
    return out;
}

@fragment
fn fs_main(in: Corner) -> @location(0) vec4<f32> {
    return textureSample(tile, tile_sampler, in.uv);
}
