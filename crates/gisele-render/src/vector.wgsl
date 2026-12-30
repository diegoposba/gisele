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
    // Rang d'une hachure à un endroit de l'écran : le premier produit divisé par le second.
    hatch_across: vec3<f32>,
    hatch_depth: vec3<f32>,
}

struct Paint {
    color: vec4<f32>,
    // Contour des points.
    ring: vec4<f32>,
    // Épaisseur d'un trait ou diamètre d'un point.
    size: f32,
    ring_size: f32,
    // Part de la couleur de l'entité dans son contour, quand chacune a la sienne.
    faded: f32,
}

@group(0) @binding(0) var<uniform> view: View;
@group(1) @binding(0) var<uniform> paint: Paint;
// Sommets de plusieurs maillages, et traits : les numéros de leurs deux bouts, sur 16 bits chacun,
// comptés depuis le premier sommet de leur maillage.
@group(2) @binding(0) var<storage, read> corners: array<vec2<u32>>;
@group(2) @binding(1) var<storage, read> strokes: array<u32>;
// Rangs des entités à gauche et à droite de chaque trait.
@group(2) @binding(2) var<storage, read> sides: array<vec2<u32>>;
// Couches où chaque entité a ses couleurs : numéro de teinte de chaque entité, puis les teintes.
@group(3) @binding(0) var<storage, read> classes: array<u32>;
@group(3) @binding(1) var<storage, read> tints: array<Tint>;
// Épaisseur de chaque entité, si elle dépend d'une valeur : voir `own_size`.
@group(3) @binding(2) var<storage, read> shares: array<f32>;

struct Tint {
    // Couleur, puis 1 si des hachures sont posées dessus.
    fill: vec4<f32>,
    outline: vec4<f32>,
}

// En dessous, un point est derrière l'observateur ou tout contre lui.
const NEAR: f32 = 0.05;
// Hors de l'écran : la carte graphique abandonne la forme.
const NOWHERE: vec4<f32> = vec4<f32>(0.0, 0.0, 2.0, 1.0);
// Part de la surface que couvrent les hachures.
const HATCHED: f32 = 0.22;
// Ajouté au rang d'une teinte, il marque l'entité : des hachures sur son cercle, ou un filet au
// milieu de sa ligne. Le même que dans vector.rs.
const MARKED: u32 = 0x80000000u;
// Écart entre deux hachures d'un cercle, puis leur épaisseur, en pixels.
const STRIPES: vec2<f32> = vec2<f32>(6.0, 1.5);
// Couleur d'une marque : foncée sur une couleur claire, et l'inverse. Les mêmes que dans color.ts.
const DARK_INK: vec3<f32> = vec3<f32>(0.0273, 0.0110, 0.0065);
const LIGHT_INK: vec3<f32> = vec3<f32>(0.9734, 0.9473, 0.8714);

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

// Teinte d'une entité. Le rang d'un sommet qui n'est le premier d'aucune forme n'a pas de sens, et
// ce qu'il donne ne sert à rien.
fn own_tint(feature: u32) -> Tint {
    return tints[classes[min(feature, arrayLength(&classes) - 1u)] & ~MARKED];
}

fn is_marked(feature: u32) -> bool {
    return classes[min(feature, arrayLength(&classes) - 1u)] >= MARKED;
}

// Celle des deux encres qui se voit le mieux sur cette couleur.
fn ink(color: vec3<f32>) -> vec3<f32> {
    let light = dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
    return select(LIGHT_INK, DARK_INK, light > 0.2);
}

fn own_color(feature: u32) -> vec4<f32> {
    return vec4<f32>(own_tint(feature).fill.rgb, paint.color.a);
}

fn own_outline(feature: u32) -> vec4<f32> {
    let tint = own_tint(feature);
    return mix(tint.outline, tint.fill, paint.faded);
}

// Taille en pixels : une part de la plus grande, ou une taille fixe si le nombre est négatif.
fn own_size(share: f32) -> f32 {
    return select(share * paint.size, -share, share < 0.0);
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
    // Couleur des hachures. Transparente : il n'y en a pas.
    @location(1) @interpolate(flat) lines: vec4<f32>,
}

@vertex
fn vs_own_fill(@location(0) position: vec2<u32>, @location(1) owner: u32) -> Surface {
    let tint = own_tint(owner);
    let lines = vec4<f32>(tint.outline.rgb, tint.fill.a);
    return Surface(to_screen(position), own_color(owner), lines);
}

