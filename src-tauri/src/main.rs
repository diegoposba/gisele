// Pas de console derrière la fenêtre dans la version livrée sous Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bivariate;
mod categories;
mod choropleth;
mod csv;
mod downloads;
mod filters;
mod groups;
mod h3;
mod heat;
mod history;
mod imagery;
mod joins;
mod labels;
mod layers;
mod legend;
mod map_view;
mod measure;
mod points;
mod project;
mod selection;
mod services;
mod session;
mod size;
mod table;

use std::path::PathBuf;

use bivariate::Manner;
use categories::Page;
use choropleth::{Measure, Plan};
use csv::Preview;
use downloads::Downloads;
use filters::Refusal;
use gisele_core::AppInfo;
use gisele_core::crs::Crs;
use gisele_core::hexagons::Statistic;
use gisele_core::projection::Projection;
use gisele_core::style::LayerStyle;
use gisele_io::{Column, ColumnSummary, CsvSettings, Field, HttpFetcher, Points, Rule};
use h3::{Cell, Grid};
use heat::{Spreading, Weight};
use joins::{Fields, Junction, Trial};
use labels::{Font, Labels, Words};
use layers::{CrsHints, CrsInfo, LayerList, Layers};
use legend::{Entry, Look};
use map_view::{Basemap, Gesture, MapView, Message, RenderStats, USER_AGENT};
use measure::{Memory, Recorder, Summary};
use selection::Picked;
use serde::{Deserialize, Serialize};
use services::{Connection, Draft, Known, Named, Services, Side, Spot, SystemVault};
use session::{ProjectInfo, SavePrompt, Session};
use size::{Ground, Scale};
use table::{Rows, Seen, Sort, Survey};
use tauri::ipc::Response;
use tauri::menu::{Menu, MenuItemBuilder, MenuItemKind};
use tauri::{AppHandle, DragDropEvent, Emitter, Manager, Theme, WebviewWindow, WindowEvent, Wry};

/// « Quitter » du menu macOS.
const QUIT: &str = "quit";

#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo::current()
}

/// Mesures du rendu, pour l'interface qui arrive après la première image.
#[tauri::command]
fn render_stats(view: tauri::State<'_, MapView>) -> RenderStats {
    view.stats.lock().unwrap().clone()
}

/// Déplacement et zoom à la souris.
#[tauri::command]
fn map_gesture(gesture: Gesture, view: tauri::State<'_, MapView>) {
    view.send(Message::Gesture(gesture));
}

/// Position du curseur en pixels logiques, ou rien s'il a quitté la carte.
#[tauri::command]
fn map_cursor(position: [f64; 2], view: tauri::State<'_, MapView>) {
    view.send(Message::Cursor(position));
}

#[tauri::command]
fn reset_view(view: tauri::State<'_, MapView>) {
    view.send(Message::ResetView);
}

#[tauri::command]
fn show_basemap(basemap: Basemap, app: AppHandle, layers: tauri::State<'_, Layers>) {
    layers.show_basemap(&app, basemap);
}

/// Service dont l'interface parle.
#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Which {
    /// Celui que l'utilisateur a choisi pour le fond de carte.
    Basemap,
    Connection(u32),
    /// Couche d'un service.
    Offer {
        connection: u32,
        layer: String,
        style: Option<String>,
    },
    /// Une de celles que l'utilisateur a épinglées.
    Pin {
        connection: u32,
        layer: String,
    },
    /// Celui d'une couche d'images.
    Layer(u32),
}

impl Which {
    fn find(&self, app: &AppHandle) -> Result<Named, &'static str> {
        let found = match self {
            Self::Basemap => match app.state::<Layers>().list().basemap {
                Some(Basemap::Service(own)) => Some(*own),
                _ => None,
            },
            Self::Connection(id) => app.state::<Services>().get(*id),
            Self::Offer {
                connection,
                layer,
                style,
            } => app
                .state::<Services>()
                .offered(*connection, layer, style.as_deref()),
            Self::Pin { connection, layer } => app.state::<Services>().pinned(*connection, layer),
            Self::Layer(id) => app.state::<Layers>().layer(*id).and_then(|layer| {
                Some(Named {
                    name: layer.name,
                    service: layer.images?.service,
                })
            }),
        };
        found.ok_or("service_gone")
    }
}

/// Centre de la carte, où demander les aperçus.
fn spot(app: &AppHandle) -> Spot {
    let camera = app.state::<MapView>().camera().map(|(camera, _)| camera);
    let camera = camera.unwrap_or_default();
    Spot {
        place: camera.projection.lon_lat(camera.center).unwrap_or_default(),
        zoom: camera.zoom,
    }
}

#[tauri::command]
fn connections(services: tauri::State<'_, Services>) -> Vec<Connection> {
    services.list()
}

/// Retire les clés d'une adresse que l'utilisateur écrit, pour que la page ne les montre plus.
#[tauri::command]
fn hide_keys(address: &str) -> (String, Vec<Option<String>>) {
    gisele_io::address::split(address)
}

/// Enregistre une connexion. `test` : seulement si elle répond. Le réseau et le coffre du système
/// peuvent faire attendre.
#[tauri::command(async)]
fn save_connection(draft: Draft, test: bool, app: AppHandle) -> Result<Connection, &'static str> {
    let at = test.then(|| spot(&app));
    let saved = app.state::<Services>().save(&draft, at)?;
    app.state::<Layers>().reopen(&app);
    Ok(saved)
}

/// Clés et mot de passe d'une connexion, que l'utilisateur demande à voir.
#[tauri::command(async)]
fn reveal_connection(id: u32, app: AppHandle) -> Option<(Vec<String>, Option<String>)> {
    app.state::<Services>().reveal(id)
}

