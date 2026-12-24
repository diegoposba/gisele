// Tuiles raster : une ou plusieurs facettes texturées par tuile, posées au sol, en pixels logiques depuis le centre de la vue.

struct View {
    // Positions locales (x est, y sud, hauteur) vers l'écran.
    matrix: mat4x4<f32>,
}

@group(0) @binding(0) var<uniform> view: View;
@group(1) @binding(0) var tile: texture_2d<f32>;
@group(1) @binding(1) var tile_sampler: sampler;
// Teintes du fond : saturation, facteur, décalage. Voir `TileFilter`.
@group(2) @binding(0) var<uniform> tint: vec4<f32>;

struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

// `north` et `south` : coin ouest (xy) et coin est (zw) de chaque bord.
// `uv` : coin nord-ouest (xy) et coin sud-est (zw).
@vertex
fn vs_main(
    @builtin(vertex_index) index: u32,
    @location(0) north: vec4<f32>,
    @location(1) south: vec4<f32>,
    @location(2) uv: vec4<f32>,
) -> Corner {
    // Bande de deux triangles : (0,0) (1,0) (0,1) (1,1).
    let right = (index & 1u) == 1u;
    let bottom = (index & 2u) == 2u;
    // On choisit les coins au lieu de les recalculer : deux facettes voisines se touchent exactement.
    let edge = select(north, south, bottom);
    let ground = select(edge.xy, edge.zw, right);

    var out: Corner;
    out.position = view.matrix * vec4<f32>(ground, 0.0, 1.0);
    out.uv = vec2<f32>(select(uv.x, uv.z, right), select(uv.y, uv.w, bottom));
    return out;
}

// Les teintes se règlent en sRGB, comme dans les maquettes ; la carte graphique calcule en linéaire.
fn to_srgb(c: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3<f32>(0.0031308));
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

@fragment
fn fs_main(in: Corner) -> @location(0) vec4<f32> {
    let pixel = textureSample(tile, tile_sampler, in.uv);
    let color = to_srgb(pixel.rgb);
    let gray = vec3<f32>(dot(color, vec3<f32>(0.213, 0.715, 0.072)));
    let tinted = mix(gray, color, tint.x) * tint.y + tint.z;
    return vec4<f32>(to_linear(clamp(tinted, vec3<f32>(0.0), vec3<f32>(1.0))), pixel.a);
}
