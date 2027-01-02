//! Projet en cours : son fichier, ce qui a changé depuis son enregistrement, et les derniers
//! projets ouverts.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

use crate::downloads::Downloads;
use crate::layers::{self, LayerList, LayerState, Layers, report, text};
use crate::map_view::MapView;
use crate::project::{EXTENSION, Project};

/// Nombre de projets proposés dans « Ouvrir un projet récent ».
const RECENTS: usize = 5;

/// Ce que l'interface sait du projet en cours.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ProjectInfo {
    /// `None` : il n'a jamais été enregistré.
    name: Option<String>,
    /// Il y a quelque chose à enregistrer.
    modified: bool,
    recents: Vec<Recent>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct Recent {
    name: String,
    folder: String,
    path: String,
}

#[derive(Default)]
struct State {
    path: Option<PathBuf>,
    /// Contenu au dernier enregistrement.
    saved: Option<Project>,
    /// Du plus récent au plus ancien.
    recents: Vec<PathBuf>,
    /// Projet déposé sur la fenêtre, tant que l'interface n'a pas répondu.
    dropped: Option<PathBuf>,
    /// Dernière nouvelle donnée à l'interface.
    told: ProjectInfo,
    /// L'interface écoute : elle peut poser une question avant de fermer la fenêtre.
    listening: bool,
}

pub struct Session {
    state: Mutex<State>,
    /// Fichier qui garde la liste des projets récents.
    store: PathBuf,
}

/// Ne jamais modifier les couches en gardant l'état du projet : [`refresh`] l'attendrait sans fin.
impl Session {
    pub fn new(store: PathBuf) -> Self {
        let recents = fs::read(&store).ok();
        let recents = recents.and_then(|text| serde_json::from_slice(&text).ok());
        Self {
            state: Mutex::new(State {
                recents: recents.unwrap_or_default(),
                ..State::default()
            }),
            store,
        }
    }

    /// Met un projet en tête des récents, ou l'en retire.
    fn remember(&self, path: &Path, keep: bool) {
        let mut state = self.state.lock().unwrap();
        state.recents.retain(|recent| recent != path);
        if keep {
            state.recents.insert(0, path.to_owned());
            state.recents.truncate(RECENTS);
        }
        // Sans cette liste, rien n'est perdu : une erreur du disque peut être ignorée.
        if let Ok(text) = serde_json::to_vec(&state.recents) {
            let _ = self.store.parent().map(fs::create_dir_all);
            let _ = fs::write(&self.store, text);
        }
    }

    /// Emplacement et contenu du projet en cours. `None` : un projet neuf.
    fn follow(&self, project: Option<(&Path, &LayerList)>) {
        let mut state = self.state.lock().unwrap();
        state.path = project.map(|(path, _)| path.to_owned());
        state.saved = project.map(|(_, list)| Project::content(list));
    }
}

fn name(path: &Path) -> String {
    text(path.file_stem())
}

impl State {
    fn describe(&self, list: &LayerList) -> ProjectInfo {
        let now = Project::content(list);
        let recents = self.recents.iter().map(|path| Recent {
            name: name(path),
            folder: path.parent().unwrap_or(path).to_string_lossy().into_owned(),
            path: path.to_string_lossy().into_owned(),
        });
        ProjectInfo {
            name: self.path.as_deref().map(name),
            modified: match &self.saved {
                Some(saved) => *saved != now,
                // Une carte sans couche n'a rien à perdre.
                None => !now.is_empty(),
            },
            recents: recents.collect(),
        }
    }
}

/// Compare le contenu de la carte au projet enregistré, et prévient l'interface s'il le faut.
pub fn refresh(app: &AppHandle) {
    let session = app.state::<Session>();
    let mut state = session.state.lock().unwrap();
    // Lue ici et non reçue : deux changements proches pourraient arriver dans le désordre.
    let info = state.describe(&app.state::<Layers>().list());
    if info != state.told {
        state.told = info.clone();
        let _ = app.emit("project-changed", info);
    }
}