/// Garde une connexion parmi les fonds de carte, ou l'en retire.
#[tauri::command]
fn pin_connection(id: u32, pinned: bool, services: tauri::State<'_, Services>) {
    services.pin(id, pinned);
}

/// Couches d'un service entier. `again` : les lui redemander. La réponse peut se faire attendre.
#[tauri::command(async)]
fn service_layers(
    id: u32,
    side: Side,
    again: bool,
    app: AppHandle,
) -> Result<Response, &'static str> {
    let listed = app.state::<Services>().layers(id, side, again)?;
    let text = serde_json::to_string(&listed.glimpses()).map_err(|_| "service_list")?;
    Ok(Response::new(text))
}

/// Partie du monde que montre la carte, en degrés : ouest, sud, est, nord.
fn zone_in_view(app: &AppHandle) -> Option<[f64; 4]> {
    const STEPS: i32 = 12;
    let (camera, view) = app.state::<MapView>().camera()?;
    let along = |size: f64| (0..=STEPS).map(move |k| size * f64::from(k) / f64::from(STEPS));
    // En biais, ou en Lambert 93, ses bords ne sont ni droits ni parallèles.
    let spots = along(view.width).flat_map(|x| along(view.height).map(move |y| [x, y]));
    let places = spots.filter_map(|spot| camera.lon_lat_at(view, spot));
    places.fold(None, |all: Option<[f64; 4]>, (lon, lat)| {
        let [west, south, east, north] = all.unwrap_or([lon, lat, lon, lat]);
        Some([west.min(lon), south.min(lat), east.max(lon), north.max(lat)])
    })
}

/// Ce qu'il faut demander à un service. Une zone que l'on ne connaît pas n'est pas toute la couche.
fn asked_zone(app: &AppHandle, zone: bool) -> Result<Option<[f64; 4]>, &'static str> {
    match zone_in_view(app) {
        _ if !zone => Ok(None),
        None => Err("service_empty"),
        found => Ok(found),
    }
}

/// Nombre d'entités d'une couche de service. `zone` : seulement dans la partie visible de la carte.
/// `None` : le service ne sait pas le dire.
#[tauri::command(async)]
fn count_features(
    connection: u32,
    layer: &str,
    zone: bool,
    app: AppHandle,
) -> Result<Option<usize>, &'static str> {
    let services = app.state::<Services>();
    let zone = asked_zone(&app, zone)?;
    let (_, remote) = services
        .features(connection, layer, zone)
        .ok_or("service_gone")?;
    services.count(&remote)
}

/// Télécharge une couche de service, puis l'ajoute à la carte.
#[tauri::command(async)]
fn add_features(
    connection: u32,
    layer: &str,
    zone: bool,
    app: AppHandle,
) -> Result<(), &'static str> {
    let zone = asked_zone(&app, zone)?;
    let found = app.state::<Services>().features(connection, layer, zone);
    let (name, remote) = found.ok_or("service_gone")?;
    downloads::add(app, name, remote);
    Ok(())
}

#[tauri::command]
fn stop_download(id: u32, downloads: tauri::State<'_, Downloads>) {
    downloads.stop(id);
}

/// Redemande à son service les données d'une couche. `zone` : celles de la partie visible de la
/// carte, au lieu des mêmes.
#[tauri::command]
fn renew_features(id: u32, zone: bool, app: AppHandle) {
    match asked_zone(&app, zone) {
        Ok(None) => downloads::renew(app, id, None),
        Ok(zone) => downloads::renew(app, id, Some(zone)),
        Err(code) => {
            if let Some(layer) = app.state::<Layers>().layer(id) {
                layers::report(&app, layer.name, code);
            }
        }
    }
}

/// Garde une couche d'un service parmi les fonds de carte, ou l'en retire.
#[tauri::command(async)]
fn pin_layer(id: u32, layer: &str, style: Option<&str>, pinned: bool, app: AppHandle) {
    app.state::<Services>().pin_layer(id, layer, style, pinned);
}

#[tauri::command(async)]
fn remove_connection(id: u32, app: AppHandle) {
    app.state::<Services>().remove(id);
    app.state::<Layers>().reopen(&app);
}

/// Ajoute les connexions d'un fichier XML que l'utilisateur choisit. Renvoie leur nombre, ou `None`
/// s'il renonce.
#[tauri::command(async)]
fn import_connections(
    title: String,
    filter: String,
    window: WebviewWindow,
) -> Result<Option<usize>, &'static str> {
    let chosen = rfd::FileDialog::new()
        .set_parent(&window)
        .set_title(title)
        .add_filter(filter, &["xml"])
        .pick_file();
    let Some(path) = chosen else {
        return Ok(None);
    };
    let text = std::fs::read_to_string(path).map_err(|_| "service_file")?;
    let app = window.app_handle();
    let count = app.state::<Services>().import(&text)?;
    app.state::<Layers>().reopen(app);
    Ok(Some(count))
}

/// Une image d'un service, autour du centre de la carte.
#[tauri::command(async)]
fn service_preview(which: Which, app: AppHandle) -> Result<Response, &'static str> {
    let services = app.state::<Services>();
    let service = which.find(&app)?.service;
    let Known::Open(online) = services.learn(&service) else {
        return Err("service_key");
    };
    let image = services.preview(&online, spot(&app).in_region(service.region))?;
    Ok(Response::new(image))
}

