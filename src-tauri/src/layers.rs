//! Couches ouvertes par l'utilisateur : lecture hors du fil de rendu, et liste pour l'interface.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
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
    pub visible: bool,
}

/// Liste envoyée à l'interface à chaque changement.
#[derive(Debug, Clone, Default, Serialize)]
pub struct LayerList {
    /// De bas en haut, comme elles sont dessinées.
    pub layers: Vec<LayerInfo>,
    /// Fichiers en attente ou en cours de lecture.
    pub loading: usize,
}

/// Déplace un élément à un rang, compté une fois l'élément retiré. Au-delà de la fin : en dernier.
pub fn move_to<T>(items: &mut Vec<T>, from: usize, to: usize) {
    let item = items.remove(from);
    items.insert(to.min(items.len()), item);
}

impl LayerList {
    fn rank(&self, id: u32) -> Option<usize> {
        self.layers.iter().position(|layer| layer.id == id)
    }

    /// Un nom vide est ignoré : la couche garde le sien.
    fn rename(&mut self, id: u32, name: &str) {
        let name = name.trim();
        if let Some(rank) = self.rank(id)
            && !name.is_empty()
        {
            self.layers[rank].name = name.to_owned();
        }
    }

    /// Place la copie juste au-dessus de l'original. Faux si la couche n'existe plus.
    fn duplicate(&mut self, id: u32, copy: u32, name: String) -> bool {
        let Some(rank) = self.rank(id) else {
            return false;
        };
        let mut layer = self.layers[rank].clone();
        layer.id = copy;
        layer.name = name;
        self.layers.insert(rank + 1, layer);
        true
    }
}

#[derive(Default)]
pub struct Layers {
    list: Mutex<LayerList>,
    /// Prochain identifiant. Celui d'une couche retirée ne sert plus jamais.
    next_id: AtomicU32,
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

    fn new_id(&self) -> u32 {
        self.next_id.fetch_add(1, Ordering::Relaxed)
    }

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

    /// Retire une couche de la carte. Le fichier n'est pas touché.
    pub fn remove(&self, app: &AppHandle, id: u32) {
        self.change(app, |list| {
            list.layers.retain(|layer| layer.id != id);
            app.state::<MapView>().send(Message::RemoveLayer(id));
        });
    }

    /// Change l'ordre de dessin. `to` : nouveau rang, 0 tout en bas, juste au-dessus du fond de carte.
    pub fn reorder(&self, app: &AppHandle, id: u32, to: usize) {
        self.change(app, |list| {
            if let Some(from) = list.rank(id) {
                move_to(&mut list.layers, from, to);
                app.state::<MapView>().send(Message::MoveLayer { id, to });
            }
        });
    }

    pub fn set_visible(&self, app: &AppHandle, id: u32, visible: bool) {
        self.change(app, |list| {
            if let Some(rank) = list.rank(id) {
                list.layers[rank].visible = visible;
                let message = Message::SetLayerVisible { id, visible };
                app.state::<MapView>().send(message);
            }
        });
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
        let id = layers.new_id();
        let color = COLORS[id as usize % COLORS.len()];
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
            visible: true,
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

    fn layer(id: u32, name: &str) -> LayerInfo {
        LayerInfo {
            id,
            name: name.into(),
            color: COLORS[0],
            kind: GeometryKind::Polygons,
            features: 151,
            visible: true,
        }
    }

    fn list(names: &[&str]) -> LayerList {
        let layers = names.iter().zip(0..).map(|(name, id)| layer(id, name));
        LayerList {
            layers: layers.collect(),
            loading: 0,
        }
    }

    fn names(list: &LayerList) -> Vec<&str> {
        list.layers.iter().map(|l| l.name.as_str()).collect()
    }

    #[test]
    fn a_copy_sits_just_above_its_original() {
        let mut list = list(&["bas", "haut"]);
        list.layers[0].visible = false;
        assert!(list.duplicate(0, 7, "copie".into()));
        assert_eq!(names(&list), ["bas", "copie", "haut"]);
        assert_eq!(list.layers[1].id, 7);
        assert!(!list.layers[1].visible, "la copie reprend l'état");
        assert!(!list.duplicate(42, 8, "absente".into()));
        assert_eq!(list.layers.len(), 3);
    }

    #[test]
    fn a_layer_moves_up_and_down() {
        let moved = |from, to| {
            let mut items = vec!['a', 'b', 'c', 'd'];
            move_to(&mut items, from, to);
            items.into_iter().collect::<String>()
        };
        assert_eq!(moved(0, 2), "bcad", "vers le haut");
        assert_eq!(moved(3, 1), "adbc", "vers le bas");
        assert_eq!(moved(1, 1), "abcd", "sur place");
        assert_eq!(moved(0, 99), "bcda", "trop loin : en dernier");
    }

    #[test]
    fn a_blank_name_is_ignored() {
        let mut list = list(&["bas", "haut"]);
        list.rename(1, "  routes ");
        list.rename(0, "   ");
        list.rename(42, "absente");
        assert_eq!(names(&list), ["bas", "routes"]);
    }

    /// L'interface lit ces champs par leur nom : ce test fige le contrat.
    #[test]
    fn the_list_matches_what_the_interface_reads() {
        let list = LayerList {
            layers: vec![layer(0, "communes")],
            loading: 1,
        };
        let expected = r#"{"layers":[{"id":0,"name":"communes","color":[213,149,48],"kind":"polygons","features":151,"visible":true}],"loading":1}"#;
        assert_eq!(serde_json::to_string(&list).unwrap(), expected);
    }
}
