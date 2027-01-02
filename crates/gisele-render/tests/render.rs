//! Rendu dans une image en mémoire, puis lecture de pixels choisis.
//! Sans carte graphique ni rendu logiciel disponible, les tests sont sautés (message affiché).

use std::f64::consts::PI;
use std::sync::Arc;
use std::time::Duration;

use gisele_core::block::LocalBlock;
use gisele_core::camera::{Camera, MAX_PITCH, Viewport, VisibleTile, unique_ids};
use gisele_core::center::{centers, seats};
use gisele_core::circles::Circles;
use gisele_core::crs::{Crs, Placer};
use gisele_core::density::Density;
use gisele_core::labels::{Anchors, Choice, Face, LabelStyle, Side};
use gisele_core::layer::VectorData;
use gisele_core::projection::{Projection, lon_lat_to_mercator, mercator_to_lon_lat};
use gisele_core::style::{LayerStyle, srgb_to_linear};
use gisele_core::tile::{TileId, TileImage, TileShapes, Tiling};
use gisele_render::{
    BACKGROUND, Chosen, Classes, DARK_BACKGROUND, DrawnImages, DrawnLayer, FAMILY, Heat,
    LayerLabels, LayerMesh, MARKED, Namer, Renderer, Request, Scene, Shapes, Sizes, Span, Symbols,
    TileFilter, Tiles, Tint, Wording, render_to_image,
};

/// Numéro du fond de carte.
const BASE: u32 = 0;
const NW: [u8; 3] = [200, 40, 40];
const NE: [u8; 3] = [40, 160, 60];
const SW: [u8; 3] = [50, 70, 190];
const SE: [u8; 3] = [230, 200, 60];

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
    background: [u8; 3],
    filter: TileFilter,
    layers: Vec<DrawnLayer>,
    chosen: Option<Chosen>,
}

impl Gpu {
    fn new() -> Option<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).ok();
        let Some(adapter) = adapter else {
            eprintln!("Aucun adaptateur graphique : test sauté.");
            return None;
        };
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let renderer = Renderer::new(&device, &queue, wgpu::TextureFormat::Rgba8UnormSrgb);
        Some(Self {
            device,
            queue,
            renderer,
            background: BACKGROUND,
            filter: TileFilter::None,
            layers: Vec::new(),
            chosen: None,
        })
    }

    /// Ajoute une tuile dont chaque quart a sa couleur.
    fn add(&mut self, id: TileId, colors: [[u8; 3]; 4]) {
        self.add_from(BASE, id, colors);
    }

    fn add_from(&mut self, source: u32, id: TileId, [nw, ne, sw, se]: [[u8; 3]; 4]) {
        let mut rgba = Vec::new();
        for y in 0..16 {
            for x in 0..16 {
                let [r, g, b] = match (x < 8, y < 8) {
                    (true, true) => nw,
                    (false, true) => ne,
                    (true, false) => sw,
                    (false, false) => se,
                };
                rgba.extend([r, g, b, 255]);
            }
        }
        let image = TileImage {
            width: 16,
            height: 16,
            rgba,
        };
        self.renderer
            .add_tile(&self.device, &self.queue, source, id, &image);
    }

    fn add_layer(&mut self, data: &VectorData, color: [u8; 3]) {
        self.add_layer_on(Projection::WebMercator, data, color);
    }

    fn add_layer_on(&mut self, projection: Projection, data: &VectorData, color: [u8; 3]) {
        let id = self.layers.len() as u32;
        let mesh = LayerMesh::new(data, None, &Placer::new(Crs::WGS_84, projection)).unwrap();
        self.renderer.add_layer(&self.device, id, mesh);
        self.renderer
            .upload_layers(&self.device, &self.queue, Duration::MAX);
        self.layers.push(DrawnLayer {
            id,
            style: LayerStyle::new(color),
            classes: None,
            sizes: None,
            heat: None,
            opacity: 100,
        });
    }

    fn draw(&mut self, pixels: (u32, u32), size: [f64; 2], tiles: &[VisibleTile]) -> Image {
        // Vue à plat ; les tests donnent les positions depuis le coin supérieur gauche.
        let half = size.map(|v| v / 2.0);
        let shift = |[x, y]: [f64; 2]| [x - half[0], y - half[1]];
        let tiles: Vec<VisibleTile> = tiles
            .iter()
            .map(|t| VisibleTile {
                points: t.points.iter().map(|p| shift(*p)).collect(),
                ..t.clone()
            })
            .collect();
        self.draw_from(&Camera::default(), pixels, size, &tiles, &[])
    }

    fn draw_from(
        &mut self,
        camera: &Camera,
        pixels: (u32, u32),
        [width, height]: [f64; 2],
        tiles: &[VisibleTile],
        blocks: &[LocalBlock],
    ) -> Image {
        self.draw_with(camera, pixels, [width, height], (tiles, blocks), &[])
    }

    fn draw_with(
        &mut self,
        camera: &Camera,
        pixels: (u32, u32),
        [width, height]: [f64; 2],
        (tiles, blocks): (&[VisibleTile], &[LocalBlock]),
        images: &[DrawnImages],
    ) -> Image {
        let view = Viewport {
            width,
            height,
            scale: 1.0,
        };
        let scene = Scene {
            matrix: camera.matrix(view),
            background: self.background,
            filter: self.filter,
            base: Tiles {
                source: BASE,
                visible: tiles,
            },
            ground: &camera.ground_view(view),
            layers: &self.layers,
            images,
            chosen: self.chosen,
            blocks,
        };
        let rgba = render_to_image(
            &mut self.renderer,
            &self.device,
            &self.queue,
            pixels,
            &scene,
        );
        Image {
            rgba,
            width: pixels.0,
        }
    }
}

struct Image {
    rgba: Vec<u8>,
    width: u32,
}

impl Image {
    fn at(&self, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * self.width + x) * 4) as usize;
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2]]
    }

    fn is(&self, x: u32, y: u32, expected: [u8; 3]) -> bool {
        let i = ((y * self.width + x) * 4) as usize;
        self.rgba[i..i + 3]
            .iter()
            .zip(expected)
            .all(|(a, b)| a.abs_diff(b) <= 2)
    }
}

fn visible(id: TileId, min: [f64; 2], max: [f64; 2]) -> VisibleTile {
    VisibleTile::flat(id, min, max)
}

#[test]
fn draws_a_tile_the_right_way_up_and_in_place() {
    let Some(mut gpu) = Gpu::new() else { return };
    let id = TileId::new(1, 0, 0);
    gpu.add(id, [NW, NE, SW, SE]);
    let tiles = [visible(id, [100.0, 50.0], [300.0, 250.0])];
    let image = gpu.draw((400, 300), [400.0, 300.0], &tiles);
    assert!(image.is(120, 70, NW), "nord-ouest");
    assert!(image.is(280, 70, NE), "nord-est");
    assert!(image.is(120, 230, SW), "sud-ouest");
    assert!(image.is(280, 230, SE), "sud-est");
    assert!(image.is(90, 70, BACKGROUND) && image.is(120, 260, BACKGROUND));

    // Écran dense : deux fois plus de pixels, même disposition.
    let dense = gpu.draw((800, 600), [400.0, 300.0], &tiles);
    assert!(dense.is(240, 140, NW) && dense.is(180, 140, BACKGROUND));
}

#[test]
fn neighbouring_tiles_leave_no_gap() {
    let Some(mut gpu) = Gpu::new() else { return };
    let (left, right) = (TileId::new(1, 0, 0), TileId::new(1, 1, 0));
    gpu.add(left, [NW; 4]);
    gpu.add(right, [NW; 4]);
    // Bord commun entre deux pixels, comme pendant un zoom.
    for edge in [100.0, 100.3, 100.5, 100.77] {
        let tiles = [
            visible(left, [0.0, 0.0], [edge, 100.0]),
            visible(right, [edge, 0.0], [200.0, 100.0]),
        ];
        let image = gpu.draw((200, 100), [200.0, 100.0], &tiles);
        assert!((0..200).all(|x| image.is(x, 50, NW)), "bord à {edge}");
    }
}

#[test]
fn a_missing_tile_shows_the_enlarged_parent() {
    let Some(mut gpu) = Gpu::new() else { return };
    let parent = TileId::new(4, 8, 5);
    gpu.add(parent, [NW, NE, SW, SE]);
    let missing = parent.children()[1];
    let tiles = [visible(missing, [0.0, 0.0], [200.0, 200.0])];
    let image = gpu.draw((200, 200), [200.0, 200.0], &tiles);
    assert!(image.is(100, 100, NE));
}