// Part d'un pixel de l'écran couverte par une hachure. Elles sont tracées au sol : elles suivent la
// carte, tournent et s'inclinent avec elle.
fn hatched(pixel: vec2<f32>) -> f32 {
    let step = view.pixel / view.half_size;
    let place = vec3<f32>(pixel.x * step.x - 1.0, 1.0 - pixel.y * step.y, 1.0);
    let depth = dot(view.hatch_depth, place);
    let across = dot(view.hatch_across, place) / depth;
    // Hachures par pixel, à cet endroit.
    let slope = (view.hatch_across.xy - across * view.hatch_depth.xy) / depth;
    let dense = length(slope * step);
    let away = abs(fract(across) - 0.5) - HATCHED / 2.0;
    // Au loin, trop serrées pour se distinguer, elles deviennent un ton uni.
    return mix(clamp(0.5 - away / dense, 0.0, 1.0), HATCHED, smoothstep(0.3, 0.6, dense));
}

@fragment
fn fs_own_fill(in: Surface) -> @location(0) vec4<f32> {
    if in.lines.a == 0.0 {
        return in.color;
    }
    // Moins transparentes que le fond : elles doivent rester visibles.
    let share = hatched(in.position.xy) * min(2.0 * in.color.a, 1.0);
    let alpha = mix(in.color.a, 1.0, share);
    return vec4<f32>(mix(in.color.rgb * in.color.a, in.lines.rgb, share) / alpha, alpha);
}

struct Stroke {
    @builtin(position) position: vec4<f32>,
    // Le long du trait et en travers, en pixels logiques.
    @location(0) offset: vec2<f32>,
    @location(1) @interpolate(flat) length: f32,
    @location(4) @interpolate(flat) size: f32,
    @location(2) @interpolate(flat) color: vec4<f32>,
    // À droite du trait, si la couleur change d'un côté à l'autre.
    @location(3) @interpolate(flat) right: vec4<f32>,
}

// Un triangle par trait, deux fois plus rapide à dessiner qu'un rectangle. Il contient celui du
// trait, assez large pour des bouts ronds : ils font aussi les angles.
fn stroke(index: u32, first: u32, size: f32) -> Stroke {
    let ends = strokes[index / 3u];
    let corner = index % 3u;
    var out: Stroke;
    out.position = NOWHERE;
    out.size = size;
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

    let reach = size / 2.0 + view.pixel;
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
    var out = stroke(index, first, paint.size);
    out.color = paint.color;
    return out;
}

@vertex
fn vs_own_line(
    @builtin(vertex_index) index: u32,
    @builtin(instance_index) first: u32,
) -> Stroke {
    var out = stroke(index, first, paint.size);
    out.color = own_color(sides[index / 3u].x);
    return out;
}

// Un trait plus fin qu'un pixel est dessiné large d'un pixel, mais plus transparent.
@vertex
fn vs_sized_line(
    @builtin(vertex_index) index: u32,
    @builtin(instance_index) first: u32,
) -> Stroke {
    let owner = sides[index / 3u].x;
    let size = own_size(shares[min(owner, arrayLength(&shares) - 1u)]);
    let drawn = max(size, view.pixel);
    var out = stroke(index, first, drawn);
    out.color = own_color(owner);
    out.color.a *= size / drawn;
    if size == 0.0 {
        out.position = NOWHERE;
    }
    return out;
}

// Filet au milieu d'une ligne marquée, posé sur elle : à la différence de hachures, il suit ses
// virages.
@vertex
fn vs_sized_core(
    @builtin(vertex_index) index: u32,
    @builtin(instance_index) first: u32,
) -> Stroke {
    let owner = sides[index / 3u].x;
    let whole = own_size(shares[min(owner, arrayLength(&shares) - 1u)]);
    let size = min(whole / 3.0, clamp(whole / 4.0, 1.0, 3.0));
    let drawn = max(size, view.pixel);
    var out = stroke(index, first, drawn);
    out.color = vec4<f32>(ink(own_tint(owner).fill.rgb), paint.color.a * size / drawn);
    if size <= 0.0 || !is_marked(owner) {
        out.position = NOWHERE;
    }
    return out;
}

// Contour d'un polygone : de chaque côté, celui de l'entité qui s'y trouve.
@vertex
fn vs_own_outline(
    @builtin(vertex_index) index: u32,
    @builtin(instance_index) first: u32,
) -> Stroke {
    var out = stroke(index, first, paint.size);
    out.color = own_outline(sides[index / 3u].x);
    out.right = own_outline(sides[index / 3u].y);
    return out;
}

// Part du pixel couverte par une forme dont le bord est à `distance` : bords lisses.
fn coverage(distance: f32) -> f32 {
    return clamp(0.5 - distance / view.pixel, 0.0, 1.0);
}

// Distance au bord d'un trait à bouts ronds.
fn to_edge(in: Stroke) -> f32 {
    let nearest = clamp(in.offset.x, 0.0, in.length);
    return length(in.offset - vec2<f32>(nearest, 0.0)) - in.size / 2.0;
}