/// Pour l'interface qui arrive.
pub fn info(app: &AppHandle) -> ProjectInfo {
    refresh(app);
    let session = app.state::<Session>();
    let mut state = session.state.lock().unwrap();
    state.listening = true;
    state.told.clone()
}

/// La fenêtre doit attendre : l'interface demande d'abord quoi faire des modifications.
pub fn holds_window(app: &AppHandle) -> bool {
    let session = app.state::<Session>();
    let state = session.state.lock().unwrap();
    let holds = state.listening && state.told.modified;
    if holds {
        let _ = app.emit("window-closing", ());
    }
    holds
}

/// Repart d'une carte vide.
pub fn start_new(app: &AppHandle) {
    app.state::<Session>().follow(None);
    let layers = app.state::<Layers>();
    app.state::<Downloads>().stop_all();
    layers.replace(app, LayerList::default(), None);
}

pub fn open(app: &AppHandle, path: &Path) {
    let session = app.state::<Session>();
    let project = match Project::read(path) {
        Ok(project) => project,
        Err(code) => {
            if code == "project_file" {
                session.remember(path, false);
                refresh(app);
            }
            return report(app, text(path.file_name()), code);
        }
    };
    let layers = app.state::<Layers>();
    let folder = path.parent().unwrap_or(path);
    let (list, view) = project.open(folder, || layers.new_id());
    let mut states = list.layers.iter().map(|layer| layer.state);
    let missing = states.any(|state| state == LayerState::Missing);
    session.remember(path, true);
    session.follow(Some((path, &list)));
    app.state::<Downloads>().stop_all();
    layers.replace(app, list, view);
    layers::load(app.clone());
    if missing {
        let _ = app.emit("files-missing", ());
    }
}

/// Un projet déposé sur la fenêtre : l'interface demande d'abord quoi faire de celui en cours.
pub fn drop_project(app: &AppHandle, path: PathBuf) {
    let session = app.state::<Session>();
    session.state.lock().unwrap().dropped = Some(path);
    let _ = app.emit("project-dropped", ());
}

pub fn open_dropped(app: &AppHandle) {
    let session = app.state::<Session>();
    let path = session.state.lock().unwrap().dropped.take();
    if let Some(path) = path {
        open(app, &path);
    }
}

/// Seuls les projets de la liste s'ouvrent ainsi : la page ne choisit pas un fichier elle-même.
pub fn open_recent(app: &AppHandle, path: &str) {
    let session = app.state::<Session>();
    let recents = session.state.lock().unwrap().recents.clone();
    if let Some(path) = recents
        .iter()
        .find(|recent| recent.to_string_lossy() == path)
    {
        open(app, path);
    }
}

/// Dossier du projet, ou de sa première couche.
fn folder(app: &AppHandle) -> Option<PathBuf> {
    let session = app.state::<Session>();
    let path = session.state.lock().unwrap().path.clone();
    let layers = app.state::<Layers>().list().layers;
    let path = path.or_else(|| layers.into_iter().next().map(|layer| layer.source.path))?;
    path.parent().map(Path::to_owned)
}

/// Fenêtre de choix du système, dans le dossier où l'on travaille. `filter` : nom du type de
/// fichier, déjà traduit.
fn dialog(
    window: &WebviewWindow,
    title: &str,
    filter: &str,
    extensions: &[&str],
) -> rfd::FileDialog {
    let dialog = rfd::FileDialog::new()
        .set_parent(window)
        .set_title(title)
        .add_filter(filter, extensions);
    match folder(window.app_handle()).filter(|folder| folder.is_dir()) {
        Some(folder) => dialog.set_directory(folder),
        None => dialog,
    }
}

pub fn choose(window: &WebviewWindow, title: &str, filter: &str) {
    if let Some(path) = dialog(window, title, filter, &[EXTENSION]).pick_file() {
        open(window.app_handle(), &path);
    }
}