/// Image de la légende d'un service.
#[tauri::command(async)]
fn service_legend(which: Which, app: AppHandle) -> Result<Response, &'static str> {
    let service = which.find(&app)?.service;
    app.state::<Services>().legend(&service).map(Response::new)
}

/// Demande au service d'une couche d'images ce qu'il y a à un endroit du monde de la carte.
#[tauri::command(async)]
fn ask_images(
    layer: u32,
    place: [f64; 2],
    app: AppHandle,
) -> Result<Vec<Vec<Field>>, &'static str> {
    let (camera, _) = app.state::<MapView>().camera().ok_or("content")?;
    let images = app
        .state::<Layers>()
        .layer(layer)
        .and_then(|layer| layer.images);
    let online = images
        .and_then(|images| images.online)
        .ok_or("service_key")?;
    let online = online.on(camera.projection);
    match camera.place_in(&online.tiling, place) {
        Some(at) => app.state::<Services>().identify(&online, at),
        None => Ok(Vec::new()),
    }
}

#[tauri::command]
fn select_place(
    layer: u32,
    place: [f64; 2],
    layers: tauri::State<'_, Layers>,
    view: tauri::State<'_, MapView>,
) {
    layers.select_place(&view, layer, place);
}

/// Montre une couche d'images dans un autre style de son service.
#[tauri::command]
fn set_images_style(id: u32, style: &str, app: AppHandle, layers: tauri::State<'_, Layers>) {
    layers.set_images_style(&app, id, style);
}

/// Ajoute les images d'un service à la carte.
#[tauri::command]
fn add_images(which: Which, app: AppHandle) -> Result<(), &'static str> {
    let own = which.find(&app)?;
    app.state::<Layers>().add_images(&app, own);
    Ok(())
}

/// Fait d'un service le fond de carte.
#[tauri::command]
fn show_service(which: Which, app: AppHandle) -> Result<(), &'static str> {
    let basemap = Basemap::Service(which.find(&app)?.into());
    app.state::<Layers>().show_basemap(&app, basemap);
    Ok(())
}

/// Accorde la carte au thème affiché par la page.
#[tauri::command]
fn set_map_dark(dark: bool, view: tauri::State<'_, MapView>) {
    view.send(Message::SetDark(dark));
}

/// Rotation et inclinaison à la souris. `anchor` : point de l'écran autour duquel tourner.
#[tauri::command]
fn map_turn(dx: f64, dy: f64, anchor: [f64; 2], at: Option<f64>, view: tauri::State<'_, MapView>) {
    view.send(Message::Turn { dx, dy, anchor, at });
}

#[tauri::command]
fn show_3d(show: bool, anchor: [f64; 2], view: tauri::State<'_, MapView>) {
    view.send(Message::Show3d { show, anchor });
}

#[tauri::command]
fn north_up(anchor: [f64; 2], view: tauri::State<'_, MapView>) {
    view.send(Message::NorthUp { anchor });
}

/// Amène une coordonnée du système de la carte sous un point de l'écran.
#[tauri::command]
fn go_to(axis: usize, value: f64, anchor: [f64; 2], view: tauri::State<'_, MapView>) {
    view.send(Message::GoTo {
        axis,
        value,
        anchor,
    });
}

#[tauri::command]
fn show_demo(anchor: [f64; 2], view: tauri::State<'_, MapView>) {
    view.send(Message::ShowDemo { anchor });
}

/// Liste des couches, pour l'interface qui arrive après leur ouverture.
#[tauri::command]
fn layer_list(layers: tauri::State<'_, Layers>) -> LayerList {
    layers.list()
}

/// Hors du fil principal : la fenêtre de choix bloque jusqu'à la réponse.
#[tauri::command(async)]
fn choose_layers(title: String, filter: String, window: WebviewWindow) {
    layers::choose(&window, title, filter);
}

/// Cadre la carte sur des couches. `area` : zone libre de l'écran (gauche, haut, droite, bas).
#[tauri::command]
fn show_layers(ids: Vec<u32>, area: [f64; 4], view: tauri::State<'_, MapView>) {
    view.send(Message::ShowLayers { ids, area });
}

// Les commandes qui suivent, jusqu'à `set_layer_visible`, valent aussi pour un groupe de couches.

#[tauri::command]
fn rename_layer(id: u32, name: String, app: AppHandle, layers: tauri::State<'_, Layers>) {
    layers.rename(&app, id, &name);
}

#[tauri::command]
fn remove_layers(ids: Vec<u32>, app: AppHandle, layers: tauri::State<'_, Layers>) {
    layers.remove(&app, &ids);
}

#[tauri::command]
fn set_layer_visible(id: u32, visible: bool, app: AppHandle, layers: tauri::State<'_, Layers>) {
    layers.set_visible(&app, id, visible);
}

#[tauri::command]
fn duplicate_layer(
    id: u32,
    name: String,
    app: AppHandle,
    layers: tauri::State<'_, Layers>,
) -> Option<u32> {
    layers.duplicate(&app, id, name)
}

#[tauri::command]
fn set_layer_opacity(id: u32, opacity: u8, app: AppHandle, layers: tauri::State<'_, Layers>) {
    layers.set_opacity(&app, id, opacity);
}

#[tauri::command]
fn set_layer_style(id: u32, style: LayerStyle, app: AppHandle, layers: tauri::State<'_, Layers>) {
    layers.set_style(&app, id, style);
}

/// Change le type de représentation d'une couche. Les réglages des autres types restent.
#[tauri::command]
fn set_look(id: u32, look: Look, app: AppHandle, layers: tauri::State<'_, Layers>) {
    layers.set_look(&app, id, look);
}

