//! Couches ouvertes par l'utilisateur : lecture hors du fil de rendu, et liste pour l'interface.

use std::ffi::OsStr;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use gisele_core::crs::{Crs, Placer};
use gisele_core::layer::{GeometryKind, VectorData};
use gisele_core::projection::Projection;
use gisele_io::{
    Contents, Dataset, EXTENSIONS, ReadError, Table, read_file, read_table, without_companions,
};
use gisele_render::LayerMesh;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

use crate::groups::LayerGroup;
use crate::map_view::{MapView, Message, USUAL_FILL};

/// Couleurs données aux couches à leur ouverture, dans l'ordre : les catégories de
/// `design/source/directions.mjs`, les plus soutenues d'abord.
const COLORS: [[u8; 3]; 8] = [
    [0xd5, 0x95, 0x30],
    [0x35, 0x76, 0x85],
    [0x94, 0x42, 0x2d],
    [0x79, 0x87, 0x4b],
    [0x63, 0x3a, 0x40],
    [0x85, 0xba, 0xba],
    [0xdd, 0xb5, 0x9b],
    [0xe4, 0xdb, 0x87],
];

/// Réglage d'opacité d'une couche qu'on vient d'ouvrir, en pour cent. Au-delà, les polygones se
/// remplissent jusqu'à cacher la carte ; les points et les traits la cachent déjà.
fn usual_opacity(kind: GeometryKind) -> u8 {
    match kind {
        GeometryKind::Points | GeometryKind::Lines => 100,
        GeometryKind::Polygons | GeometryKind::Mixed => 80,
    }
}

/// Ce que l'interface sait d'une couche.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerInfo {
    pub id: u32,
    pub name: String,
    pub color: [u8; 3],
    pub kind: GeometryKind,
    pub features: usize,
    pub visible: bool,
    /// Réglage du panneau, en pour cent. À 100, on ne voit rien derrière.
    pub opacity: u8,
    /// Groupe dont elle fait partie.
    pub group: Option<u32>,
    /// Code EPSG de ses coordonnées.
    pub crs: u16,
    /// Rien de la couche ne tient sur la carte, dans la projection en cours.
    pub off_map: bool,
    /// Géométries dans leur système d'origine, partagées avec les copies de la couche.
    #[serde(skip)]
    data: Arc<VectorData>,
}

impl LayerInfo {
    /// Opacité de la couche entière, puis de l'intérieur de ses polygones, en pour cent.
    pub fn look(&self) -> (u8, u8) {
        let share = |part: u8, whole: u8, of: u8| {
            let (part, whole, of) = (u32::from(part), u32::from(whole), u32::from(of));
            ((part * of + whole / 2) / whole) as u8
        };
        let usual = usual_opacity(self.kind);
        if self.opacity <= usual {
            return (share(self.opacity, usual, 100), USUAL_FILL);
        }
        let filled = share(self.opacity - usual, 100 - usual, 100 - USUAL_FILL);
        (100, USUAL_FILL + filled)
    }
}

/// Fichier lu, dont il faut demander le système de coordonnées.
#[derive(Debug, Clone, Serialize)]
pub struct UnplacedFile {
    pub id: u32,
    pub file: String,
    #[serde(skip)]
    name: String,
    #[serde(skip)]
    data: Arc<VectorData>,
}

/// Fichier à plusieurs couches : il faut demander lesquelles ouvrir.
#[derive(Debug, Clone, Serialize)]
pub struct FileChoice {
    pub id: u32,
    pub file: String,
    pub tables: Vec<Table>,
    #[serde(skip)]
    path: PathBuf,
}

/// Système de coordonnées proposé par l'interface.
#[derive(Debug, Clone, Serialize)]
pub struct CrsInfo {
    pub code: u16,
    pub name: String,
}

impl From<Crs> for CrsInfo {
    fn from(crs: Crs) -> Self {
        Self {
            code: crs.code(),
            name: crs.name(),
        }
    }
}

/// Ce que l'on sait du système d'une couche, ou d'un fichier en attente.
#[derive(Debug, Clone, Default, Serialize)]
pub struct CrsHints {
    current: Option<CrsInfo>,
    suggested: Vec<CrsInfo>,
}