#[test]
fn the_basemap_can_be_softened_and_darkened() {
    let Some(mut gpu) = Gpu::new() else { return };
    let id = TileId::new(1, 0, 0);
    // Teintes d'OpenStreetMap : eau, forêt, et deux gris clairs.
    let (water, wood) = ([170, 211, 223], [173, 209, 158]);
    gpu.add(id, [water, wood, [240; 3], [240; 3]]);
    let tiles = [visible(id, [0.0, 0.0], [100.0, 100.0])];
    let mut draw = |filter, background| {
        (gpu.filter, gpu.background) = (filter, background);
        gpu.draw((200, 100), [200.0, 100.0], &tiles)
    };
    let original = draw(TileFilter::None, BACKGROUND);
    assert!(original.is(20, 20, water) && original.is(80, 20, wood));

    let soft = draw(TileFilter::Soft, BACKGROUND);
    assert!(soft.is(20, 80, [244; 3]), "un gris clair reste clair");
    let spread = |c: [u8; 3]| c.iter().max().unwrap() - c.iter().min().unwrap();
    assert!(spread(soft.at(80, 20)) < spread(wood) / 2, "forêt atténuée");

    // Valeurs calculées à la main depuis les filtres de la planche.
    let dark = draw(TileFilter::SoftDark, DARK_BACKGROUND);
    assert!(dark.is(20, 80, [46; 3]), "un gris clair devient sombre");
    assert!(dark.is(20, 20, [63, 71, 73]), "l'eau reste bleutée");
    assert!(dark.is(150, 50, DARK_BACKGROUND));
}

const SIZE: (u32, u32) = (480, 320);
const LOGICAL: [f64; 2] = [480.0, 320.0];

#[test]
fn tilted_ground_has_no_gap_between_detail_levels() {
    let Some(mut gpu) = Gpu::new() else { return };
    let view = Viewport {
        width: LOGICAL[0],
        height: LOGICAL[1],
        scale: 1.0,
    };
    for (zoom, bearing, pitch) in [
        (6.3, 0.0, MAX_PITCH),
        (6.3, 0.6, MAX_PITCH),
        (6.8, -2.1, 0.9),
        (6.5, 0.4, 0.0),
    ] {
        let camera = Camera {
            zoom,
            bearing,
            pitch,
            ..Camera::default()
        };
        let tiles = camera.visible_tiles(view, &Tiling::default(), &mut TileShapes::default());
        for id in unique_ids(&tiles) {
            gpu.add(id, [NW; 4]);
        }
        let image = gpu.draw_from(&camera, SIZE, LOGICAL, &tiles, &[]);
        let gaps = (0..SIZE.0 * SIZE.1)
            .filter(|i| !image.is(i % SIZE.0, i / SIZE.0, NW))
            .count();
        assert_eq!(
            gaps, 0,
            "trous au zoom {zoom}, cap {bearing}, pente {pitch}"
        );
    }
}

/// Couleur dominante : sous l'éclairage, chaque face garde la teinte de son bloc.
fn is_red([r, _, b]: [u8; 3]) -> bool {
    r > b
}

#[test]
fn the_nearest_block_hides_the_others_whatever_the_order() {
    let Some(mut gpu) = Gpu::new() else { return };
    let block = |north: f64, color| LocalBlock {
        min: [-30.0, north],
        max: [30.0, north + 40.0],
        height: 60.0,
        color,
    };
    let (red, blue) = (block(-60.0, [220, 30, 30]), block(20.0, [30, 30, 220]));
    let mut camera = Camera {
        pitch: MAX_PITCH,
        ..Camera::default()
    };
    // Vu du sud, le bloc bleu (au sud) est devant ; vu du nord, c'est le rouge.
    for (bearing, red_in_front) in [(0.0, false), (PI, true)] {
        camera.bearing = bearing;
        for blocks in [[red, blue], [blue, red]] {
            let image = gpu.draw_from(&camera, SIZE, LOGICAL, &[], &blocks);
            let colors: Vec<[u8; 3]> = (0..SIZE.1)
                .map(|y| image.at(240, y))
                .filter(|c| c.iter().zip(BACKGROUND).any(|(a, b)| a.abs_diff(b) > 2))
                .collect();
            // De haut en bas : d'abord ce qui dépasse derrière, puis le bloc de devant, sans mélange.
            let split = colors
                .iter()
                .position(|c| is_red(*c) == red_in_front)
                .unwrap();
            assert!(split > 0, "le bloc de derrière doit dépasser");
            assert!(colors[split..].iter().all(|c| is_red(*c) == red_in_front));
        }
    }
    // À plat, on ne voit que les toits, à leur place.
    let flat = gpu.draw_from(&Camera::default(), SIZE, LOGICAL, &[], &[red, blue]);
    assert!(flat.is(240, 120, [220, 30, 30]) && flat.is(240, 200, [30, 30, 220]));
    assert!(flat.is(240, 170, BACKGROUND));
}

const RED: [u8; 3] = [220, 30, 30];

/// Rectangle fermé, en longitudes et latitudes.
fn ring(west: f64, south: f64, east: f64, north: f64) -> Vec<[f64; 2]> {
    vec![
        [west, south],
        [east, south],
        [east, north],
        [west, north],
        [west, south],
    ]
}

/// Vue à plat centrée sur un lieu.
fn above(lon: f64, lat: f64, zoom: f64) -> Camera {
    Camera {
        center: lon_lat_to_mercator(lon, lat),
        zoom,
        ..Camera::default()
    }
}

#[test]
fn polygons_keep_their_holes_and_show_the_ground() {
    let Some(mut gpu) = Gpu::new() else { return };
    let data = VectorData {
        polygons: vec![vec![ring(-2.0, -2.0, 2.0, 2.0), ring(-1.0, -1.0, 1.0, 1.0)]],
        ..VectorData::default()
    };
    gpu.add_layer(&data, RED);
    // Au zoom 6, un degré de longitude mesure 45,5 pixels.
    let image = gpu.draw_from(&above(0.0, 0.0, 6.0), SIZE, LOGICAL, &[], &[]);
    assert!(image.is(240, 160, BACKGROUND), "trou");
    assert!(image.is(20, 20, BACKGROUND), "dehors");
    let inside = image.at(240 + 68, 160);
    assert!(
        is_red(inside) && inside[1] > RED[1] + 40,
        "translucide : {inside:?}"
    );
    // Contour d'un pixel, parfois à cheval sur deux : plus foncé que la surface, à l'extérieur comme autour du trou.
    for x in [91, 45] {
        let darkest = (x - 2..=x + 2).map(|x| image.at(240 + x, 160)[0]).min();
        assert!(darkest.unwrap() < inside[0] - 20, "contour à {x} px");
    }
}

#[test]
fn lines_and_points_keep_their_size_at_every_zoom() {
    let Some(mut gpu) = Gpu::new() else { return };
    let (lon, lat) = (165.95, -22.27); // Nouméa, loin du centre du monde
    let data = VectorData {
        lines: vec![vec![[lon - 5.0, lat], [lon + 5.0, lat]]],
        points: vec![[lon, lat]],
        ..VectorData::default()
    };
    gpu.add_layer(&data, RED);
    for zoom in [6.0, 12.0, 20.0] {
        let image = gpu.draw_from(&above(lon, lat, zoom), SIZE, LOGICAL, &[], &[]);
        assert!(image.is(240, 160, RED), "point au zoom {zoom}");
        assert!(image.is(240, 165, [252, 249, 240]), "liseré au zoom {zoom}");
        // Loin du point : un trait de 2 pixels, centré, et rien autour.
        let column: Vec<u32> = (0..SIZE.1)
            .filter(|y| !image.is(300, *y, BACKGROUND))
            .collect();
        assert!((2..=3).contains(&column.len()), "{column:?} au zoom {zoom}");
        assert!(column.contains(&159) && column.contains(&160), "{column:?}");
    }
}

/// Parcelles carrées et jointives autour de l'origine, chacune d'un côté donné en degrés.
fn parcels(count: usize, side: f64) -> VectorData {
    let start = -(count as f64) / 2.0 * side;
    let place = |i: usize| start + i as f64 * side;
    let parcel = |rank: usize| {
        let (i, j) = (rank % count, rank / count);
        vec![ring(place(i), place(j), place(i + 1), place(j + 1))]
    };
    VectorData {
        polygons: (0..count * count).map(parcel).collect(),
        ..VectorData::default()
    }
}

#[test]
fn tiny_polygons_seen_from_afar_leave_no_hole() {
    let Some(mut gpu) = Gpu::new() else { return };
    gpu.add_layer(&parcels(250, 0.01), RED);
    // De 0,06 à 1,8 pixel par parcelle, puis 7 : on voit alors l'intérieur.
    for (zoom, half) in [(3.0, 7), (5.0, 28), (6.0, 56), (7.0, 113), (8.0, 150)] {
        let image = gpu.draw_from(&above(0.0, 0.0, zoom), SIZE, LOGICAL, &[], &[]);
        for y in 160 - half..160 + half {
            for x in 240 - half..240 + half {
                let pixel = image.at(x, y);
                let is_filled = pixel[1] < BACKGROUND[1] - 60;
                assert!(is_filled, "trou en {x}, {y} au zoom {zoom} : {pixel:?}");
            }
        }
        if half < 150 {
            assert!(image.is(240 + half + 4, 160, BACKGROUND), "zoom {zoom}");
        }
    }
}