/// Champs d'une couche, avec ceux de ses tableaux, ou un code d'erreur.
#[tauri::command(async)]
fn layer_fields(id: u32, layers: tauri::State<'_, Layers>) -> Result<Vec<Column>, &'static str> {
    let layer = layers.layer(id).ok_or("content")?;
    layers::guard(|| layer.attributes.columns())
}

/// Donne une couleur à chaque valeur d'un champ, ou un code d'erreur.
#[tauri::command(async)]
fn sort_by(id: u32, field: &str, app: AppHandle) -> Result<(), &'static str> {
    app.state::<Layers>().sort_by(&app, id, field)
}

/// Une partie des catégories d'une couche : celles que contient `search`, à partir de `skip`.
#[tauri::command(async)]
fn category_page(
    layer: u32,
    search: &str,
    skip: usize,
    count: usize,
    layers: tauri::State<'_, Layers>,
) -> Result<Page, &'static str> {
    let categories = layers.layer(layer).and_then(|layer| layer.categories);
    Ok(categories.ok_or("content")?.page(search, skip, count))
}

/// Donne à une couche une couleur d'après un nombre, ou un code d'erreur.
#[tauri::command(async)]
fn grade_by(id: u32, measure: Measure, app: AppHandle) -> Result<(), &'static str> {
    app.state::<Layers>().measure(&app, id, measure)
}

/// Change la méthode des classes d'une choroplèthe ou d'hexagones, d'après `look`, ou ses réglages.
#[tauri::command(async)]
fn set_classes(id: u32, look: Look, plan: Plan, app: AppHandle) -> Result<(), &'static str> {
    app.state::<Layers>().plan(&app, id, look, plan)
}

/// `limits` : entre les classes, ou les bouts d'un dégradé. `look` : comme pour [`set_classes`].
#[tauri::command]
fn set_limits(
    id: u32,
    look: Look,
    limits: Vec<f64>,
    app: AppHandle,
    layers: tauri::State<'_, Layers>,
) {
    layers.set_limits(&app, id, look, limits);
}

/// Colore une couche d'après deux nombres, ou donne un code d'erreur.
#[tauri::command(async)]
fn cross_by(id: u32, measures: [Measure; 2], app: AppHandle) -> Result<(), &'static str> {
    app.state::<Layers>().cross(&app, id, measures)
}

/// `side` : classes de chaque nombre. `manners` : façon de classer l'un, puis l'autre.
#[tauri::command(async)]
fn set_grid(
    id: u32,
    side: usize,
    manners: [Manner; 2],
    app: AppHandle,
) -> Result<(), &'static str> {
    app.state::<Layers>().rearrange(&app, id, side, manners)
}

/// Donne à chaque entité d'une couche une taille d'après un nombre, ou un code d'erreur.
#[tauri::command(async)]
fn size_by(id: u32, measure: Measure, app: AppHandle) -> Result<(), &'static str> {
    app.state::<Layers>().size_by(&app, id, measure)
}

/// `scale` : la plus grande taille et l'aspect des cercles. `ground` : les polygones dessous.
#[tauri::command]
fn set_scale(
    id: u32,
    scale: Scale,
    ground: Ground,
    app: AppHandle,
    layers: tauri::State<'_, Layers>,
) {
    layers.set_scale(&app, id, scale, ground);
}

/// `look` : type dont les tailles d'une couche prennent les couleurs. `Simple` : les leurs.
#[tauri::command]
fn set_size_color(id: u32, look: Look, app: AppHandle, layers: tauri::State<'_, Layers>) {
    layers.set_size_color(&app, id, look);
}

/// `weight` : ce que compte chaque entité d'une densité. `None` : un.
#[tauri::command]
fn set_heat_weight(
    id: u32,
    weight: Option<Weight>,
    app: AppHandle,
    layers: tauri::State<'_, Layers>,
) {
    layers.set_heat_weight(&app, id, weight);
}

/// Rayon et intensité d'une densité, et si ses entités se voient.
#[tauri::command]
fn set_spreading(id: u32, spreading: Spreading, app: AppHandle, layers: tauri::State<'_, Layers>) {
    layers.set_spreading(&app, id, spreading);
}

/// Étiquettes d'une couche : leur champ, leur aspect, et si elles se voient.
#[tauri::command]
fn set_labels(id: u32, labels: Labels, app: AppHandle, layers: tauri::State<'_, Layers>) {
    layers.set_labels(&app, id, labels);
}

/// Façon d'écrire les nombres, « oui » et « non » dans les étiquettes.
#[tauri::command]
fn set_words(words: Words, app: AppHandle, layers: tauri::State<'_, Layers>) {
    layers.set_words(&app, words);
}

/// Polices des étiquettes : celles de Gisèle, puis celles de l'ordinateur.
#[tauri::command(async)]
fn fonts() -> Vec<Font> {
    labels::fonts()
}

/// Taille et aspect des hexagones d'une couche, et si ses entités se voient.
#[tauri::command]
fn set_hexagons(id: u32, grid: Grid, app: AppHandle, layers: tauri::State<'_, Layers>) {
    layers.set_grid(&app, id, grid);
}

/// `value` : ce que donne chaque hexagone. `None` : son nombre d'entités.
#[tauri::command]
fn count_hexagons(
    id: u32,
    value: Option<Weight>,
    statistic: Statistic,
    app: AppHandle,
    layers: tauri::State<'_, Layers>,
) {
    layers.count_hexagons(&app, id, value, statistic);
}

/// `axis` : 0 pour le premier nombre, 1 pour le second.
#[tauri::command]
fn set_axis_limits(
    id: u32,
    axis: usize,
    limits: Vec<f64>,
    app: AppHandle,
    layers: tauri::State<'_, Layers>,
) {
    layers.set_axis_limits(&app, id, axis, limits);
}