/// Liste envoyée à l'interface à chaque changement.
#[derive(Debug, Clone, Default, Serialize)]
pub struct LayerList {
    /// De bas en haut, comme elles sont dessinées.
    pub layers: Vec<LayerInfo>,
    /// Sans ordre : c'est celui de leurs couches qui compte.
    pub groups: Vec<LayerGroup>,
    /// Fichiers à lire et couches à replacer, en attente ou en cours.
    pub loading: usize,
    /// Fichiers dont il faut demander le système de coordonnées.
    pub unplaced: Vec<UnplacedFile>,
    /// Fichiers dont il faut demander quelles couches ouvrir.
    pub choices: Vec<FileChoice>,
}

#[derive(Default)]
pub struct Layers {
    list: Mutex<LayerList>,
    /// Prochain identifiant. Celui d'une couche retirée ne sert plus jamais.
    next_id: AtomicU32,
    /// Un seul travail à la fois : l'ordre des couches et la mémoire restent maîtrisés.
    /// Contient la projection dans laquelle les couches sont placées.
    work: Mutex<Projection>,
    /// Dernière projection demandée, pour ignorer celles qu'elle remplace.
    wanted: Mutex<Projection>,
}

/// Fichier qui n'a pas pu être ouvert. L'interface traduit le code.
#[derive(Debug, Clone, Serialize)]
struct LayerError {
    file: String,
    code: &'static str,
}

/// Prépare les géométries d'une couche pour la carte. Des données très abîmées ne doivent pas
/// laisser l'attente affichée pour toujours.
fn prepare(data: &VectorData, crs: Crs, map: Projection) -> Result<LayerMesh, &'static str> {
    let work = || LayerMesh::new(data, &Placer::new(crs, map)).ok_or("too_large");
    catch_unwind(AssertUnwindSafe(work)).unwrap_or(Err("content"))
}

fn report(app: &AppHandle, file: String, code: &'static str) {
    let _ = app.emit("layer-error", LayerError { file, code });
}

impl Layers {
    pub fn list(&self) -> LayerList {
        self.list.lock().unwrap().clone()
    }

    /// La carte ne se cadre que sur les premières couches ouvertes : ensuite, la vue de
    /// l'utilisateur ne bouge plus toute seule.
    fn none_yet(&self) -> bool {
        self.list.lock().unwrap().layers.is_empty()
    }

    /// Modifie la liste, puis prévient la carte et l'interface.
    fn change<T>(&self, app: &AppHandle, change: impl FnOnce(&mut LayerList) -> T) -> T {
        let (result, list) = {
            let mut list = self.list.lock().unwrap();
            let result = change(&mut list);
            let placed = list.placed();
            app.state::<MapView>().send(Message::ArrangeLayers(placed));
            (result, list.clone())
        };
        let _ = app.emit("layers-changed", list);
        result
    }

    /// Système actuel d'une couche, et systèmes probables d'après ses coordonnées.
    pub fn crs_hints(&self, id: u32) -> CrsHints {
        let LayerList {
            layers, unplaced, ..
        } = self.list();
        let layer = layers.into_iter().find(|l| l.id == id);
        let current = layer.as_ref().and_then(|l| Crs::from_code(l.crs));
        let waiting = unplaced.into_iter().find(|f| f.id == id);
        let data = layer.map(|l| l.data).or(waiting.map(|f| f.data));
        let suggested = data.map(|data| Crs::suggest(data.positions()));
        CrsHints {
            current: current.map(CrsInfo::from),
            suggested: suggested.into_iter().flatten().map(CrsInfo::from).collect(),
        }
    }

    fn new_id(&self) -> u32 {
        self.next_id.fetch_add(1, Ordering::Relaxed)
    }

    /// Renomme une couche ou un groupe.
    pub fn rename(&self, app: &AppHandle, id: u32, name: &str) {
        self.change(app, |list| list.rename(id, name));
    }