#[test]
fn each_feature_can_have_its_own_color() {
    const COLORS: [[u8; 3]; 3] = [[30, 30, 220], [20, 160, 40], [210, 40, 170]];
    let Some(mut gpu) = Gpu::new() else { return };
    // Trois bandes jointives, trois traits en dessous et trois points au-dessus.
    let mut data = VectorData::default();
    for west in [-3.0, -1.0, 1.0] {
        data.polygons.push(vec![ring(west, -1.0, west + 2.0, 1.0)]);
        data.lines.push(vec![[west, -2.0], [west + 2.0, -2.0]]);
        data.points.push([west + 1.0, 2.0]);
        data.close_feature();
    }
    gpu.add_layer(&data, RED);
    gpu.layers[0].style.fill_opacity = 100;
    let camera = above(0.0, 0.0, 6.0);
    let mut check = |of: [u32; 3], colors: &[[u8; 3]]| {
        gpu.layers[0].classes = Some(classes(&of, colors));
        let image = gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[]);
        // Un degré mesure 45,5 pixels.
        for (x, class) in [149, 240, 331].into_iter().zip(of) {
            let expected = colors[class as usize];
            for (y, what) in [(160, "surface"), (251, "trait"), (69, "point")] {
                // Un trait de deux pixels, parfois à cheval : le plus proche suffit.
                let found = (y - 1..=y + 1).any(|y| image.is(x, y, expected));
                assert!(found, "{what} {class} : {:?}", image.at(x, y));
            }
        }
        image
    };
    check([0, 1, 2], &COLORS);
    // D'autres couleurs, d'autres classes, puis de nouveau la même pour toutes.
    check([0, 1, 2], &[COLORS[2], COLORS[0], COLORS[1]]);
    check([1, 1, 0], &COLORS[..2]);
    gpu.layers[0].classes = None;
    let image = gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[]);
    assert!([149, 240, 331].iter().all(|x| image.is(*x, 160, RED)));
}

/// Teintes de ces couleurs, avec un contour noir.
fn classes(of: &[u32], colors: &[[u8; 3]]) -> Classes {
    let outline = [0; 3];
    let tints = colors.iter().map(|&fill| Tint {
        fill,
        outline,
        hatched: false,
    });
    Classes {
        of: Arc::new(of.to_vec()),
        tints: Arc::new(tints.collect()),
    }
}

#[test]
fn each_side_of_a_border_has_its_own_outline() {
    const OUTLINES: [[u8; 3]; 2] = [[30, 30, 220], [210, 40, 170]];
    // Un carré dans le trou d'un autre, tracé dans un sens puis dans l'autre.
    for turned in [
        [false; 3],
        [true; 3],
        [false, true, false],
        [true, false, false],
    ] {
        let Some(mut gpu) = Gpu::new() else { return };
        let square = |half: f64, turned: bool| {
            let mut ring = ring(-half, -half, half, half);
            if turned {
                ring.reverse();
            }
            ring
        };
        let mut data = VectorData::default();
        data.polygons
            .push(vec![square(3.0, turned[0]), square(1.0, turned[1])]);
        data.close_feature();
        data.polygons.push(vec![square(1.0, turned[2])]);
        data.close_feature();
        gpu.add_layer(&data, RED);
        let tint = |outline| Tint {
            fill: RED,
            outline,
            hatched: false,
        };
        gpu.layers[0].style.fill_opacity = 0;
        gpu.layers[0].classes = Some(Classes {
            of: Arc::new(vec![0, 1]),
            tints: Arc::new(OUTLINES.map(tint).to_vec()),
        });
        // Un degré mesure 45,5 pixels : la limite est à 45,5 pixels du centre. Même de biais.
        for (width, bearing) in [(4.0, 0.0), (10.0, 0.0), (10.0, PI / 2.0)] {
            gpu.layers[0].style.outline_width = width;
            let mut camera = above(0.0, 0.0, 6.0);
            camera.bearing = bearing;
            let image = gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[]);
            let check = |[x, y]: [i32; 2], class: usize| {
                let [x, y] = [240 + x, 160 + y].map(|place| place as u32);
                let found = image.at(x, y);
                let what = format!("{turned:?}, {width} px, {bearing} en {x}, {y} : {found:?}");
                assert!(image.is(x, y, OUTLINES[class]), "{what}");
            };
            // Des deux côtés de la limite, au milieu puis dans les coins. Un pixel se nomme par son
            // coin : vers l'ouest et le nord, c'est le plus éloigné du centre.
            for sign in [-1, 1] {
                for (away, class) in [(44, 1), (46, 0)] {
                    let away = if sign < 0 { -away - 1 } else { away };
                    check([away, 0], class);
                    check([0, away], class);
                }
            }
            if width > 5.0 {
                for [x, y] in [[1, 1], [1, -1], [-1, 1], [-1, -1]] {
                    check([42 * x, 42 * y], 1);
                    check([48 * x, 48 * y], 0);
                    check([48 * x, 42 * y], 0);
                    check([42 * x, 48 * y], 0);
                }
            }
        }
    }
}

#[test]
fn hatching_follows_the_map() {
    const WHITE: [u8; 3] = [255; 3];
    let Some(mut gpu) = Gpu::new() else { return };
    let mut data = VectorData::default();
    // Deux carrés côte à côte : le premier est hachuré.
    for west in [-3.0, 0.0] {
        data.polygons.push(vec![ring(west, -3.0, west + 3.0, 3.0)]);
        data.close_feature();
    }
    gpu.add_layer(&data, RED);
    let mut classes = classes(&[0, 1], &[WHITE, RED]);
    Arc::make_mut(&mut classes.tints)[0].hatched = true;
    gpu.layers[0].classes = Some(classes);
    gpu.layers[0].style.fill_opacity = 100;
    gpu.layers[0].style.outline_width = 0.0;
    // Part de noir dans un rectangle, de 0 à 1.
    let dark = |image: &Image, [x0, y0]: [u32; 2], [x1, y1]: [u32; 2]| {
        let all = (y0..y1).flat_map(|y| (x0..x1).map(move |x| [x, y]));
        let dark: f64 = all
            .map(|[x, y]| 1.0 - srgb_to_linear(image.at(x, y))[0])
            .sum();
        dark / f64::from((x1 - x0) * (y1 - y0))
    };
    // Un degré mesure 45,5 pixels.
    let camera = above(0.0, 0.0, 6.0);
    let image = gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[]);
    let share = dark(&image, [120, 40], [220, 280]);
    assert!((share - 0.22).abs() < 0.02, "{share}");
    assert!((250..360).all(|x| image.is(x, 160, RED)));
    // Vers le nord-est, on reste sur la même hachure ; vers le sud-est, on en croise d'autres.
    let same = (120..200).filter(|k| image.at(*k, 260 - k) == image.at(120, 140));
    assert_eq!(same.count(), 80);
    let crossed = (120..200).filter(|k| image.is(*k, *k, WHITE)).count();
    assert!((20..70).contains(&crossed), "{crossed}");

    // La carte glisse de sept pixels vers l'est et de trois vers le sud : ses hachures aussi.
    let mut moved = camera;
    let view = Viewport {
        width: LOGICAL[0],
        height: LOGICAL[1],
        scale: 1.0,
    };
    moved.pan(view, [200.0, 150.0], [207.0, 153.0]);
    let after = gpu.draw_from(&moved, SIZE, LOGICAL, &[], &[]);
    for [x, y] in (130..200).flat_map(|x| (60..240).step_by(7).map(move |y| [x, y])) {
        let (from, to) = (image.at(x, y), after.at(x + 7, y + 3));
        let near = from[0].abs_diff(to[0]) < 12;
        assert!(near, "{x}, {y} : {from:?} puis {to:?}");
    }

    // Même densité à tous les zooms, et de biais. Au loin, un ton uni.
    for (zoom, pitch) in [(6.3, 0.0), (6.6, 0.0), (9.4, 0.0), (17.7, 0.0), (6.0, 1.0)] {
        let mut camera = above(-1.5, 0.0, zoom);
        camera.pitch = pitch;
        let image = gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[]);
        let share = dark(&image, [200, 120], [280, 200]);
        assert!(
            (share - 0.22).abs() < 0.04,
            "zoom {zoom}, {pitch} : {share}"
        );
    }
}