/// Nomme un côté de la légende. `None` : le nom de son champ.
#[tauri::command]
fn set_axis_title(
    id: u32,
    axis: usize,
    title: Option<String>,
    app: AppHandle,
    layers: tauri::State<'_, Layers>,
) {
    layers.set_axis_title(&app, id, axis, title);
}

/// Change une ligne de la légende de ce type. `rank` : celui de sa valeur ou de sa classe. `None` :
/// les entités sans valeur.
#[tauri::command]
fn set_entry(
    id: u32,
    look: Look,
    rank: Option<u32>,
    entry: Entry,
    app: AppHandle,
    layers: tauri::State<'_, Layers>,
) {
    layers.set_entry(&app, id, look, rank, entry);
}

/// `from`, `to` : places dans la légende.
#[tauri::command]
fn move_category(
    id: u32,
    from: usize,
    to: usize,
    app: AppHandle,
    layers: tauri::State<'_, Layers>,
) {
    layers.move_category(&app, id, from, to);
}

#[tauri::command]
fn set_legend_title(
    id: u32,
    look: Look,
    title: Option<String>,
    app: AppHandle,
    layers: tauri::State<'_, Layers>,
) {
    layers.set_legend_title(&app, id, look, title);
}

#[tauri::command]
fn set_palette(
    id: u32,
    look: Look,
    palette: String,
    reversed: bool,
    app: AppHandle,
    layers: tauri::State<'_, Layers>,
) {
    layers.set_palette(&app, id, look, palette, reversed);
}

/// `same` : un seul contour, `color`, pour toute la légende.
#[tauri::command]
fn set_legend_outline(
    id: u32,
    look: Look,
    same: bool,
    color: [u8; 3],
    app: AppHandle,
    layers: tauri::State<'_, Layers>,
) {
    layers.set_outline(&app, id, look, same, color);
}

/// Change une couche de place, et de groupe. `to` : rang dans l'ordre de dessin, 0 tout en bas.
#[tauri::command]
fn move_layer(
    id: u32,
    group: Option<u32>,
    to: usize,
    app: AppHandle,
    layers: tauri::State<'_, Layers>,
) {
    layers.move_layer(&app, id, group, to);
}

/// Déplace un groupe entier. `to` : rang de sa couche du bas, les autres couches seules comptées.
#[tauri::command]
fn move_group(id: u32, to: usize, app: AppHandle, layers: tauri::State<'_, Layers>) {
    layers.move_group(&app, id, to);
}

#[tauri::command]
fn join_group(id: u32, group: u32, app: AppHandle, layers: tauri::State<'_, Layers>) {
    layers.join(&app, id, group);
}

/// Crée un groupe autour d'une couche, et renvoie son identifiant.
#[tauri::command]
fn new_group(
    id: u32,
    name: String,
    app: AppHandle,
    layers: tauri::State<'_, Layers>,
) -> Option<u32> {
    layers.wrap(&app, id, name)
}

#[tauri::command]
fn ungroup(id: u32, app: AppHandle, layers: tauri::State<'_, Layers>) {
    layers.ungroup(&app, id);
}

#[tauri::command]
fn open_group(id: u32, open: bool, app: AppHandle, layers: tauri::State<'_, Layers>) {
    layers.set_open(&app, id, open);
}

/// Annule la dernière action.
#[tauri::command]
fn undo(app: AppHandle) {
    layers::travel(app, true);
}

/// Rétablit la dernière action annulée.
#[tauri::command]
fn redo(app: AppHandle) {
    layers::travel(app, false);
}

/// Relit les fichiers de toutes les couches.
#[tauri::command]
fn refresh_layers(app: AppHandle) {
    layers::refresh(app);
}

/// Entités sous un point de l'écran.
#[tauri::command(async)]
fn pick_features(
    position: [f64; 2],
    layers: tauri::State<'_, Layers>,
    view: tauri::State<'_, MapView>,
) -> Option<Picked> {
    let (camera, viewport) = view.camera()?;
    Some(layers.list().pick(&camera, viewport, position))
}

/// Montre une entité sur la carte et donne ses attributs, ou un code d'erreur.
#[tauri::command(async)]
fn select_feature(
    layer: u32,
    feature: usize,
    place: [f64; 2],
    layers: tauri::State<'_, Layers>,
    view: tauri::State<'_, MapView>,
) -> Result<Vec<Field>, &'static str> {
    layers.select(&view, layer, feature, place)
}

/// Montre un hexagone sur la carte et donne ce qu'il contient, ou un code d'erreur.
#[tauri::command(async)]
fn select_hexagon(
    layer: u32,
    feature: usize,
    place: [f64; 2],
    layers: tauri::State<'_, Layers>,
    view: tauri::State<'_, MapView>,
) -> Result<Cell, &'static str> {
    layers.select_hexagon(&view, layer, feature, place)
}

/// Montre une entité choisie dans la table. Voir [`Layers::select_row`].
#[tauri::command(async)]
fn select_row(
    layer: u32,
    feature: usize,
    area: [f64; 4],
    zoom: bool,
    layers: tauri::State<'_, Layers>,
    view: tauri::State<'_, MapView>,
) -> Result<(), &'static str> {
    layers.select_row(&view, layer, feature, area, zoom)
}