    /// `name` : nom de la copie, déjà traduit. Renvoie son identifiant.
    pub fn duplicate(&self, app: &AppHandle, id: u32, name: String) -> Option<u32> {
        let copy = self.new_id();
        self.change(app, |list| {
            list.duplicate(id, copy, name).then(|| {
                app.state::<MapView>()
                    .send(Message::DuplicateLayer { id, copy });
                copy
            })
        })
    }

    /// Retire de la carte une couche, ou un groupe avec ses couches. Les fichiers ne sont pas
    /// touchés.
    pub fn remove(&self, app: &AppHandle, id: u32) {
        self.change(app, |list| {
            for layer in list.remove(id) {
                app.state::<MapView>().send(Message::RemoveLayer(layer));
            }
        });
    }

    /// Change l'ordre de dessin d'une couche, et son groupe. `to` : voir [`LayerList::move_layer`].
    pub fn move_layer(&self, app: &AppHandle, id: u32, group: Option<u32>, to: usize) {
        self.change(app, |list| list.move_layer(id, group, to));
    }

    pub fn move_group(&self, app: &AppHandle, id: u32, to: usize) {
        self.change(app, |list| list.move_group(id, to));
    }

    /// Montre ou cache une couche ou un groupe.
    pub fn set_visible(&self, app: &AppHandle, id: u32, visible: bool) {
        self.change(app, |list| list.set_visible(id, visible));
    }

    /// `opacity` : en pour cent.
    pub fn set_opacity(&self, app: &AppHandle, id: u32, opacity: u8) {
        self.change(app, |list| list.set_opacity(id, opacity));
    }

    /// Ajoute une couche à un groupe.
    pub fn join(&self, app: &AppHandle, id: u32, group: u32) {
        self.change(app, |list| list.join(id, group));
    }

    /// Crée un groupe autour d'une couche. `name` : son nom, déjà traduit. Renvoie son
    /// identifiant.
    pub fn wrap(&self, app: &AppHandle, id: u32, name: String) -> Option<u32> {
        let group = self.new_id();
        self.change(app, |list| list.wrap(id, group, name).then_some(group))
    }

    pub fn ungroup(&self, app: &AppHandle, id: u32) {
        self.change(app, |list| list.ungroup(id));
    }

    /// Déplie ou replie un groupe dans le panneau.
    pub fn set_open(&self, app: &AppHandle, id: u32, open: bool) {
        self.change(app, |list| list.set_open(id, open));
    }
}

/// Travail long, à l'écart du fil principal et de celui du rendu. `work` reçoit la projection
/// des couches, qu'il peut changer.
fn in_background(
    app: AppHandle,
    steps: usize,
    work: impl FnOnce(&AppHandle, &Layers, &mut Projection) + Send + 'static,
) {
    thread::spawn(move || {
        let layers = app.state::<Layers>();
        layers.change(&app, |list| list.loading += steps);
        let mut projection = layers.work.lock().unwrap();
        work(&app, &layers, &mut projection);
    });
}

/// Des données très abîmées ne doivent pas arrêter la lecture des fichiers suivants.
fn guard<T>(read: impl FnOnce() -> Result<T, ReadError>) -> Result<T, &'static str> {
    let read = catch_unwind(AssertUnwindSafe(read));
    read.map_or(Err("content"), |read| read.map_err(ReadError::code))
}

/// Lit des fichiers et les ajoute à la carte.
pub fn open(app: AppHandle, paths: Vec<PathBuf>) {
    let paths = without_companions(paths);
    if paths.is_empty() {
        return;
    }
    in_background(app, paths.len(), move |app, layers, projection| {
        let zoom = layers.none_yet();
        let mut added = Vec::new();
        for path in paths {
            let text = |part: Option<&OsStr>| part.unwrap_or_default().to_string_lossy().into();
            let file: String = text(path.file_name());
            match guard(|| read_file(&path)) {
                Ok(Contents::Layer(dataset)) => {
                    let name = text(path.file_stem());
                    added.extend(receive(app, layers, file, name, dataset, *projection));
                }
                Ok(Contents::Tables(tables)) => {
                    let choice = FileChoice {
                        id: layers.new_id(),
                        file,
                        tables,
                        path,
                    };
                    layers.change(app, |list| list.choices.push(choice));
                }
                Err(code) => report(app, file, code),
            }
            layers.change(app, |list| list.loading -= 1);
        }
        show(app, added, zoom);
    });
}