#[test]
fn colors_stay_readable_from_afar() {
    const BLUE: [u8; 3] = [30, 30, 220];
    let Some(mut gpu) = Gpu::new() else { return };
    let mut data = parcels(250, 0.01);
    data.owners = Default::default();
    for polygon in std::mem::take(&mut data.polygons) {
        data.polygons.push(polygon);
        data.close_feature();
    }
    data.features = data.polygons.len();
    gpu.add_layer(&data, RED);
    gpu.layers[0].style.fill_opacity = 100;
    // Moitié gauche en bleu, moitié droite en rouge.
    let side = |rank: u32| u32::from(rank % 250 >= 125);
    let of: Vec<_> = (0..data.polygons.len() as u32).map(side).collect();
    gpu.layers[0].classes = Some(classes(&of, &[BLUE, RED]));
    // De 0,2 à 1,8 pixel par parcelle.
    for (zoom, half) in [(5.0, 28), (6.0, 56), (7.0, 113)] {
        let image = gpu.draw_from(&above(0.0, 0.0, zoom), SIZE, LOGICAL, &[], &[]);
        for (x, y) in (4..half - 2).flat_map(|x| [(x, 160 - half / 2), (x, 160 + half / 2)]) {
            assert!(
                image.is(240 - x, y, BLUE),
                "zoom {zoom} : {:?}",
                image.at(240 - x, y)
            );
            assert!(
                image.is(240 + x, y, RED),
                "zoom {zoom} : {:?}",
                image.at(240 + x, y)
            );
        }
    }
}

#[test]
fn a_layer_shows_at_once_then_sharpens() {
    let Some(mut gpu) = Gpu::new() else { return };
    let placer = Placer::new(Crs::WGS_84, Projection::WebMercator);
    let mesh = LayerMesh::new(&parcels(400, 0.01), None, &placer).unwrap();
    gpu.renderer.add_layer(&gpu.device, 0, mesh);
    gpu.layers.push(DrawnLayer {
        id: 0,
        style: LayerStyle::new(RED),
        classes: None,
        sizes: None,
        heat: None,
        opacity: 100,
    });
    let send = |gpu: &mut Gpu| {
        gpu.renderer
            .upload_layers(&gpu.device, &gpu.queue, Duration::ZERO)
    };
    assert!(send(&mut gpu), "tout ne part pas d'un coup");
    let camera = above(0.0, 0.0, 6.0);
    let image = gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[]);
    for (x, y) in [(160, 80), (320, 80), (240, 160), (160, 240), (320, 240)] {
        assert!(!image.is(x, y, BACKGROUND), "rien en {x}, {y}");
    }
    let count = (0..100).take_while(|_| send(&mut gpu)).count();
    assert!(count < 100, "l'envoi ne finit pas");
}

#[test]
fn layers_repeat_across_the_antimeridian() {
    let Some(mut gpu) = Gpu::new() else { return };
    let data = VectorData {
        points: vec![[179.99, 0.0], [-179.99, 0.0]],
        ..VectorData::default()
    };
    gpu.add_layer(&data, RED);
    // Au zoom 12, un centième de degré mesure 29 pixels.
    for side in [179.999_999, -179.999_999] {
        let image = gpu.draw_from(&above(side, 0.0, 12.0), SIZE, LOGICAL, &[], &[]);
        assert!(image.is(240 - 29, 160, RED), "ouest, vu depuis {side}");
        assert!(image.is(240 + 29, 160, RED), "est, vu depuis {side}");
    }
}

#[test]
fn the_last_layer_covers_the_others() {
    let Some(mut gpu) = Gpu::new() else { return };
    let data = VectorData {
        points: vec![[0.0, 0.0]],
        ..VectorData::default()
    };
    gpu.add_layer(&data, RED);
    gpu.add_layer(&data, [30, 30, 220]);
    let image = gpu.draw_from(&above(0.0, 0.0, 6.0), SIZE, LOGICAL, &[], &[]);
    assert!(image.is(240, 160, [30, 30, 220]));
}

/// Mélange attendu, calculé comme la carte graphique : en valeurs linéaires.
fn mixed(over: [u8; 3], under: [u8; 3], opacity: f64) -> [u8; 3] {
    let linear = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    [0, 1, 2].map(|i| {
        let v = linear(over[i]) * opacity + linear(under[i]) * (1.0 - opacity);
        let v = if v <= 0.003_130_8 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        };
        (v * 255.0).round() as u8
    })
}

#[test]
fn a_faded_layer_is_laid_down_as_one_piece() {
    const BLUE: [u8; 3] = [30, 30, 220];
    let Some(mut gpu) = Gpu::new() else { return };
    // Deux points presque confondus : opaques, le second cache le premier.
    let data = VectorData {
        points: vec![[0.0, 0.0], [0.02, 0.0]],
        lines: vec![vec![[-2.0, 0.0], [2.0, 0.0]]],
        ..VectorData::default()
    };
    gpu.add_layer(&data, RED);
    let camera = above(0.0, 0.0, 6.0);
    let solid = gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[]);
    for opacity in [80u8, 50, 10] {
        gpu.layers[0].opacity = opacity;
        let image = gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[]);
        for x in 230..300 {
            for y in 150..170 {
                let expected = mixed(solid.at(x, y), BACKGROUND, f64::from(opacity) / 100.0);
                let found = image.at(x, y);
                assert!(
                    image.is(x, y, expected),
                    "{x}, {y} à {opacity} % : {found:?} au lieu de {expected:?}"
                );
            }
        }
    }

    // Plusieurs couches transparentes, et une opaque entre elles : l'ordre est gardé.
    let point = VectorData {
        points: vec![[0.0, 0.0]],
        ..VectorData::default()
    };
    gpu.add_layer(&point, BLUE);
    gpu.add_layer(&point, RED);
    gpu.layers[0].opacity = 50;
    gpu.layers[2].opacity = 50;
    let image = gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[]);
    let expected = mixed(RED, BLUE, 0.5);
    assert!(image.is(240, 160, expected), "{:?}", image.at(240, 160));
    let line = mixed(RED, BACKGROUND, 0.5);
    assert!(image.is(300, 160, line), "{:?}", image.at(300, 160));

    // Une couche opaque tout en haut cache le reste.
    gpu.layers[2].opacity = 100;
    let image = gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[]);
    assert!(image.is(240, 160, RED));
}

#[test]
fn a_style_sets_colors_widths_and_sizes() {
    const BLUE: [u8; 3] = [30, 30, 220];
    let Some(mut gpu) = Gpu::new() else { return };
    // Au zoom 6, un degré mesure 45,5 pixels : le carré va de 149 à 331, et de 69 à 251.
    let square = VectorData {
        polygons: vec![vec![vec![
            [-2.0, -2.0],
            [2.0, -2.0],
            [2.0, 2.0],
            [-2.0, 2.0],
            [-2.0, -2.0],
        ]]],
        ..VectorData::default()
    };
    gpu.add_layer(&square, RED);
    let camera = above(0.0, 0.0, 6.0);
    let opened = gpu.layers[0].style;
    let mut with = |style: LayerStyle| {
        gpu.layers[0].style = style;
        gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[])
    };
    let (center, edge, near_edge, outside) = ((240, 160), (149, 160), (155, 160), (143, 160));
    for opacity in [0u8, 55, 100] {
        let image = with(LayerStyle {
            fill_opacity: opacity,
            ..opened
        });
        let expected = mixed(RED, BACKGROUND, f64::from(opacity) / 100.0);
        assert!(image.is(center.0, center.1, expected), "{opacity} %");
        assert!(!image.is(edge.0, edge.1, expected), "le contour reste");
    }
    let image = with(LayerStyle {
        fill_opacity: 100,
        outline: BLUE,
        outline_width: 9.0,
        ..opened
    });
    assert!(image.is(edge.0, edge.1, BLUE));
    assert!(
        image.is(near_edge.0 - 3, near_edge.1, BLUE),
        "à cheval, dedans"
    );
    assert!(image.is(outside.0 + 3, outside.1, BLUE), "à cheval, dehors");
    assert!(image.is(near_edge.0, near_edge.1, RED));
    assert!(image.is(outside.0, outside.1, BACKGROUND));
    let image = with(LayerStyle {
        fill_opacity: 0,
        outline_width: 0.0,
        ..opened
    });
    for x in 140..340 {
        assert!(image.is(x, 160, BACKGROUND), "ni intérieur ni contour");
    }

    let symbols = VectorData {
        points: vec![[0.0, 0.0]],
        lines: vec![vec![[-5.0, 2.0], [5.0, 2.0]]],
        ..VectorData::default()
    };
    gpu.layers.clear();
    gpu.add_layer(&symbols, RED);
    gpu.layers[0].style = LayerStyle {
        line_width: 11.0,
        point_size: 30.0,
        ring: BLUE,
        ring_width: 4.0,
        ..opened
    };
    let image = gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[]);
    let line = 69;
    assert!(image.is(240, line - 4, RED) && image.is(240, line + 4, RED));
    assert!(image.is(240, line - 8, BACKGROUND) && image.is(240, line + 8, BACKGROUND));
    assert!(image.is(240 + 13, 160, RED), "le point");
    assert!(image.is(240 + 17, 160, BLUE), "son contour");
    assert!(image.is(240 + 21, 160, BACKGROUND));

    // Sans contour, aucune trace de sa couleur au bord du point.
    gpu.layers[0].style.ring_width = 0.0;
    let image = gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[]);
    for x in 240..262 {
        let [red, _, blue] = image.at(x, 160);
        let ([least, _, _], [_, _, most]) = (RED, BACKGROUND);
        assert!(
            red >= least.min(BACKGROUND[0]) - 2 && blue <= most + 2,
            "{x}"
        );
    }
}