/// Relève les rangées de la table d'une couche, ou renvoie un code d'erreur. `zones` : pour se
/// limiter aux entités visibles dans des zones de l'écran (gauche, haut, droite, bas).
#[tauri::command(async)]
fn survey_features(
    layer: u32,
    zones: Option<Vec<[f64; 4]>>,
    sort: Option<Sort>,
    layers: tauri::State<'_, Layers>,
    view: tauri::State<'_, MapView>,
    seen: tauri::State<'_, Seen>,
) -> Result<Survey, &'static str> {
    let list = layers.list();
    let visible = match zones {
        Some(zones) => {
            let (camera, viewport) = view.camera().ok_or("content")?;
            Some(list.seen(layer, &camera, viewport, &zones))
        }
        None => None,
    };
    let mut layers_of = list.layers.iter();
    let layer = layers_of.find(|l| l.id == layer).ok_or("content")?;
    let order = table::arrange(&layers.columns, layer, visible, sort.as_ref())?;
    Ok(match order {
        Some(order) => seen.keep(order),
        None => Survey {
            turn: None,
            count: layer.data.features,
        },
    })
}

/// Pose, change ou retire le filtre d'une colonne.
#[tauri::command]
fn set_filter(id: u32, column: String, rule: Option<Rule>, app: AppHandle) {
    app.state::<Layers>().set_filter(&app, id, &column, rule);
}

/// Pose, change ou retire la requête d'une couche, ou dit pourquoi elle ne se lit pas.
#[tauri::command(async)]
fn set_query(id: u32, query: Option<String>, app: AppHandle) -> Result<(), Refusal> {
    app.state::<Layers>().set_query(&app, id, query)
}

/// Retire tous les filtres d'une couche, et sa requête.
#[tauri::command]
fn clear_filters(id: u32, app: AppHandle) {
    app.state::<Layers>().clear_filters(&app, id);
}

/// Ce qu'une colonne propose de filtrer, ou un code d'erreur. `search` : texte cherché dans ses
/// valeurs. `skip` : nombre de valeurs que l'interface a déjà. `whole` : sans tenir compte des
/// filtres ni de la requête de la couche.
#[tauri::command(async)]
fn column_summary(
    layer: u32,
    column: &str,
    search: &str,
    skip: usize,
    whole: bool,
    layers: tauri::State<'_, Layers>,
) -> Result<ColumnSummary, &'static str> {
    let layer = layers.layer(layer).ok_or("content")?;
    layers.columns.summary(&layer, column, search, skip, whole)
}

/// Rangées de la table d'une couche, ou un code d'erreur. `turn` : voir [`Survey::turn`].
#[tauri::command(async)]
fn table_rows(
    layer: u32,
    turn: Option<u32>,
    start: usize,
    count: usize,
    layers: tauri::State<'_, Layers>,
    seen: tauri::State<'_, Seen>,
) -> Result<Rows, &'static str> {
    let layer = layers.layer(layer).ok_or("content")?;
    seen.rows(&layer, turn, start, count)
}

/// Place d'une entité dans un relevé, si elle y est.
#[tauri::command]
fn table_position(turn: u32, feature: usize, seen: tauri::State<'_, Seen>) -> Option<usize> {
    seen.position(turn, feature)
}

#[tauri::command]
fn unselect_feature(view: tauri::State<'_, MapView>) {
    view.send(Message::Unselect);
}

/// Projection de la carte, par son code EPSG. Les autres codes que ceux proposés sont ignorés.
#[tauri::command]
fn set_map_crs(code: u16, app: AppHandle) {
    if let Some(projection) = Projection::from_code(code) {
        layers::set_projection(app, projection);
    }
}

/// Corrige le système de coordonnées d'une couche.
#[tauri::command]
fn set_layer_crs(id: u32, code: u16, app: AppHandle) {
    if let Some(crs) = Crs::from_code(code) {
        layers::set_crs(app, id, crs);
    }
}

/// Système choisi pour un fichier en attente. Sans code, le fichier est abandonné.
#[tauri::command]
fn place_file(id: u32, code: Option<u16>, app: AppHandle) {
    layers::place_file(app, id, code.and_then(Crs::from_code));
}

/// Couches choisies dans un fichier qui en contient plusieurs, par leur rang dans la liste reçue.
#[tauri::command]
fn open_tables(id: u32, ranks: Vec<usize>, app: AppHandle) {
    layers::open_tables(app, id, &ranks);
}

/// Début d'un tableau CSV, lu avec ces réglages, ou un code d'erreur. Sans réglages : les siens.
#[tauri::command(async)]
fn csv_preview(
    id: u32,
    settings: Option<CsvSettings>,
    layers: tauri::State<'_, Layers>,
) -> Result<Preview, &'static str> {
    csv::preview(&layers.layer(id).ok_or("content")?, settings)
}

/// Change la façon de lire un tableau CSV.
#[tauri::command]
fn set_csv(id: u32, settings: CsvSettings, app: AppHandle) {
    layers::set_csv(app, id, settings);
}

/// Colonnes entre lesquelles choisir pour placer un tableau sur la carte, ou un code d'erreur.
#[tauri::command(async)]
fn point_columns(
    id: u32,
    layers: tauri::State<'_, Layers>,
) -> Result<points::Choices, &'static str> {
    points::choices(&layers.layer(id).ok_or("content")?)
}

/// Ce que donneraient deux colonnes, ou un code d'erreur.
#[tauri::command(async)]
fn try_points(
    id: u32,
    points: Points,
    layers: tauri::State<'_, Layers>,
) -> Result<points::Trial, &'static str> {
    points::try_points(&layers.layer(id).ok_or("content")?, &points)
}

