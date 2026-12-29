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
    // Contour des points.
    ring: vec4<f32>,
    // Épaisseur d'un trait ou diamètre d'un point.
    size: f32,
    ring_size: f32,
    // Part de la couleur propre à l'entité, dans les couches qui en ont.
    own: f32,
}

@group(0) @binding(0) var<uniform> view: View;
@group(1) @binding(0) var<uniform> paint: Paint;
// Sommets de plusieurs maillages, et traits : les numéros de leurs deux bouts, sur 16 bits chacun,
// comptés depuis le premier sommet de leur maillage.
@group(2) @binding(0) var<storage, read> corners: array<vec2<u32>>;
@group(2) @binding(1) var<storage, read> strokes: array<u32>;
// Rang d'une entité par sommet : celle des formes dont il est le premier.
@group(2) @binding(2) var<storage, read> owners: array<u32>;
// Couches où chaque entité a sa couleur : numéro de couleur de chaque entité, puis les couleurs.
@group(3) @binding(0) var<storage, read> classes: array<u32>;
@group(3) @binding(1) var<storage, read> colors: array<vec4<f32>>;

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

// Couleur d'une entité. Le rang d'un sommet qui n'est le premier d'aucune forme n'a pas de sens, et
// ce qu'il donne ne sert à rien.
fn own_color(feature: u32) -> vec4<f32> {
    let rank = classes[min(feature, arrayLength(&classes) - 1u)];
    return vec4<f32>(mix(paint.color.rgb, colors[rank].rgb, paint.own), paint.color.a);
}

@vertex
fn vs_fill(@location(0) position: vec2<u32>) -> @builtin(position) vec4<f32> {
    return to_screen(position);
}

@fragment
fn fs_fill() -> @location(0) vec4<f32> {
    return paint.color;
}

struct Surface {
    @builtin(position) position: vec4<f32>,
    // `flat` : la couleur du premier sommet vaut pour tout le triangle.
    @location(0) @interpolate(flat) color: vec4<f32>,
}

@vertex
fn vs_own_fill(@location(0) position: vec2<u32>, @location(1) owner: u32) -> Surface {
    return Surface(to_screen(position), own_color(owner));
}

@fragment
fn fs_own_fill(in: Surface) -> @location(0) vec4<f32> {
    return in.color;
}

struct Stroke {
    @builtin(position) position: vec4<f32>,
    // Le long du trait et en travers, en pixels logiques.
    @location(0) offset: vec2<f32>,
    @location(1) @interpolate(flat) length: f32,
    @location(2) @interpolate(flat) color: vec4<f32>,
}

// Un triangle par trait, deux fois plus rapide à dessiner qu'un rectangle. Il contient celui du
// trait, assez large pour des bouts ronds : ils font aussi les angles.
fn stroke(index: u32, first: u32) -> Stroke {
    let ends = strokes[index / 3u];
    let corner = index % 3u;
    var out: Stroke;
    out.position = NOWHERE;
    var a = to_screen(corners[first + (ends & 0xffffu)]);
    var b = to_screen(corners[first + (ends >> 16u)]);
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

    let reach = paint.size / 2.0 + view.pixel;
    // Deux fois le rectangle dans chaque sens, depuis l'un de ses coins.
    out.offset = vec2<f32>(
        select(-reach, 2.0 * out.length + 3.0 * reach, corner == 1u),
        select(-reach, 3.0 * reach, corner == 2u),
    );
    let normal = vec2<f32>(-direction.y, direction.x);
    let place = origin + direction * out.offset.x + normal * out.offset.y;
    out.position = vec4<f32>(place / view.half_size, 0.5, 1.0);
    return out;
}

@vertex
fn vs_line(
    @builtin(vertex_index) index: u32,
    // Premier sommet du maillage.
    @builtin(instance_index) first: u32,
) -> Stroke {
    var out = stroke(index, first);
    out.color = paint.color;
    return out;
}

@vertex
fn vs_own_line(
    @builtin(vertex_index) index: u32,
    @builtin(instance_index) first: u32,
) -> Stroke {
    var out = stroke(index, first);
    out.color = own_color(owners[first + (strokes[index / 3u] & 0xffffu)]);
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
    return vec4<f32>(in.color.rgb, in.color.a * coverage(distance));
}

struct Disc {
    @builtin(position) position: vec4<f32>,
    @location(0) offset: vec2<f32>,
    @location(1) @interpolate(flat) color: vec4<f32>,
}

fn disc(corner: u32, center: vec2<u32>) -> Disc {
    var out: Disc;
    out.position = NOWHERE;
    let p = to_screen(center);
    if p.w < NEAR {
        return out;
    }
    let reach = paint.size / 2.0 + paint.ring_size + view.pixel;
    out.offset = vec2<f32>(
        select(-reach, reach, (corner & 1u) == 1u),
        select(-reach, reach, corner > 1u),
    );
    out.position = vec4<f32>(p.xy / p.w + out.offset / view.half_size, 0.5, 1.0);
    return out;
}

@vertex
fn vs_point(@builtin(vertex_index) corner: u32, @location(0) center: vec2<u32>) -> Disc {
    var out = disc(corner, center);
    out.color = paint.color;
    return out;
}

@vertex
fn vs_own_point(
    @builtin(vertex_index) corner: u32,
    @location(0) center: vec2<u32>,
    @location(1) owner: u32,
) -> Disc {
    var out = disc(corner, center);
    out.color = own_color(owner);
    return out;
}

@fragment
fn fs_point(in: Disc) -> @location(0) vec4<f32> {
    let distance = length(in.offset) - paint.size / 2.0;
    let color = mix(paint.ring, in.color, coverage(distance));
    return vec4<f32>(color.rgb, color.a * coverage(distance - paint.ring_size));
}
