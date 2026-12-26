//! Couches ouvertes par l'utilisateur : lecture hors du fil de rendu, et liste pour l'interface.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread;

use gisele_core::layer::{GeometryKind, WorldBounds};
use gisele_io::{EXTENSIONS, read_file};
use gisele_render::LayerMesh;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

use crate::map_view::{MapView, Message};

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

/// Ce que l'interface sait d'une couche.
#[derive(Debug, Clone, Serialize)]
pub struct LayerInfo {
    pub id: u32,
    pub name: String,
    pub color: [u8; 3],
    pub kind: GeometryKind,
    pub features: usize,
}

/// Liste envoyée à l'interface à chaque changement.
#[derive(Debug, Clone, Default, Serialize)]
pub struct LayerList {
    /// De bas en haut, comme elles sont dessinées.
    pub layers: Vec<LayerInfo>,
    /// Fichiers en attente ou en cours de lecture.
    pub loading: usize,
}

#[derive(Default)]
pub struct Layers {
    list: Mutex<LayerList>,
    /// Une seule lecture à la fois : l'ordre des couches et la mémoire restent maîtrisés.
    reading: Mutex<()>,
}

/// Fichier qui n'a pas pu être ouvert. L'interface traduit le code.
#[derive(Debug, Clone, Serialize)]
struct LayerError {
    file: String,
    code: &'static str,
}

struct Loaded {
    kind: GeometryKind,
    features: usize,
    bounds: WorldBounds,
    mesh: LayerMesh,
}

fn load(path: &Path) -> Result<Loaded, &'static str> {
    let data = read_file(path).map_err(|e| e.code())?;
    let (kind, bounds) = data.kind().zip(data.world_bounds()).ok_or("empty")?;
    Ok(Loaded {
        kind,
        features: data.features,
        bounds,
        mesh: LayerMesh::new(&data).ok_or("too_large")?,
    })
}

impl Layers {
    pub fn list(&self) -> LayerList {
        self.list.lock().unwrap().clone()
    }

    /// Modifie la liste, puis prévient l'interface.
    fn change<T>(&self, app: &AppHandle, change: impl FnOnce(&mut LayerList) -> T) -> T {
        let (result, list) = {
            let mut list = self.list.lock().unwrap();
            (change(&mut list), list.clone())
        };
        let _ = app.emit("layers-changed", list);
        result
    }
}

/// Lit des fichiers en arrière-plan et les ajoute à la carte.
pub fn open(app: AppHandle, paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    thread::spawn(move || {
        let layers = app.state::<Layers>();
        layers.change(&app, |list| list.loading += paths.len());
        let _one_at_a_time = layers.reading.lock().unwrap();
        let mut added = Vec::new();
        for path in &paths {
            // Un fichier très abîmé ne doit pas laisser l'attente affichée pour toujours.
            let loaded = catch_unwind(AssertUnwindSafe(|| load(path))).unwrap_or(Err("content"));
            match loaded {
                Ok(loaded) => added.push(add(&app, &layers, path, loaded)),
                Err(code) => {
                    let file = path.file_name().unwrap_or_default().to_string_lossy();
                    let error = LayerError {
                        file: file.into_owned(),
                        code,
                    };
                    let _ = app.emit("layer-error", error);
                }
            }
            layers.change(&app, |list| list.loading -= 1);
        }
        // L'interface connaît la place prise par ses panneaux : c'est elle qui demande le cadrage.
        if !added.is_empty() {
            let _ = app.emit("layers-added", added);
        }
    });
}

fn add(app: &AppHandle, layers: &Layers, path: &Path, loaded: Loaded) -> u32 {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    layers.change(app, |list| {
        // Aucune couche ne peut être retirée pour l'instant : le rang suffit comme identifiant.
        let rank = list.layers.len();
        let id = rank as u32;
        let color = COLORS[rank % COLORS.len()];
        app.state::<MapView>().send(Message::AddLayer {
            id,
            color,
            bounds: loaded.bounds,
            mesh: loaded.mesh,
        });
        list.layers.push(LayerInfo {
            id,
            name: name.into_owned(),
            color,
            kind: loaded.kind,
            features: loaded.features,
        });
        id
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
mod tests {
    use super::*;

    /// L'interface lit ces champs par leur nom : ce test fige le contrat.
    #[test]
    fn the_list_matches_what_the_interface_reads() {
        let list = LayerList {
            layers: vec![LayerInfo {
                id: 0,
                name: "communes".into(),
                color: COLORS[0],
                kind: GeometryKind::Polygons,
                features: 151,
            }],
            loading: 1,
        };
        let expected = r#"{"layers":[{"id":0,"name":"communes","color":[213,149,48],"kind":"polygons","features":151}],"loading":1}"#;
        assert_eq!(serde_json::to_string(&list).unwrap(), expected);
    }
}
