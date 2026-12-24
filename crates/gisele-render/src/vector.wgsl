// Couches vecteur : surfaces, traits d'épaisseur constante à l'écran, et points.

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
}

struct Paint {
    color: vec4<f32>,
    // Liseré des points.
    ring: vec4<f32>,
    // Épaisseur d'un trait ou diamètre d'un point.
    size: f32,
    ring_size: f32,
}

@group(0) @binding(0) var<uniform> view: View;
@group(1) @binding(0) var<uniform> paint: Paint;

// En dessous, un point est derrière l'observateur ou tout contre lui.
const NEAR: f32 = 0.05;
// Hors de l'écran : la carte graphique abandonne la forme.
const NOWHERE: vec4<f32> = vec4<f32>(0.0, 0.0, 2.0, 1.0);

// Soustraire des entiers est exact : la précision reste bonne à fort zoom, partout sur Terre.
fn to_screen(p: vec2<u32>) -> vec4<f32> {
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
    return view.matrix * vec4<f32>(x, south * view.unit, 0.0, 1.0);
}

@vertex
fn vs_fill(@location(0) position: vec2<u32>) -> @builtin(position) vec4<f32> {
    return to_screen(position);
}

@fragment
fn fs_fill() -> @location(0) vec4<f32> {
    return paint.color;
}

struct Stroke {
    @builtin(position) position: vec4<f32>,
    // Le long du trait et en travers, en pixels logiques.
    @location(0) offset: vec2<f32>,
    @location(1) @interpolate(flat) length: f32,
}

// Un rectangle par segment, assez large pour des bouts ronds : ils font aussi les angles.
@vertex
fn vs_line(
    @builtin(vertex_index) index: u32,
    @location(0) start: vec2<u32>,
    @location(1) end: vec2<u32>,
) -> Stroke {
    var out: Stroke;
    out.position = NOWHERE;
    var a = to_screen(start);
    var b = to_screen(end);
    if a.w < NEAR && b.w < NEAR {
        return out;
    }
    // En 3D, on coupe ce qui passe derrière l'observateur.
    if a.w < NEAR {
        a = mix(a, b, (NEAR - a.w) / (b.w - a.w));
    } else if b.w < NEAR {
        b = mix(b, a, (NEAR - b.w) / (a.w - b.w));
    }
    let origin = a.xy / a.w * view.half_size;
    let along = b.xy / b.w * view.half_size - origin;
    out.length = length(along);
    var direction = vec2<f32>(1.0, 0.0);
    if out.length > 0.0001 {
        direction = along / out.length;
    }

    var corners = array<u32, 6>(0u, 1u, 2u, 2u, 1u, 3u);
    let corner = corners[index];
    let reach = paint.size / 2.0 + view.pixel;
    out.offset = vec2<f32>(
        select(-reach, out.length + reach, (corner & 1u) == 1u),
        select(-reach, reach, corner > 1u),
    );
    let normal = vec2<f32>(-direction.y, direction.x);
    let place = origin + direction * out.offset.x + normal * out.offset.y;
    out.position = vec4<f32>(place / view.half_size, 0.5, 1.0);
    return out;
}

// Part du pixel couverte par une forme dont le bord est à `distance` : bords lisses.
fn coverage(distance: f32) -> f32 {
    return clamp(0.5 - distance / view.pixel, 0.0, 1.0);
}

@fragment
fn fs_line(in: Stroke) -> @location(0) vec4<f32> {
    let nearest = clamp(in.offset.x, 0.0, in.length);
    let distance = length(in.offset - vec2<f32>(nearest, 0.0)) - paint.size / 2.0;
    return vec4<f32>(paint.color.rgb, paint.color.a * coverage(distance));
}

struct Disc {
    @builtin(position) position: vec4<f32>,
    @location(0) offset: vec2<f32>,
}

@vertex
fn vs_point(@builtin(vertex_index) index: u32, @location(0) center: vec2<u32>) -> Disc {
    var out: Disc;
    out.position = NOWHERE;
    let p = to_screen(center);
    if p.w < NEAR {
        return out;
    }
    var corners = array<u32, 6>(0u, 1u, 2u, 2u, 1u, 3u);
    let corner = corners[index];
    let reach = paint.size / 2.0 + paint.ring_size + view.pixel;
    out.offset = vec2<f32>(
        select(-reach, reach, (corner & 1u) == 1u),
        select(-reach, reach, corner > 1u),
    );
    out.position = vec4<f32>(p.xy / p.w + out.offset / view.half_size, 0.5, 1.0);
    return out;
}

@fragment
fn fs_point(in: Disc) -> @location(0) vec4<f32> {
    let distance = length(in.offset) - paint.size / 2.0;
    let color = mix(paint.ring, paint.color, coverage(distance));
    return vec4<f32>(color.rgb, color.a * coverage(distance - paint.ring_size));
}
