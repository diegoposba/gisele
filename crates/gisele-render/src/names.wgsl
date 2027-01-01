// Étiquettes : un rectangle par lettre, rempli d'après la distance à son contour.

struct Sheet {
    // Positions locales (voir la caméra) vers l'écran.
    matrix: mat4x4<f32>,
    // Centre de la vue, sur 32 bits par axe.
    center: vec2<u32>,
    // Moitié de l'écran, en pixels logiques.
    half_size: vec2<f32>,
    // Pixels logiques par unité entière, puis pour tout le carré que couvrent ces entiers.
    unit: f32,
    world_size: f32,
    // Pixels de l'écran par pixel logique.
    scale: f32,
    // Temps depuis le dernier choix d'étiquettes, compté en durées de fondu.
    now: f32,
    // Côté de l'image des lettres.
    side: f32,
    // Distance au contour que retient cette image, par rapport à la taille du texte.
    reach: f32,
}

// Épaisseur ajoutée aux textes sombres, en pixels.
const BOLDER: f32 = 0.12;

@group(0) @binding(0) var<uniform> sheet: Sheet;
@group(0) @binding(1) var letters: texture_2d<f32>;
@group(0) @binding(2) var smooth_sampler: sampler;

struct Letter {
    // Lieu que nomme le texte, et copie du monde où il se trouve.
    @location(0) at: vec2<u32>,
    @location(1) copy: i32,
    // Début du fondu, puis son sens : 1 pour paraître, -1 pour disparaître.
    @location(2) fade: vec2<f32>,
    // Coin haut gauche depuis `stance`, puis taille, en pixels logiques.
    @location(3) frame: vec4<f32>,
    // Les mêmes dans l'image des lettres.
    @location(4) image: vec4<u32>,
    @location(5) color: vec4<f32>,
    @location(6) halo: vec4<f32>,
    // Taille du texte et épaisseur de son contour, en pixels logiques.
    @location(7) size: vec2<f32>,
    // Ce autour de quoi elle tourne, depuis son lieu, puis le cosinus et le sinus de son angle.
    @location(8) stance: vec4<f32>,
}

struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) color: vec4<f32>,
    // Pixels de l'écran que représente toute l'étendue des distances, puis ceux du contour.
    @location(2) @interpolate(flat) widths: vec2<f32>,
}

fn to_linear(color: vec3<f32>) -> vec3<f32> {
    let low = color / 12.92;
    let high = pow((color + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, color <= vec3<f32>(0.04045));
}

// Le même calcul que `to_ground` dans view.wgsl, chaque lettre ayant sa copie du monde.
fn to_ground(p: vec2<u32>, copy: i32) -> vec2<f32> {
    let east = p.x - sheet.center.x;
    let turns = copy - select(1, 0, p.x >= sheet.center.x);
    var x = f32(east) * sheet.unit + f32(turns) * sheet.world_size;
    if turns < 0 && east != 0u {
        x = -f32(sheet.center.x - p.x) * sheet.unit + f32(turns + 1) * sheet.world_size;
    }
    let south = select(
        -f32(sheet.center.y - p.y),
        f32(p.y - sheet.center.y),
        p.y >= sheet.center.y,
    );
    return vec2<f32>(x, south * sheet.unit);
}

fn corner(letter: Letter, index: u32, color: vec4<f32>, halo: f32) -> Corner {
    let part = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    let age = clamp(sheet.now - letter.fade.x, 0.0, 1.0);
    let strength = select(1.0 - age, age, letter.fade.y > 0.0);
    let ground = to_ground(letter.at, letter.copy);
    let place = sheet.matrix * vec4<f32>(ground, 0.0, 1.0);
    var out: Corner;
    // Derrière l'observateur, ou effacé : hors de l'écran.
    out.position = vec4<f32>(2.0, 2.0, 0.0, 1.0);
    if place.w > 0.05 && strength > 0.0 {
        let flat = letter.frame.xy + part * letter.frame.zw;
        let turn = letter.stance.zw;
        let turned = vec2<f32>(flat.x * turn.x - flat.y * turn.y, flat.x * turn.y + flat.y * turn.x);
        let offset = letter.stance.xy + turned;
        let shift = vec2<f32>(offset.x, -offset.y) / sheet.half_size;
        out.position = vec4<f32>(place.xy / place.w + shift, 0.0, 1.0);
    }
    out.uv = (vec2<f32>(letter.image.xy) + part * vec2<f32>(letter.image.zw)) / sheet.side;
    out.color = vec4<f32>(to_linear(color.rgb), strength);
    out.widths = vec2<f32>(2.0 * sheet.reach * letter.size.x, halo) * sheet.scale;
    return out;
}

@vertex
fn vs_halo(letter: Letter, @builtin(vertex_index) index: u32) -> Corner {
    return corner(letter, index, letter.halo, letter.size.y);
}

@vertex
fn vs_text(letter: Letter, @builtin(vertex_index) index: u32) -> Corner {
    // Un texte sombre sur un fond clair paraît plus maigre qu'il n'est.
    let brightness = vec3<f32>(0.3, 0.6, 0.1);
    let darker = dot(letter.color.rgb - letter.halo.rgb, brightness) < 0.0;
    return corner(letter, index, letter.color, select(0.0, BOLDER, darker));
}

@fragment
fn fs_main(in: Corner) -> @location(0) vec4<f32> {
    let near = textureSampleLevel(letters, smooth_sampler, in.uv, 0.0).r;
    let inside = (near - 0.5) * in.widths.x + in.widths.y;
    return vec4<f32>(in.color.rgb, in.color.a * clamp(inside + 0.5, 0.0, 1.0));
}