#[test]
fn in_3d_lines_stay_on_the_ground_even_behind_the_viewer() {
    let Some(mut gpu) = Gpu::new() else { return };
    // Méridien qui traverse toute la vue et passe derrière l'observateur.
    let data = VectorData {
        lines: vec![vec![[0.0, -80.0], [0.0, 80.0]]],
        ..VectorData::default()
    };
    gpu.add_layer(&data, RED);
    let camera = Camera {
        pitch: MAX_PITCH,
        ..above(0.0, 0.0, 10.0)
    };
    let image = gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[]);
    for y in [5, 160, 315] {
        assert!(is_red(image.at(240, y)), "ligne à la hauteur {y}");
        assert!(image.is(200, y, BACKGROUND) && image.is(280, y, BACKGROUND));
    }
}

#[test]
fn a_copy_has_its_own_color_and_outlives_its_original() {
    const BLUE: [u8; 3] = [30, 30, 220];
    let Some(mut gpu) = Gpu::new() else { return };
    let data = VectorData {
        points: vec![[0.0, 0.0]],
        ..VectorData::default()
    };
    gpu.add_layer(&data, RED);
    gpu.renderer.duplicate_layer(&gpu.device, 0, 1);
    let copy = DrawnLayer {
        id: 1,
        style: LayerStyle::new(BLUE),
        classes: None,
        sizes: None,
        heat: None,
        opacity: 100,
    };
    let camera = above(0.0, 0.0, 6.0);

    gpu.layers = vec![copy, gpu.layers[0].clone()];
    let image = gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[]);
    assert!(image.is(240, 160, RED), "l'original est au-dessus");

    // L'original reste dans la liste : une couche retirée du moteur doit être ignorée, sans erreur.
    gpu.renderer.remove_layer(0);
    let image = gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[]);
    assert!(image.is(240, 160, BLUE), "seule la copie reste");

    gpu.renderer.remove_layer(1);
    let image = gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[]);
    assert!(image.is(240, 160, BACKGROUND), "plus rien");
}

/// L'entité choisie change de couleur, pas de transparence : le fond se voit autant qu'avant.
#[test]
fn the_chosen_feature_takes_the_place_of_the_original() {
    const PINK: [u8; 3] = [233, 30, 135];
    const BLUE: [u8; 3] = [30, 30, 220];
    let Some(mut gpu) = Gpu::new() else { return };
    let west = ring(-2.0, -1.0, 0.0, 1.0);
    let both = VectorData {
        polygons: vec![vec![west.clone()], vec![ring(0.0, -1.0, 2.0, 1.0)]],
        points: vec![[-1.5, 0.0], [1.5, 0.0]],
        ..VectorData::default()
    };
    let one = VectorData {
        polygons: vec![vec![west]],
        points: vec![[-1.5, 0.0]],
        ..VectorData::default()
    };
    // La couche, telle quelle puis toute en rose, l'entité seule, et une couche au-dessus.
    for (data, color) in [(&both, RED), (&both, PINK), (&one, PINK), (&both, BLUE)] {
        gpu.add_layer(data, color);
    }
    let [layer, pink, own, above_it] = &gpu.layers.clone()[..] else {
        unreachable!()
    };
    let camera = above(0.0, 0.0, 6.0);
    let mut draw = |chosen: bool, layers: &[DrawnLayer]| {
        gpu.layers = layers.to_vec();
        gpu.chosen = chosen.then_some(Chosen {
            layer: layer.id,
            id: own.id,
            style: own.style,
            opacity: 100,
        });
        gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[])
    };
    for opacity in [100, 40] {
        let faded = |layer: &DrawnLayer| DrawnLayer {
            opacity,
            ..layer.clone()
        };
        for above in [&[][..], std::slice::from_ref(above_it)] {
            let with = |layer| [&[faded(layer)], above].concat();
            let shown = draw(true, &with(layer));
            let (red, pink) = (draw(false, &with(layer)), draw(false, &with(pink)));
            // Une unité du monde mesure 45 pixels : un intérieur et un point de chaque côté.
            for (x, y) in [(195, 180), (172, 160)] {
                assert!(shown.is(x, y, pink.at(x, y)), "choisie, à {opacity} %");
            }
            for (x, y) in [(285, 180), (308, 160)] {
                assert!(shown.is(x, y, red.at(x, y)), "sa voisine, à {opacity} %");
            }
        }
    }
}

/// Une taille par entité, avec une ou plusieurs couleurs.
fn sized(data: &VectorData, shares: &[f32], colors: &[[u8; 3]], largest: f32) -> (Classes, Sizes) {
    let placer = Placer::new(Crs::WGS_84, Projection::WebMercator);
    let circles = Circles::new(&centers(data, Crs::WGS_84), shares, None, &placer);
    let tints = colors.iter().map(|color| Tint {
        fill: *color,
        outline: [0; 3],
        hatched: false,
    });
    let classes = Classes {
        of: Arc::new(
            (0..data.features)
                .map(|rank| (rank % colors.len()) as u32)
                .collect(),
        ),
        tints: Arc::new(tints.collect()),
    };
    let sizes = Sizes {
        circles: Arc::new(circles),
        widths: Arc::new(shares.to_vec()),
        largest,
        widest: largest,
        opacity: 100,
        marked: false,
    };
    (classes, sizes)
}

/// Quantité de couleur posée sur un fond noir, en pixels entiers.
fn weight(image: &Image) -> f64 {
    let pixels = image.rgba.as_chunks::<4>().0.iter();
    pixels.map(|[r, ..]| srgb_to_linear([*r; 3])[0]).sum()
}

fn features(data: VectorData, each: impl Fn(&mut VectorData, usize), count: usize) -> VectorData {
    (0..count).fold(data, |mut data, rank| {
        each(&mut data, rank);
        data.close_feature();
        data
    })
}

#[test]
fn a_circle_covers_a_surface_that_follows_its_value() {
    const BLACK: [u8; 3] = [0; 3];
    const WHITE: [u8; 3] = [255; 3];
    let Some(mut gpu) = Gpu::new() else { return };
    let data = features(
        VectorData::default(),
        |data, _| data.points.push([0.1, 0.1]),
        1,
    );
    gpu.add_layer(&data, WHITE);
    gpu.background = BLACK;
    let camera = above(0.0, 0.0, 6.0);
    // Le contour compte dans la taille : ici, de la même couleur que l'intérieur.
    let mut surface = |value: f32, ring: f32| {
        let (mut classes, sizes) = sized(&data, &[value.sqrt()], &[WHITE], 80.0);
        Arc::make_mut(&mut classes.tints)[0].outline = WHITE;
        gpu.layers[0].style.ring_width = ring;
        gpu.layers[0].classes = Some(classes);
        gpu.layers[0].sizes = Some(sizes);
        weight(&gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[]))
    };
    let whole = surface(1.0, 2.0);
    assert!((whole / (PI * 40.0 * 40.0) - 1.0).abs() < 0.02, "{whole}");
    for value in [0.25, 0.04, 0.01] {
        let share = surface(value, 2.0) / whole / f64::from(value);
        assert!((share - 1.0).abs() < 0.05, "{value} : {share}");
    }
    // Plus petit qu'un pixel : de moins en moins visible, au lieu de rester à un pixel.
    let tiny = [1e-4, 2.5e-5, 6e-6].map(|value| surface(value, 0.0));
    assert!(
        tiny[0] < 1.2 && tiny[1] < tiny[0] / 2.5 && tiny[2] < tiny[1] / 2.5,
        "{tiny:?}"
    );
}

#[test]
fn small_circles_are_drawn_over_large_ones() {
    const BLUE: [u8; 3] = [30, 30, 220];
    let Some(mut gpu) = Gpu::new() else { return };
    // Un petit cercle, puis un grand, et un troisième qui ne vaut rien.
    let data = features(
        VectorData::default(),
        |data, _| data.points.push([0.0, 0.0]),
        3,
    );
    gpu.add_layer(&data, RED);
    let (classes, sizes) = sized(&data, &[0.4, 1.0, 0.0], &[RED, BLUE, NW], 100.0);
    gpu.layers[0].style.ring_width = 2.0;
    gpu.layers[0].classes = Some(classes);
    gpu.layers[0].sizes = Some(sizes);
    let camera = above(0.0, 0.0, 6.0);
    let image = gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[]);
    assert!(image.is(240, 160, RED) && image.is(255, 160, RED));
    assert!(image.is(258, 160, [0; 3]), "le contour du petit");
    assert!(image.is(270, 160, BLUE) && image.is(286, 160, BLUE));
    assert!(
        image.is(288, 160, [0; 3]),
        "celui du grand, compris dans sa taille"
    );
    assert!(image.is(292, 160, BACKGROUND));

    // Un cercle choisi passe devant tous les autres, sans les cacher tout à fait.
    let one = features(
        VectorData::default(),
        |data, _| data.points.push([0.0, 0.0]),
        1,
    );
    gpu.add_layer(&one, NW);
    let own = gpu.layers.pop().unwrap();
    let style = LayerStyle {
        point_size: 100.0,
        ring_width: 0.0,
        ..own.style
    };
    let mut choose = |opacity| {
        gpu.chosen = Some(Chosen {
            layer: 0,
            id: own.id,
            style,
            opacity,
        });
        gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[])
    };
    let opaque = choose(100);
    assert!(opaque.is(240, 160, NW) && opaque.is(270, 160, NW));
    let half = choose(50);
    assert_ne!(half.at(240, 160), half.at(270, 160));
    assert!(!half.is(240, 160, RED) && !half.is(240, 160, NW));
}