@fragment
fn fs_line(in: Stroke) -> @location(0) vec4<f32> {
    return vec4<f32>(in.color.rgb, in.color.a * coverage(to_edge(in)));
}

fn side_color(in: Stroke) -> vec3<f32> {
    return mix(in.color.rgb, in.right.rgb, coverage(in.offset.y));
}

@fragment
fn fs_outline(in: Stroke) -> @location(0) vec4<f32> {
    return vec4<f32>(side_color(in), coverage(to_edge(in)));
}

// Le même sans ses bouts, dessiné ensuite : au coin d'un polygone, le bout rond d'un côté déborde
// sur la moitié de l'autre qui revient au voisin. Un pixel plus étroit, pour laisser les bords
// lisses.
@fragment
fn fs_outline_body(in: Stroke) -> @location(0) vec4<f32> {
    let across = abs(in.offset.y) - in.size / 2.0 + view.pixel;
    let ends = max(-in.offset.x, in.offset.x - in.length);
    return vec4<f32>(side_color(in), coverage(max(across, ends)));
}

struct Disc {
    @builtin(position) position: vec4<f32>,
    @location(0) offset: vec2<f32>,
    @location(1) @interpolate(flat) color: vec4<f32>,
    @location(2) @interpolate(flat) ring: vec4<f32>,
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
    out.ring = paint.ring;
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
    out.ring = out.color;
    // Sans épaisseur, le contour teinterait quand même le bord lissé du point.
    if paint.ring_size > 0.0 {
        out.ring = own_tint(owner).outline;
    }
    return out;
}

@fragment
fn fs_point(in: Disc) -> @location(0) vec4<f32> {
    let distance = length(in.offset) - paint.size / 2.0;
    let color = mix(in.ring, in.color, coverage(distance));
    return vec4<f32>(color.rgb, color.a * coverage(distance - paint.ring_size));
}

struct Circle {
    @builtin(position) position: vec4<f32>,
    @location(0) offset: vec2<f32>,
    // Rayon, puis épaisseur du contour.
    @location(1) @interpolate(flat) radius: vec2<f32>,
    @location(2) @interpolate(flat) color: vec4<f32>,
    @location(3) @interpolate(flat) ring: vec3<f32>,
    // Couleur de ses hachures, puis leur épaisseur : zéro s'il n'en a pas.
    @location(4) @interpolate(flat) stripes: vec4<f32>,
}

// Cercle dont la surface suit une valeur. Son contour est compris dedans : il ne le grossit pas.
@vertex
fn vs_circle(
    @builtin(vertex_index) corner: u32,
    @location(0) center: vec2<u32>,
    @location(1) share: f32,
    @location(2) owner: u32,
) -> Circle {
    var out: Circle;
    out.position = NOWHERE;
    let p = to_screen(center);
    if p.w < NEAR {
        return out;
    }
    let radius = own_size(share) / 2.0;
    out.color = own_color(owner);
    out.ring = own_tint(owner).outline.rgb;
    // Plus petit qu'un pixel : il en occupe un, d'autant plus transparent que sa surface est petite.
    let drawn = max(radius, view.pixel / 2.0);
    out.color.a *= (radius / drawn) * (radius / drawn);
    // Un petit cercle reste d'abord de sa couleur.
    out.radius = vec2<f32>(drawn, min(paint.ring_size, drawn / 3.0));
    if is_marked(owner) {
        out.stripes = vec4<f32>(ink(out.color.rgb), min(STRIPES.y, drawn / 3.0));
    }
    let reach = drawn + view.pixel;
    out.offset = vec2<f32>(
        select(-reach, reach, (corner & 1u) == 1u),
        select(-reach, reach, corner > 1u),
    );
    let place = p.xy / p.w;
    // Hors de l'écran : inutile d'aller plus loin.
    if any(abs(place) > 1.0 + reach / view.half_size) {
        return out;
    }
    out.position = vec4<f32>(place + out.offset / view.half_size, 0.5, 1.0);
    return out;
}

@fragment
fn fs_circle(in: Circle) -> @location(0) vec4<f32> {
    let distance = length(in.offset) - in.radius.x;
    var color = in.color.rgb;
    if in.stripes.a > 0.0 {
        // De biais, comme celles des polygones. L'une passe par le centre : un petit cercle en a une.
        let across = (in.offset.x - in.offset.y) / sqrt(2.0) / STRIPES.x;
        let away = abs(across - round(across)) * STRIPES.x;
        color = mix(color, in.stripes.rgb, coverage(away - in.stripes.a / 2.0));
    }
    if in.radius.y > 0.0 {
        color = mix(in.ring, color, coverage(distance + in.radius.y));
    }
    return vec4<f32>(color, in.color.a * coverage(distance));
}