/// Réponse à la question posée pour un fichier à plusieurs couches. `ranks` : rangs des couches
/// à ouvrir. Aucun : on abandonne le fichier.
pub fn open_tables(app: AppHandle, id: u32, ranks: &[usize]) {
    let layers = app.state::<Layers>();
    let choice = layers.change(&app, |list| {
        let rank = list.choices.iter().position(|c| c.id == id)?;
        Some(list.choices.remove(rank))
    });
    let Some(FileChoice {
        file, tables, path, ..
    }) = choice
    else {
        return;
    };
    let chosen = drawing_order(tables, ranks);
    if chosen.is_empty() {
        return;
    }
    in_background(app.clone(), chosen.len(), move |app, layers, projection| {
        let zoom = layers.none_yet();
        let mut added = Vec::new();
        for table in chosen {
            let label = format!("{file}, {}", table.name);
            match guard(|| read_table(&path, &table)) {
                Ok(dataset) => {
                    let projection = *projection;
                    added.extend(receive(app, layers, label, table.name, dataset, projection));
                }
                Err(code) => report(app, label, code),
            }
            layers.change(app, |list| list.loading -= 1);
        }
        show(app, added, zoom);
    });
}

/// Couches choisies, de bas en haut : les polygones cacheraient les lignes et les points.
fn drawing_order(tables: Vec<Table>, ranks: &[usize]) -> Vec<Table> {
    let mut chosen: Vec<Table> = tables
        .into_iter()
        .enumerate()
        .filter(|(rank, _)| ranks.contains(rank))
        .map(|(_, table)| table)
        .collect();
    chosen.sort_by_key(|table| match table.kind {
        Some(GeometryKind::Polygons) => 0,
        Some(GeometryKind::Mixed) | None => 1,
        Some(GeometryKind::Lines) => 2,
        Some(GeometryKind::Points) => 3,
    });
    chosen
}

/// Ajoute une couche lue, ou demande son système de coordonnées. `file` : ce qu'un message en dira.
fn receive(
    app: &AppHandle,
    layers: &Layers,
    file: String,
    name: String,
    dataset: Dataset,
    projection: Projection,
) -> Option<u32> {
    let read = UnplacedFile {
        id: layers.new_id(),
        file,
        name,
        data: Arc::new(dataset.data),
    };
    match dataset.crs {
        Some(crs) => add(app, layers, read, crs, projection),
        None => {
            layers.change(app, |list| list.unplaced.push(read));
            None
        }
    }
}

/// Réponse à la question posée pour un fichier sans système connu. `None` : on l'abandonne.
pub fn place_file(app: AppHandle, id: u32, crs: Option<Crs>) {
    let layers = app.state::<Layers>();
    let file = layers.change(&app, |list| {
        let rank = list.unplaced.iter().position(|f| f.id == id)?;
        Some(list.unplaced.remove(rank))
    });
    if let Some((file, crs)) = file.zip(crs) {
        in_background(app.clone(), 1, move |app, layers, projection| {
            let zoom = layers.none_yet();
            let added = add(app, layers, file, crs, *projection);
            layers.change(app, |list| list.loading -= 1);
            show(app, added.into_iter().collect(), zoom);
        });
    }
}

/// Corrige le système d'une couche mal placée. Le fichier n'est pas modifié.
pub fn set_crs(app: AppHandle, id: u32, crs: Crs) {
    in_background(app, 1, move |app, layers, projection| {
        let layer = layers.list().layers.into_iter().find(|l| l.id == id);
        if let Some(layer) = layer {
            match prepare(&layer.data, crs, *projection) {
                Ok(mesh) => layers.change(app, |list| {
                    if let Some(rank) = list.rank(id) {
                        list.layers[rank].crs = crs.code();
                        list.layers[rank].off_map = mesh.bounds.is_none();
                        let message = Message::ReplaceLayer { id, mesh };
                        app.state::<MapView>().send(message);
                    }
                }),
                Err(code) => report(app, layer.name, code),
            }
        }
        layers.change(app, |list| list.loading -= 1);
        show(app, vec![id], true);
    });
}