/// Des hachures de la couleur du contour sur un cercle, ou un filet au milieu d'une ligne.
#[test]
fn a_mark_is_drawn_on_a_circle_or_a_line() {
    const PALE: [u8; 3] = [248, 238, 200];
    const LIGHT_INK: [u8; 3] = [252, 249, 240];
    let Some(mut gpu) = Gpu::new() else { return };
    let camera = above(0.0, 0.0, 6.0);
    // Un petit cercle sans marque, puis un grand cercle marqué autour.
    let points = features(
        VectorData::default(),
        |data, _| data.points.push([0.0, 0.0]),
        2,
    );
    gpu.add_layer(&points, RED);
    gpu.layers[0].style.ring_width = 1.0;
    for (color, outline) in [(PALE, [90, 40, 20]), (RED, [252, 249, 240])] {
        let (mut classes, mut sizes) = sized(&points, &[0.2, 1.0], &[NW, color], 100.0);
        Arc::make_mut(&mut classes.of)[1] |= MARKED;
        Arc::make_mut(&mut classes.tints)[1].outline = outline;
        sizes.marked = true;
        gpu.layers[0].classes = Some(classes);
        gpu.layers[0].sizes = Some(sizes);
        let image = gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[]);
        assert!((236..244).all(|x| image.is(x, 160, NW)), "sans marque");
        let row = |wanted| (252..288).filter(|x| image.is(*x, 160, wanted)).count();
        // Une hachure tous les huit pixels et demi en travers, large de deux.
        assert!((18..30).contains(&row(color)), "{color:?} : {}", row(color));
        assert!(
            (1..9).contains(&row(outline)),
            "{color:?} : {}",
            row(outline)
        );
        // De biais, vers le nord-est.
        let marked = (252..280).find(|x| image.is(*x, 160, outline)).unwrap();
        assert!((1..6).all(|k| image.is(marked + k, 160 - k, outline)));
        assert!(image.is(292, 160, BACKGROUND));
    }

    // Une ligne marquée, et une autre plus au nord.
    let lines = features(
        VectorData::default(),
        |data, rank| {
            let y = rank as f64;
            data.lines.push(vec![[-2.0, y], [0.0, y], [2.0, y]]);
        },
        2,
    );
    gpu.layers.clear();
    gpu.add_layer(&lines, RED);
    let layer = gpu.layers.last_mut().unwrap();
    let (mut classes, mut sizes) = sized(&lines, &[1.0, 1.0], &[RED, NW], 12.0);
    Arc::make_mut(&mut classes.of)[0] |= MARKED;
    sizes.marked = true;
    layer.classes = Some(classes);
    layer.sizes = Some(sizes);
    let image = gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[]);
    // Même au coude, rien ne coupe le filet.
    for x in [200, 240, 247, 280] {
        assert!(image.is(x, 160, LIGHT_INK), "le filet est clair");
        assert!(image.is(x, 156, RED) && image.is(x, 163, RED), "la ligne");
    }
    assert!(image.is(240, 115, NW), "l'autre n'en a pas");
}

/// Passer sur ce qui est caché ne change pas l'image.
#[test]
fn hidden_circles_are_not_missed() {
    let Some(mut gpu) = Gpu::new() else { return };
    let place = |rank: usize, by: f64| (rank as f64 * by).fract() * 4.0 - 2.0;
    let each = |data: &mut VectorData, rank: usize| {
        let at = [place(rank, 0.754_877_666), place(rank, 0.569_840_29)];
        data.points.push(at);
    };
    let data = features(VectorData::default(), each, 12_000);
    let shares: Vec<f32> = (0..12_000)
        .map(|rank| 0.4 + 0.6 * (rank % 101) as f32 / 101.0)
        .collect();
    gpu.add_layer(&data, RED);
    let (classes, mut sizes) = sized(&data, &shares, &[RED], 60.0);
    assert!(sizes.circles.thinned.len() > 5);
    sizes.opacity = 60;
    let whole = Circles {
        thinned: Vec::new(),
        ..(*sizes.circles).clone()
    };
    gpu.layers[0].classes = Some(classes);
    for (zoom, pitch) in [
        (3.0, 0.0),
        (5.0, 0.0),
        (6.0, 0.0),
        (6.0, MAX_PITCH),
        (7.0, 0.0),
    ] {
        let camera = Camera {
            pitch,
            ..above(0.0, 0.0, zoom)
        };
        let mut draw = |circles: &Arc<Circles>| {
            gpu.layers[0].sizes = Some(Sizes {
                circles: circles.clone(),
                ..sizes.clone()
            });
            gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[])
        };
        let (thinned, exact) = (draw(&sizes.circles), draw(&Arc::new(whole.clone())));
        let gaps = thinned
            .rgba
            .iter()
            .zip(&exact.rgba)
            .map(|(a, b)| a.abs_diff(*b));
        let far = gaps.clone().filter(|gap| *gap > 24).count();
        assert!(
            far < thinned.rgba.len() / 1000,
            "zoom {zoom} : {far} écarts"
        );
    }
}

#[test]
fn a_line_is_as_wide_as_its_value() {
    const BLACK: [u8; 3] = [0; 3];
    const WHITE: [u8; 3] = [255; 3];
    let Some(mut gpu) = Gpu::new() else { return };
    let each = |data: &mut VectorData, rank: usize| {
        let north = 1.5 - rank as f64;
        data.lines.push(vec![[-3.0, north], [3.0, north]]);
    };
    let data = features(VectorData::default(), each, 4);
    gpu.add_layer(&data, WHITE);
    gpu.background = BLACK;
    let (classes, sizes) = sized(&data, &[1.0, 0.25, 0.02, 0.0], &[WHITE], 20.0);
    gpu.layers[0].classes = Some(classes);
    gpu.layers[0].sizes = Some(sizes);
    let image = gpu.draw_from(&above(0.0, 0.0, 6.0), SIZE, LOGICAL, &[], &[]);
    // Un degré mesure 45 pixels : épaisseur de chaque ligne, sur une colonne de l'image.
    let wide = |rank: u32| -> f64 {
        let middle = 160 - 68 + 45 * rank;
        let rows = middle - 20..middle + 20;
        rows.map(|y| srgb_to_linear(image.at(240, y))[0]).sum()
    };
    let widths = [0, 1, 2, 3].map(wide);
    for (width, expected) in widths.into_iter().zip([20.0, 5.0, 0.4, 0.0]) {
        assert!((width - expected).abs() < 0.2, "{widths:?}");
    }
}

/// Fond et couches se superposent dans toutes les projections, même là où elles penchent.
#[test]
fn tiles_and_layers_agree_in_every_projection() {
    // Une tuile en Corse, loin du méridien central du Lambert 93, et une autre à La Réunion.
    for id in [TileId::new(8, 134, 94), TileId::new(8, 167, 143)] {
        for projection in [
            Projection::WebMercator,
            Projection::Wgs84,
            Projection::Lambert93,
        ] {
            let Some(mut gpu) = Gpu::new() else { return };
            check_tile_and_layer(&mut gpu, id, projection);
        }
    }
}

