// Triangle de démonstration (M0.2), défini en pixels autour du centre de l'image :
// sa forme ne dépend pas des proportions de la fenêtre.

struct Uniforms {
    color: vec4<f32>,
    // Taille de l'image en pixels physiques (les deux dernières valeurs sont du remplissage).
    viewport: vec4<f32>,
}

@group(0) @binding(0) var<uniform> uniforms: Uniforms;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    // Pixels, origine au centre, y vers le haut.
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(0.0, 150.0),
        vec2<f32>(-160.0, -120.0),
        vec2<f32>(160.0, -120.0),
    );
    // Pixels vers coordonnées normalisées (-1 à 1 sur toute la largeur et toute la hauteur).
    let ndc = positions[index] * 2.0 / uniforms.viewport.xy;
    return vec4<f32>(ndc, 0.0, 1.0);
}

@fragment
fn fs_main() -> @location(0) vec4<f32> {
    return uniforms.color;
}