/// Change la projection de la carte : toutes les couches sont replacées, puis montrées d'un coup.
pub fn set_projection(app: AppHandle, projection: Projection) {
    *app.state::<Layers>().wanted.lock().unwrap() = projection;
    in_background(app, 1, |app, layers, current| {
        let projection = *layers.wanted.lock().unwrap();
        if projection != *current {
            match reproject(app, layers, projection) {
                Ok(()) => *current = projection,
                Err((name, code)) => report(app, name, code),
            }
        }
        layers.change(app, |list| list.loading -= 1);
    });
}

fn reproject(
    app: &AppHandle,
    layers: &Layers,
    projection: Projection,
) -> Result<(), (String, &'static str)> {
    // Une couche et ses copies partagent leurs géométries : un seul calcul suffit.
    let same = |a: &LayerInfo, b: &LayerInfo| Arc::ptr_eq(&a.data, &b.data) && a.crs == b.crs;
    let mut models: Vec<LayerInfo> = Vec::new();
    for layer in layers.list().layers {
        if !models.iter().any(|model| same(model, &layer)) {
            models.push(layer);
        }
    }
    let mut meshes: Vec<(Vec<u32>, LayerMesh)> = Vec::new();
    for model in &models {
        let crs = Crs::from_code(model.crs).ok_or((model.name.clone(), "content"))?;
        let mesh = prepare(&model.data, crs, projection);
        meshes.push((Vec::new(), mesh.map_err(|code| (model.name.clone(), code))?));
    }
    layers.change(app, |list| {
        // Des couches ont pu être copiées ou retirées pendant le calcul.
        for layer in &mut list.layers {
            if let Some(rank) = models.iter().position(|model| same(model, layer)) {
                meshes[rank].0.push(layer.id);
                layer.off_map = meshes[rank].1.bounds.is_none();
            }
        }
        app.state::<MapView>()
            .send(Message::SetProjection { projection, meshes });
    });
    Ok(())
}

/// Couches ajoutées ou replacées : l'interface choisit la dernière et, avec `zoom`, cadre la carte.
/// Elle connaît la place prise par ses panneaux.
#[derive(Debug, Clone, Serialize)]
struct Added {
    ids: Vec<u32>,
    zoom: bool,
}

fn show(app: &AppHandle, ids: Vec<u32>, zoom: bool) {
    if !ids.is_empty() {
        let _ = app.emit("layers-added", Added { ids, zoom });
    }
}

fn add(
    app: &AppHandle,
    layers: &Layers,
    file: UnplacedFile,
    crs: Crs,
    projection: Projection,
) -> Option<u32> {
    let mesh = match prepare(&file.data, crs, projection) {
        Ok(mesh) => mesh,
        Err(code) => {
            report(app, file.file, code);
            return None;
        }
    };
    let UnplacedFile { id, name, data, .. } = file;
    let color = COLORS[id as usize % COLORS.len()];
    layers.change(app, |list| {
        list.layers.push(LayerInfo {
            id,
            name,
            color,
            kind: data.kind()?,
            features: data.features,
            visible: true,
            opacity: usual_opacity(data.kind()?),
            group: None,
            crs: crs.code(),
            off_map: mesh.bounds.is_none(),
            data,
        });
        app.state::<MapView>()
            .send(Message::AddLayer { id, color, mesh });
        Some(id)
    })
}

/// Ouvre la fenêtre de choix de fichier du système. `filter` : nom du type de fichier, déjà traduit.
pub fn choose(window: &WebviewWindow, title: String, filter: String) {
    let chosen = rfd::FileDialog::new()
        .set_parent(window)
        .set_title(title)
        .add_filter(filter, &EXTENSIONS)
        .pick_files();
    open(window.app_handle().clone(), chosen.unwrap_or_default());
}

#[cfg(test)]
pub mod tests {
    use super::*;

    fn layer(id: u32, name: &str) -> LayerInfo {
        LayerInfo {
            id,
            name: name.into(),
            color: COLORS[0],
            kind: GeometryKind::Polygons,
            features: 151,
            visible: true,
            opacity: 100,
            group: None,
            crs: 2154,
            off_map: false,
            data: Arc::default(),
        }
    }