/// Place les lignes d'un tableau sur la carte. Sans `points` : en refait un tableau.
#[tauri::command]
fn set_points(id: u32, points: Option<Points>, code: u16, app: AppHandle) {
    if let Some(crs) = Crs::from_code(code) {
        layers::set_points(app, id, points, crs);
    }
}

/// Champs entre lesquels choisir pour relier un tableau à une couche, ou un code d'erreur.
#[tauri::command(async)]
fn join_fields(
    id: u32,
    table: u32,
    layers: tauri::State<'_, Layers>,
) -> Result<Fields, &'static str> {
    joins::fields(&layers.list(), id, table)
}

/// Ce que donneraient deux champs, ou un code d'erreur.
#[tauri::command(async)]
fn try_join(
    id: u32,
    table: u32,
    field: &str,
    key: &str,
    layers: tauri::State<'_, Layers>,
) -> Result<Trial, &'static str> {
    joins::try_join(&layers.columns, &layers.list(), id, table, field, key)
}

/// Relie un tableau à une couche. Sans `how` : le délie.
#[tauri::command]
fn set_join(id: u32, table: u32, how: Option<Junction>, app: AppHandle) {
    app.state::<Layers>().set_join(&app, id, table, how);
}

/// Hors du fil principal : une grande couche demande de parcourir toutes ses positions.
#[tauri::command(async)]
fn crs_hints(id: u32, layers: tauri::State<'_, Layers>) -> CrsHints {
    layers.crs_hints(id)
}

#[tauri::command(async)]
fn search_crs(text: String) -> Vec<CrsInfo> {
    Crs::search(&text).into_iter().map(CrsInfo::from).collect()
}

/// Nom et état du projet en cours, pour l'interface qui arrive.
#[tauri::command]
fn project_info(app: AppHandle) -> ProjectInfo {
    session::info(&app)
}

// Les commandes qui suivent, jusqu'à `open_dropped`, remplacent le projet en cours sans rien
// demander : c'est à l'interface de proposer d'abord de l'enregistrer.

#[tauri::command]
fn new_project(app: AppHandle) {
    session::start_new(&app);
}

#[tauri::command(async)]
fn choose_project(title: String, filter: String, window: WebviewWindow) {
    session::choose(&window, &title, &filter);
}

#[tauri::command(async)]
fn open_recent(path: String, app: AppHandle) {
    session::open_recent(&app, &path);
}

#[tauri::command(async)]
fn open_dropped(app: AppHandle) {
    session::open_dropped(&app);
}

/// Enregistre le projet. Faux si l'utilisateur renonce, ou si l'écriture échoue.
#[tauri::command(async)]
fn save_project(elsewhere: bool, prompt: SavePrompt, window: WebviewWindow) -> bool {
    session::save(&window, elsewhere, &prompt)
}

/// Demande où se trouve le fichier d'une couche.
#[tauri::command(async)]
fn locate_file(id: u32, title: String, filter: String, window: WebviewWindow) {
    session::locate(&window, id, &title, &filter);
}

#[tauri::command]
fn set_title(title: String, window: WebviewWindow) -> Result<(), &'static str> {
    window.set_title(&title).map_err(|_| "set_title")
}

/// Ferme la fenêtre sans plus rien demander.
#[tauri::command]
fn close_window(window: WebviewWindow) -> Result<(), &'static str> {
    window.destroy().map_err(|_| "close_window")
}

/// Ce que l'on tient au-dessus de la fenêtre.
#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
enum Hovering {
    Layers,
    Project,
}

/// Fichiers glissés sur la fenêtre. Rust les reçoit du système, la page n'a pas accès au disque.
/// Un projet l'emporte sur les autres fichiers.
fn drag_drop(app: &AppHandle, event: &DragDropEvent) {
    let project = |paths: &[PathBuf]| {
        let is_project = |path: &&PathBuf| {
            let extension = path.extension().unwrap_or_default();
            extension.eq_ignore_ascii_case(project::EXTENSION)
        };
        paths.iter().find(is_project).cloned()
    };
    let hovering = match event {
        DragDropEvent::Enter { paths, .. } if paths.is_empty() => None,
        DragDropEvent::Enter { paths, .. } => Some(match project(paths) {
            Some(_) => Hovering::Project,
            None => Hovering::Layers,
        }),
        DragDropEvent::Drop { paths, .. } => {
            match project(paths) {
                Some(path) => session::drop_project(app, path),
                None => layers::open(app.clone(), paths.clone()),
            }
            None
        }
        DragDropEvent::Leave => None,
        _ => return,
    };
    let _ = app.emit("files-hovering", hovering);
}

/// Résultat d'une mesure, avec ce qu'il faut pour comparer deux machines.
#[derive(Serialize)]
struct Report {
    summary: Summary,
    memory: Memory,
    platform: String,
    version: &'static str,
    debug: bool,
}

/// Heure de Rust, pour que l'interface date ses gestes sur la même horloge.
#[tauri::command]
fn clock() -> f64 {
    measure::now_ms()
}

#[tauri::command]
fn measure_start(view: tauri::State<'_, MapView>) {
    *view.recorder.lock().unwrap() = Some(Recorder::default());
}

/// Hors du fil principal : lire la mémoire parcourt tous les programmes ouverts.
#[tauri::command(async)]
fn measure_stop(view: tauri::State<'_, MapView>) -> Report {
    let recorder = view.recorder.lock().unwrap().take();
    Report {
        summary: recorder.unwrap_or_default().summary(),
        memory: measure::memory(),
        platform: measure::platform(),
        version: env!("CARGO_PKG_VERSION"),
        debug: cfg!(debug_assertions),
    }
}