fn check_tile_and_layer(gpu: &mut Gpu, id: TileId, projection: Projection) {
    const QUARTERS: [[u8; 3]; 4] = [[250, 240, 80], [40, 160, 90], [70, 90, 200], [240, 150, 40]];
    let rgba = (0..64 * 64usize).flat_map(|i| {
        let [r, g, b] = QUARTERS[usize::from(i % 64 >= 32) + 2 * usize::from(i / 64 >= 32)];
        [r, g, b, 255]
    });
    let image = TileImage {
        width: 64,
        height: 64,
        rgba: rgba.collect(),
    };
    (gpu.renderer).add_tile(&gpu.device, &gpu.queue, BASE, id, &image);

    // Un endroit de la tuile, donné entre 0 et 1 depuis son coin nord-ouest.
    let n = f64::from(id.z).exp2();
    let place = |u: f64, v: f64| {
        let (lon, lat) =
            mercator_to_lon_lat([(f64::from(id.x) + u) / n, (f64::from(id.y) + v) / n]);
        [lon, lat]
    };
    let data = VectorData {
        points: vec![place(0.5, 0.5), place(0.0, 0.0), place(1.0, 1.0)],
        ..VectorData::default()
    };
    gpu.add_layer_on(projection, &data, RED);

    let view = Viewport {
        width: LOGICAL[0],
        height: LOGICAL[1],
        scale: 1.0,
    };
    let [lon, lat] = place(0.5, 0.5);
    let mut camera = Camera {
        center: lon_lat_to_mercator(lon, lat),
        zoom: 8.0,
        ..Camera::default()
    };
    camera.switch(view, projection);
    let tiles = camera.visible_tiles(view, &Tiling::default(), &mut TileShapes::default());
    assert!(tiles.iter().any(|t| t.id == id), "{projection:?} : tuile");
    let screen = gpu.draw_from(&camera, SIZE, LOGICAL, &tiles, &[]);
    let at = |u: f64, v: f64| {
        let [lon, lat] = place(u, v);
        let world = projection.to_world(lon, lat);
        let size = 256.0 * camera.zoom.exp2();
        let [x, y] = [0, 1].map(|k| (world[k] - camera.center[k]) * size);
        [(240.0 + x).round() as u32, (160.0 + y).round() as u32]
    };
    for (u, v, expected) in [
        // Les points posés au milieu et aux coins de la tuile.
        (0.5, 0.5, RED),
        (0.0, 0.0, RED),
        (1.0, 1.0, RED),
        // Chaque quart de l'image.
        (0.25, 0.25, QUARTERS[0]),
        (0.75, 0.25, QUARTERS[1]),
        (0.25, 0.75, QUARTERS[2]),
        (0.75, 0.75, QUARTERS[3]),
        // De part et d'autre du coin.
        (0.04, 0.04, QUARTERS[0]),
        (-0.04, -0.04, BACKGROUND),
        (0.96, 0.96, QUARTERS[3]),
        (1.04, 1.04, BACKGROUND),
    ] {
        let [x, y] = at(u, v);
        let color = screen.at(x, y);
        assert!(
            screen.is(x, y, expected),
            "{projection:?}, {id:?}, ({u}, {v}) en ({x}, {y}) : {color:?}"
        );
    }
}

#[test]
fn what_is_off_the_map_is_not_drawn() {
    // L'Antarctique, puis une ligne de Marseille vers lui.
    let far = VectorData {
        points: vec![[55.5, -75.1]],
        polygons: vec![vec![ring(55.0, -76.0, 56.0, -75.0)]],
        ..VectorData::default()
    };
    let placer = Placer::new(Crs::WGS_84, Projection::Lambert93);
    assert!(
        LayerMesh::new(&far, None, &placer)
            .unwrap()
            .bounds
            .is_none()
    );
    let line = VectorData {
        lines: vec![vec![[5.4, 43.3], [55.5, -75.1]]],
        ..far
    };
    assert!(
        LayerMesh::new(&line, None, &placer)
            .unwrap()
            .bounds
            .is_some()
    );
}

/// Une densité de points qui comptent chacun pour un, du bleu au rouge.
fn heat(points: &[[f64; 2]], radius: f32) -> Heat {
    let points: Vec<_> = points.iter().map(|point| (*point, 1.0)).collect();
    let placer = Placer::new(Crs::WGS_84, Projection::WebMercator);
    Heat {
        density: Arc::new(Density::new(&points, false, &placer)),
        radius,
        intensity: 1.0,
        ramp: Arc::new(vec![[0, 0, 255], [255, 0, 0]]),
        shown: false,
    }
}

/// Vingt points au même endroit, à gauche, et cinq autres à droite.
fn two_heaps() -> VectorData {
    let mut data = VectorData::default();
    for rank in 0..25 {
        data.points.push([if rank < 20 { -2.0 } else { 2.0 }, 0.0]);
        data.close_feature();
    }
    data
}

#[test]
fn heat_shows_where_points_gather() {
    let Some(mut gpu) = Gpu::new() else { return };
    let data = two_heaps();
    gpu.add_layer(&data, RED);
    gpu.background = [0; 3];
    gpu.layers[0].heat = Some(heat(&data.points, 40.0));
    let camera = above(0.0, 0.0, 6.0);
    let draw = |gpu: &mut Gpu| gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[]);
    let image = draw(&mut gpu);
    // Un degré mesure 45,5 pixels.
    let [strong, weak] = [149, 331].map(|x| image.at(x, 160));
    assert!(
        strong[0] > 230 && strong[2] < 40,
        "le plus dense : {strong:?}"
    );
    assert!(weak[2] > weak[0] + 60, "quatre fois moins : {weak:?}");
    // Les points eux-mêmes ne se voient plus, et rien ne se voit au-delà du rayon.
    assert!(image.is(240, 160, [0; 3]) && image.is(149, 115, [0; 3]));
    // La couleur baisse régulièrement en s'éloignant du centre.
    let row: Vec<u8> = (149..185).map(|x| image.at(x, 160)[0]).collect();
    assert!(row.windows(2).all(|pair| pair[1] <= pair[0]), "{row:?}");
    // De tous les côtés : l'image à part est bien à la même échelle que l'écran.
    let around = [(129, 160), (169, 160), (149, 140), (149, 180)].map(|(x, y)| image.at(x, y)[0]);
    let gap = around.iter().max().unwrap() - around.iter().min().unwrap();
    assert!(gap < 25, "{around:?}");

    // Se déplacer ne change pas les couleurs, même quand le plus dense n'est plus à l'écran.
    let away = above(5.0, 0.0, 6.0);
    let moved = gpu.draw_from(&away, SIZE, LOGICAL, &[], &[]).at(103, 160);
    assert!(
        moved[2].abs_diff(weak[2]) < 12,
        "{moved:?} au lieu de {weak:?}"
    );

    // Une plus forte intensité, et les points par-dessus.
    if let Some(heat) = &mut gpu.layers[0].heat {
        (heat.intensity, heat.shown) = (4.0, true);
    }
    let image = draw(&mut gpu);
    assert!(image.is(331, 160, RED), "{:?}", image.at(331, 160));
    let around = image.at(343, 160);
    assert!(around[0] > 120 && around[0] > around[2], "{around:?}");
}

#[test]
fn a_faded_heat_lets_the_map_through() {
    let Some(mut gpu) = Gpu::new() else { return };
    let data = two_heaps();
    gpu.add_layer(&data, RED);
    gpu.layers[0].heat = Some(heat(&data.points, 40.0));
    let camera = above(0.0, 0.0, 6.0);
    let mut at = |opacity: u8| {
        gpu.layers[0].opacity = opacity;
        gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[]).at(149, 160)
    };
    let [full, half, none] = [100, 50, 0].map(&mut at);
    assert_eq!(none, BACKGROUND);
    assert!(full[1] < half[1] && half[1] < none[1], "{full:?} {half:?}");
}

/// Une densité remplace aussi des polygones, sauf si l'on demande à les voir.
#[test]
fn heat_replaces_polygons_unless_they_are_shown() {
    let Some(mut gpu) = Gpu::new() else { return };
    let mut data = VectorData {
        polygons: vec![vec![ring(-2.0, -2.0, 2.0, 2.0)]],
        ..VectorData::default()
    };
    data.close_feature();
    gpu.add_layer(&data, RED);
    gpu.layers[0].style.fill_opacity = 100;
    gpu.layers[0].heat = Some(heat(&[[0.0, 0.0]], 40.0));
    let camera = above(0.0, 0.0, 6.0);
    // Un degré mesure 45,5 pixels : le bord du carré est à 91 du centre, bien après la tache.
    let (center, side) = ([240, 160], [310, 160]);
    let image = gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[]);
    let spot = image.at(center[0], center[1]);
    // Le fond se devine sous la tache.
    assert!(spot[0] > 240 && spot[1] < 100, "{spot:?}");
    assert!(image.is(side[0], side[1], BACKGROUND));
    if let Some(heat) = &mut gpu.layers[0].heat {
        heat.shown = true;
    }
    let image = gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[]);
    assert!([center, side].iter().all(|[x, y]| image.is(*x, *y, RED)));
}

/// En 3D, une tache s'écrase au loin : sa couleur reste la même.
#[test]
fn heat_stays_on_the_ground_in_3d() {
    let Some(mut gpu) = Gpu::new() else { return };
    let data = VectorData {
        points: vec![[0.0, 0.0], [0.0, 6.0]],
        ..VectorData::default()
    };
    gpu.add_layer(&data, RED);
    gpu.background = [0; 3];
    gpu.layers[0].heat = Some(heat(&data.points, 40.0));
    let camera = Camera {
        pitch: 1.0,
        ..above(0.0, 0.0, 6.0)
    };
    let image = gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[]);
    let lit = |x: u32, y: u32| image.at(x, y)[0] > 60;
    let wide = (0..SIZE.0).filter(|x| lit(*x, 160)).count();
    let high = (120..SIZE.1).filter(|y| lit(240, *y)).count();
    assert!(wide > 40 && high * 10 < wide * 7, "{wide} sur {high}");
    let far = (0..120).map(|y| image.at(240, y)[0]).max().unwrap();
    assert!(far > 200, "au loin : {far}");
}

