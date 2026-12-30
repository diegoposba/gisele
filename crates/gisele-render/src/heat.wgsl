// Densité des points d'une couche : les taches s'ajoutent dans une image à part, plus petite que
// l'écran, puis elle est posée sur la carte avec ses couleurs. Suit view.wgsl.

struct Heat {
    // De la plus faible à la plus forte.
    ramp: array<vec4<f32>, 65>,
    // Direction de l'observateur, au sol.
    toward: vec2<f32>,
    // Rang de la dernière couleur.
    last: f32,
    // Rayon d'une tache, en pixels logiques du sol.
    radius: f32,
    // Ce que vaut un point, 1 donnant la couleur la plus forte.
    gain: f32,
    // Taille d'un pixel de l'image à part, en pixels logiques.
    texel: f32,
    // Hauteur à l'écran d'un carré du sol, au centre de la vue : 1 à plat.
    flatness: f32,
    // Rayon en mètres : 1 en EPSG:3857, 2 en EPSG:4326. Sinon, il est le même partout.
    metric: u32,
}

@group(1) @binding(0) var<uniform> heat: Heat;
@group(2) @binding(0) var sheet: texture_2d<f32>;
@group(2) @binding(1) var smoothed: sampler;

const PI: f32 = 3.14159265;
// Rayon d'une tache, au moins, en pixels de l'image à part : plus petite, elle passerait entre eux.
const SMALLEST: f32 = 1.5;
// Densité à partir de laquelle la carte ne devient plus transparente, puis ce qu'elle cache alors.
const EDGE: f32 = 0.12;
const OPAQUE: f32 = 0.9;

struct Spread {
    @builtin(position) position: vec4<f32>,
    // Place dans la tache, de -1 à 1.
    @location(0) place: vec2<f32>,
    @location(1) @interpolate(flat) weight: f32,
}

// Même formule que dans projection.rs : `stretch_at`.
fn stretch(south: u32) -> vec2<f32> {
    let angle = PI * (1.0 - 2.0 * (f32(south) / 4294967296.0));
    switch heat.metric {
        case 1u: { return vec2<f32>(cosh(angle)); }
        case 2u: { return vec2<f32>(1.0 / max(cos(angle), 0.01), 1.0); }
        default: { return vec2<f32>(1.0); }
    }
}

@vertex
fn vs_spread(
    @builtin(vertex_index) corner: u32,
    @location(0) at: vec2<u32>,
    @location(1) weight: f32,
) -> Spread {
    let ground = to_ground(at);
    let reach = heat.radius * stretch(at.y);
    let away = (view.matrix * vec4<f32>(ground, 0.0, 1.0)).w;
    var out: Spread;
    out.place = vec2<f32>(f32(corner & 1u), f32(corner >> 1u)) * 2.0 - 1.0;
    // Au loin, en 3D, une tache s'écrase : elle s'élargit, et vaut moins d'autant.
    let toward = heat.toward;
    let across = vec2<f32>(-toward.y, toward.x);
    let least = SMALLEST * heat.texel * away * vec2<f32>(away / heat.flatness, 1.0);
    let own = vec2<f32>(length(reach * toward), length(reach * across));
    let wider = max(least / own, vec2<f32>(1.0));
    out.weight = weight * heat.gain / (wider.x * wider.y);
    let offset = out.place * reach;
    let along = dot(offset, toward) * wider.x * toward + dot(offset, across) * wider.y * across;
    out.position = view.matrix * vec4<f32>(ground + along, 0.0, 1.0);
    return out;
}

// Même formule que dans density.rs : `spread`.
@fragment
fn fs_spread(in: Spread) -> @location(0) vec4<f32> {
    let left = max(1.0 - dot(in.place, in.place), 0.0);
    return vec4<f32>(left * left * in.weight, 0.0, 0.0, 1.0);
}

struct Laid {
    @builtin(position) position: vec4<f32>,
    @location(0) place: vec2<f32>,
}

// Un seul triangle, qui déborde de l'écran.
@vertex
fn vs_lay(@builtin(vertex_index) index: u32) -> Laid {
    let corner = vec2<f32>(f32(index & 1u), f32(index >> 1u)) * 2.0;
    var out: Laid;
    out.position = vec4<f32>(corner.x * 2.0 - 1.0, 1.0 - corner.y * 2.0, 0.0, 1.0);
    out.place = corner;
    return out;
}

@fragment
fn fs_lay(in: Laid) -> @location(0) vec4<f32> {
    let density = textureSampleLevel(sheet, smoothed, in.place, 0.0).r;
    let rank = clamp(density, 0.0, 1.0) * heat.last;
    let before = u32(rank);
    let after = min(before + 1u, u32(heat.last));
    let color = mix(heat.ramp[before].rgb, heat.ramp[after].rgb, fract(rank));
    return vec4<f32>(color, smoothstep(0.0, EDGE, density) * OPAQUE);
}