/// Demande où se trouve le fichier d'une couche.
pub fn locate(window: &WebviewWindow, id: u32, title: &str, filter: &str) {
    let dialog = dialog(window, title, filter, &gisele_io::EXTENSIONS);
    if let Some(path) = dialog.pick_file() {
        layers::relocate(window.app_handle().clone(), id, &path);
    }
}

/// Façon de demander où enregistrer, avec des textes déjà traduits.
#[derive(Debug, serde::Deserialize)]
pub struct SavePrompt {
    title: String,
    filter: String,
    /// Nom proposé à un projet qui n'en a pas.
    name: String,
}

/// Enregistre le projet. `elsewhere` : dans un autre fichier. Faux si l'utilisateur renonce.
pub fn save(window: &WebviewWindow, elsewhere: bool, prompt: &SavePrompt) -> bool {
    let app = window.app_handle();
    let session = app.state::<Session>();
    let current = session.state.lock().unwrap().path.clone();
    let path = if let (Some(path), false) = (&current, elsewhere) {
        path.clone()
    } else {
        let name = current.as_deref().map_or(prompt.name.clone(), name);
        let chosen = dialog(window, &prompt.title, &prompt.filter, &[EXTENSION])
            .set_file_name(format!("{name}.{EXTENSION}"))
            .save_file();
        let Some(path) = chosen else {
            return false;
        };
        path
    };
    let list = app.state::<Layers>().list();
    let camera = app.state::<MapView>().camera();
    let view = camera.and_then(|(camera, _)| camera.view());
    let project = Project::new(&list, view, path.parent());
    if let Err(code) = project.write(&path) {
        report(app, text(path.file_name()), code);
        return false;
    }
    session.remember(&path, true);
    session.follow(Some((&path, &list)));
    refresh(app);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layers::tests::list;

    #[test]
    fn only_real_changes_are_worth_saving() {
        let session = Session::new(PathBuf::new());
        let modified = |list: &LayerList| {
            let state = session.state.lock().unwrap();
            state.describe(list).modified
        };
        let (empty, one) = (LayerList::default(), list(&["a"]));
        assert!(!modified(&empty), "une carte vide");
        assert!(modified(&one), "des couches jamais enregistrées");
        let path = Path::new("/cartes/ville.v2.gisele");
        session.follow(Some((path, &one)));
        assert!(!modified(&one));
        assert!(modified(&empty), "toutes les couches retirées");
        let info = session.state.lock().unwrap().describe(&one);
        assert_eq!(info.name.as_deref(), Some("ville.v2"));
        session.follow(None);
        assert!(!modified(&empty));
    }

    #[test]
    fn the_last_five_projects_are_remembered() {
        let folder = tempfile::tempdir().unwrap();
        let store = folder.path().join("réglages").join("recents.json");
        let path = |n: usize| PathBuf::from(format!("/cartes/{n}.gisele"));
        let session = Session::new(store.clone());
        for n in [1, 2, 3, 4, 5, 6, 3] {
            session.remember(&path(n), true);
        }
        session.remember(&path(5), false);
        let recents = |session: &Session| session.state.lock().unwrap().recents.clone();
        assert_eq!(recents(&session), [3, 6, 4, 2].map(path));
        assert_eq!(
            recents(&Session::new(store.clone())),
            [3, 6, 4, 2].map(path)
        );
        fs::write(&store, "abîmé").unwrap();
        assert!(recents(&Session::new(store)).is_empty());
    }

    /// L'interface lit ces champs par leur nom : ce test fige le contrat.
    #[test]
    fn the_info_matches_what_the_interface_reads() {
        let info = ProjectInfo {
            name: Some("ville".into()),
            modified: true,
            recents: vec![Recent {
                name: "ville".into(),
                folder: "/cartes".into(),
                path: "/cartes/ville.gisele".into(),
            }],
        };
        let expected = r#"{"name":"ville","modified":true,"recents":[{"name":"ville","folder":"/cartes","path":"/cartes/ville.gisele"}]}"#;
        assert_eq!(serde_json::to_string(&info).unwrap(), expected);
    }
}