/// Un nom au milieu de l'image, bleu cerné de vert.
fn named(text: &'static str) -> LayerLabels {
    let data = VectorData {
        points: vec![[0.0, 0.0]],
        ..VectorData::default()
    };
    named_on(data, text)
}

fn named_on(mut data: VectorData, text: &'static str) -> LayerLabels {
    data.close_feature();
    let placer = Placer::new(Crs::WGS_84, Projection::WebMercator);
    let anchors = Anchors::new(&data, &seats(&data, Crs::WGS_84), &Choice::ALL, &placer);
    LayerLabels {
        layer: 0,
        style: LabelStyle {
            font: FAMILY.into(),
            face: Face {
                weight: 700,
                italic: false,
                width: 5,
            },
            size: 40.0,
            color: [0, 0, 255],
            halo: [0, 255, 0],
            halo_width: 4.0,
            side: Side::Over,
            fits: false,
            line_side: Side::Over,
            curved: true,
            repeated: false,
            zooms: [0.0, 20.0],
        },
        anchors: Arc::new(anchors),
        wording: Wording(Arc::new(|_| text.into())),
        symbols: Symbols {
            points: Span::All(0.0),
            lines: Span::All(2.0),
        },
        shapes: Shapes {
            data: Arc::new(data),
            crs: Crs::WGS_84,
        },
    }
}

/// Rectangle des pixels qui ont une couleur : ouest, nord, est, sud.
fn extent(image: &Image, has: impl Fn([u8; 3]) -> bool) -> Option<[u32; 4]> {
    let all = (0..SIZE.1).flat_map(|y| (0..SIZE.0).map(move |x| (x, y)));
    let seen = all.filter(|(x, y)| has(image.at(*x, *y)));
    seen.fold(None, |extent, (x, y)| {
        let [w, n, e, s] = extent.unwrap_or([x, y, x, y]);
        Some([w.min(x), n.min(y), e.max(x), s.max(y)])
    })
}

/// Un nom reste droit et de la même taille, que la carte tourne ou s'incline.
#[test]
fn a_name_stands_upright_with_its_outline() {
    let Some(mut gpu) = Gpu::new() else { return };
    gpu.background = [0; 3];
    let mut namer = Namer::new();
    let flat = above(0.0, 0.0, 6.0);
    let cameras = [
        flat,
        Camera {
            bearing: 1.0,
            pitch: 0.9,
            ..flat
        },
    ];
    let [width, height] = LOGICAL;
    let view = Viewport {
        width,
        height,
        scale: 1.0,
    };
    let mut show = |gpu: &mut Gpu, camera: Camera, layers: Vec<LayerLabels>, fading: bool| {
        let naming = namer.name(Request {
            camera,
            view,
            layers,
        });
        let Gpu {
            device,
            queue,
            renderer,
            ..
        } = gpu;
        renderer.show_names(device, queue, naming, fading);
        gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[])
    };
    let blue = |[r, g, b]: [u8; 3]| b > 200 && r < 60 && g < 60;
    let green = |[r, g, b]: [u8; 3]| g > 200 && r < 60 && b < 60;
    let extents = cameras.map(|camera| {
        let image = show(&mut gpu, camera, vec![named("HHHH")], false);
        assert!(!gpu.renderer.is_fading());
        [extent(&image, blue), extent(&image, green)].map(Option::unwrap)
    });
    let [[ink, halo], turned] = extents;
    assert!(ink[2] - ink[0] > 2 * (ink[3] - ink[1]), "couché : {ink:?}");
    let middle = [(ink[0] + ink[2]) / 2, (ink[1] + ink[3]) / 2];
    assert!(
        middle[0].abs_diff(240) <= 1 && middle[1].abs_diff(160) <= 2,
        "{middle:?}"
    );
    // Le contour déborde de quatre pixels, de chaque côté.
    for side in 0..4 {
        let beyond = ink[side].abs_diff(halo[side]);
        assert!((3..=5).contains(&beyond), "{ink:?} dans {halo:?}");
    }
    let same = |a: [u32; 4], b: [u32; 4]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 1);
    assert!(same(ink, turned[0]) && same(halo, turned[1]), "{turned:?}");

    // Sans étiquettes, il n'en reste rien : aussitôt, ou en douceur.
    let image = show(&mut gpu, flat, Vec::new(), false);
    assert_eq!(extent(&image, |color| color != [0; 3]), None);
    show(&mut gpu, flat, vec![named("H")], true);
    assert!(gpu.renderer.is_fading());
}

/// Le long d'une ligne, un nom se couche avec elle, et la suit entre deux choix.
#[test]
fn a_name_lies_along_its_line() {
    let Some(mut gpu) = Gpu::new() else { return };
    gpu.background = [0; 3];
    let line = VectorData {
        lines: vec![vec![[0.0, -8.0], [0.0, 8.0]]],
        ..VectorData::default()
    };
    let [width, height] = LOGICAL;
    let request = Request {
        camera: above(0.0, 0.0, 6.0),
        view: Viewport {
            width,
            height,
            scale: 1.0,
        },
        layers: vec![named_on(line, "HHHH")],
    };
    let naming = Namer::new().name(request.clone());
    assert_eq!(naming.names.len(), 1);
    gpu.renderer
        .show_names(&gpu.device, &gpu.queue, naming, false);
    let blue = |[r, g, b]: [u8; 3]| b > 200 && r < 60 && g < 60;
    let mut ink = |camera: Camera| {
        let image = gpu.draw_from(&camera, SIZE, LOGICAL, &[], &[]);
        extent(&image, blue).unwrap()
    };
    let sizes = |[w, n, e, s]: [u32; 4]| [e - w, s - n];
    let upright = ink(request.camera);
    let [across, down] = sizes(upright);
    assert!(down > 2 * across, "debout : {upright:?}");
    let middle = [0, 1].map(|k| (upright[k] + upright[k + 2]) / 2);
    assert!(
        middle[0].abs_diff(240) <= 1 && middle[1].abs_diff(160) <= 1,
        "{middle:?}"
    );
    // La carte tourne d'un quart de tour : il se couche, sans qu'on ait refait de choix.
    let turned = ink(Camera {
        bearing: PI / 2.0,
        ..request.camera
    });
    let [length, tall] = sizes(turned);
    assert!(
        length.abs_diff(down) <= 1 && tall.abs_diff(across) <= 1,
        "{turned:?}"
    );
}

/// Une image en ligne a sa place parmi les couches, et son opacité.
#[test]
fn images_lie_between_the_layers() {
    let Some(mut gpu) = Gpu::new() else { return };
    const BLUE: [u8; 3] = [30, 60, 200];
    let (green, white) = ([40, 160, 90], [255; 3]);
    // Une large couche rouge, puis une petite couche bleue au milieu.
    let square = |half: f64| VectorData {
        polygons: vec![vec![ring(-half, -half, half, half)]],
        ..VectorData::default()
    };
    gpu.add_layer(&square(60.0), RED);
    gpu.add_layer(&square(10.0), BLUE);
    for layer in &mut gpu.layers {
        (layer.style.fill_opacity, layer.style.outline_width) = (100, 0.0);
    }
    let camera = above(0.0, 0.0, 1.0);
    let id = TileId::new(0, 0, 0);
    // Le fond et l'autre service ont chacun leur image pour la même tuile.
    gpu.add_from(BASE, id, [white; 4]);
    gpu.add_from(7, id, [green; 4]);
    gpu.filter = TileFilter::Soft;
    let view = Viewport {
        width: LOGICAL[0],
        height: LOGICAL[1],
        scale: 1.0,
    };
    let tiling = Tiling {
        zooms: [0, 0],
        ..Tiling::default()
    };
    let tiles = camera.visible_tiles(view, &tiling, &mut TileShapes::default());
    let mut colors = |above: usize, opacity: u8| {
        let images = DrawnImages {
            tiles: Tiles {
                source: 7,
                visible: &tiles,
            },
            above,
            opacity,
        };
        let image = gpu.draw_with(&camera, SIZE, LOGICAL, (&tiles, &[]), &[images]);
        // Au milieu, sur la couche bleue ; à côté, sur la rouge.
        [image.at(240, 160), image.at(290, 160)]
    };
    let near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 2);
    for (above, expected) in [(0, [BLUE, RED]), (1, [BLUE, green]), (2, [green, green])] {
        let found = colors(above, 100);
        let same = found.iter().zip(expected).all(|(a, b)| near(*a, b));
        assert!(same, "au-dessus de {above} : {found:?}");
    }
    // À moitié transparente, elle laisse voir la couche rouge, et pas la bleue, qui est dessus.
    let [blue, mixed] = colors(1, 50);
    assert!(near(blue, BLUE), "{blue:?}");
    assert!(mixed[0] > 120 && mixed[1] > 80, "{mixed:?}");
    // Invisible, elle ne change rien.
    assert!(near(colors(1, 0)[1], RED));
    gpu.renderer.forget_tiles(7);
    assert!(!gpu.renderer.has_tile(7, id) && gpu.renderer.has_tile(BASE, id));
}