    pub fn list(names: &[&str]) -> LayerList {
        let layers = names.iter().zip(0..).map(|(name, id)| layer(id, name));
        LayerList {
            layers: layers.collect(),
            ..LayerList::default()
        }
    }

    fn table(name: &str, kind: Option<GeometryKind>) -> Table {
        Table {
            name: name.into(),
            kind,
            features: 3,
        }
    }

    #[test]
    fn small_shapes_are_drawn_above_large_ones() {
        let tables = [
            ("arbres", Some(GeometryKind::Points)),
            ("bourgs", Some(GeometryKind::Polygons)),
            ("croquis", None),
            ("routes", Some(GeometryKind::Lines)),
            ("zones", Some(GeometryKind::Polygons)),
        ];
        let opened = |ranks: &[usize]| {
            let tables = tables.iter().map(|(name, kind)| table(name, *kind));
            let chosen = drawing_order(tables.collect(), ranks);
            chosen.into_iter().map(|t| t.name).collect::<Vec<_>>()
        };
        let all = ["bourgs", "zones", "croquis", "routes", "arbres"];
        assert_eq!(opened(&[0, 1, 2, 3, 4]), all);
        assert_eq!(opened(&[3, 0, 42]), ["routes", "arbres"]);
        assert!(opened(&[]).is_empty());
    }

    #[test]
    fn full_opacity_hides_what_is_behind() {
        let look = |kind, opacity| {
            LayerInfo {
                kind,
                opacity,
                ..layer(0, "a")
            }
            .look()
        };
        let polygons = |opacity| look(GeometryKind::Polygons, opacity);
        assert_eq!(usual_opacity(GeometryKind::Polygons), 80);
        assert_eq!(polygons(80), (100, USUAL_FILL), "à l'ouverture");
        assert_eq!(polygons(100), (100, 100), "pleine");
        assert_eq!(polygons(90), (100, 78));
        assert_eq!(polygons(40), (50, USUAL_FILL));
        assert_eq!(polygons(0).0, 0, "invisible");
        for opacity in 1..=100 {
            let (before, after) = (polygons(opacity - 1), polygons(opacity));
            assert!(after > before, "chaque pas se voit : {opacity} %");
        }
        // Rien à remplir : pleins dès l'ouverture, et tout le curseur sert.
        for kind in [GeometryKind::Points, GeometryKind::Lines] {
            assert_eq!(usual_opacity(kind), 100);
            assert_eq!(look(kind, 100).0, 100);
            assert_eq!(look(kind, 80).0, 80);
        }
    }

    /// L'interface lit ces champs par leur nom : ce test fige le contrat.
    #[test]
    fn the_list_matches_what_the_interface_reads() {
        let list = LayerList {
            layers: vec![LayerInfo {
                group: Some(3),
                ..layer(0, "communes")
            }],
            groups: vec![LayerGroup {
                id: 3,
                name: "limites".into(),
                visible: true,
                open: false,
            }],
            loading: 1,
            unplaced: vec![UnplacedFile {
                id: 1,
                file: "cc44.geojson".into(),
                name: "cc44".into(),
                data: Arc::default(),
            }],
            choices: vec![FileChoice {
                id: 2,
                file: "ville.gpkg".into(),
                tables: vec![
                    table("rues", Some(GeometryKind::Lines)),
                    table("divers", None),
                ],
                path: PathBuf::new(),
            }],
        };
        let expected = r#"{"layers":[{"id":0,"name":"communes","color":[213,149,48],"kind":"polygons","features":151,"visible":true,"opacity":100,"group":3,"crs":2154,"offMap":false}],"groups":[{"id":3,"name":"limites","visible":true,"open":false}],"loading":1,"unplaced":[{"id":1,"file":"cc44.geojson"}],"choices":[{"id":2,"file":"ville.gpkg","tables":[{"name":"rues","kind":"lines","features":3},{"name":"divers","kind":null,"features":3}]}]}"#;
        assert_eq!(serde_json::to_string(&list).unwrap(), expected);
    }
}