/// Accorde la barre de titre au thème choisi.
#[tauri::command]
fn set_theme(theme: Theme, window: WebviewWindow) -> Result<(), &'static str> {
    window.set_theme(Some(theme)).map_err(|_| "set_theme")
}

/// Source des images fournies d'office.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Credit {
    Osm,
    VersaTiles,
}

/// Ouvre la page de licence d'une source dans le navigateur. Les adresses sont fixées ici : la page
/// web ne peut pas en faire ouvrir une autre.
#[tauri::command]
fn open_credit(source: Credit) -> Result<(), &'static str> {
    let page = match source {
        Credit::Osm => "https://www.openstreetmap.org/copyright",
        Credit::VersaTiles => "https://versatiles.org/sources/",
    };
    tauri_plugin_opener::open_url(page, None::<&str>).map_err(|_| "open_link")
}

/// Menu habituel de Tauri, sauf « Quitter » : il arrêterait Gisèle sans parler du projet modifié.
/// Ici, il ferme la fenêtre, qui pose la question.
fn mac_menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let menu = Menu::default(app)?;
    let items = menu.items()?;
    let Some(own) = items.first().and_then(MenuItemKind::as_submenu) else {
        return Ok(menu);
    };
    let items = own.items()?;
    if let Some(quit) = items.last().and_then(MenuItemKind::as_predefined_menuitem) {
        let ours = MenuItemBuilder::with_id(QUIT, quit.text()?).accelerator("Cmd+Q");
        own.remove(quit)?;
        own.append(&ours.build(app)?)?;
    }
    Ok(menu)
}

fn main() {
    let mut builder = tauri::Builder::default();
    if cfg!(target_os = "macos") {
        builder = builder.menu(mac_menu).on_menu_event(|app, event| {
            if event.id() == QUIT
                && let Some(window) = app.get_webview_window("main")
            {
                let _ = window.close();
            }
        });
    }
    builder
        .setup(|app| {
            let window = app
                .get_webview_window("main")
                .expect("fenêtre principale absente");
            let cache = app.path().app_cache_dir()?.join("tuiles");
            let fetcher = HttpFetcher::new(USER_AGENT).ok();
            let connections = app.path().app_data_dir()?.join("connexions.json");
            let vault = Box::new(SystemVault::new());
            app.manage(Downloads::new(connections.with_file_name("copies")));
            app.manage(Services::new(connections, vault, fetcher.clone()));
            app.manage(Layers::default());
            let view = map_view::start(app.handle().clone(), window, cache, fetcher);
            let recents = app.path().app_data_dir()?.join("projets-recents.json");
            app.manage(Session::new(recents));
            app.manage(view);
            app.manage(Seen::default());
            Ok(())
        })
        .on_window_event(|window, event| {
            let (size, scale) = match event {
                WindowEvent::Resized(size) => (*size, window.scale_factor().unwrap_or(1.0)),
                WindowEvent::ScaleFactorChanged {
                    new_inner_size,
                    scale_factor,
                    ..
                } => (*new_inner_size, *scale_factor),
                WindowEvent::DragDrop(event) => {
                    return drag_drop(window.app_handle(), event);
                }
                WindowEvent::CloseRequested { api, .. } => {
                    if session::holds_window(window.app_handle()) {
                        api.prevent_close();
                    }
                    return;
                }
                _ => return,
            };
            if let Some(view) = window.try_state::<MapView>() {
                view.send(Message::Resize {
                    width: size.width,
                    height: size.height,
                    scale,
                });
            }
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            render_stats,
            map_gesture,
            map_cursor,
            reset_view,
            show_basemap,
            connections,
            hide_keys,
            save_connection,
            reveal_connection,
            pin_connection,
            service_layers,
            count_features,
            add_features,
            stop_download,
            renew_features,
            pin_layer,
            service_legend,
            ask_images,
            select_place,
            set_images_style,
            remove_connection,
            import_connections,
            service_preview,
            add_images,
            show_service,
            undo,
            redo,
            refresh_layers,
            set_map_dark,
            map_turn,
            show_3d,
            north_up,
            go_to,
            show_demo,
            layer_list,
            choose_layers,
            show_layers,
            rename_layer,
            duplicate_layer,
            remove_layers,
            set_layer_visible,
            set_layer_opacity,
            set_layer_style,
            set_look,
            layer_fields,
            sort_by,
            category_page,
            grade_by,
            set_classes,
            set_limits,
            cross_by,
            size_by,
            set_scale,
            set_size_color,
            set_heat_weight,
            set_spreading,
            set_labels,
            set_words,
            fonts,
            set_hexagons,
            count_hexagons,
            set_grid,
            set_axis_limits,
            set_axis_title,
            set_entry,
            move_category,
            set_legend_title,
            set_legend_outline,
            set_palette,
            move_layer,
            move_group,
            join_group,
            new_group,
            ungroup,
            open_group,
            pick_features,
            select_feature,
            select_hexagon,
            select_row,
            survey_features,
            set_filter,
            clear_filters,
            set_query,
            column_summary,
            table_rows,
            table_position,
            unselect_feature,
            set_map_crs,
            set_layer_crs,
            place_file,
            open_tables,
            csv_preview,
            set_csv,
            point_columns,
            try_points,
            set_points,
            join_fields,
            try_join,
            set_join,
            crs_hints,
            search_crs,
            project_info,
            new_project,
            choose_project,
            open_recent,
            open_dropped,
            save_project,
            locate_file,
            set_title,
            close_window,
            clock,
            measure_start,
            measure_stop,
            set_theme,
            open_credit
        ])
        .run(tauri::generate_context!())
        .expect("échec du démarrage de Gisèle");
}
