//! Données des services : elles arrivent à l'écart du reste, dans une copie que Gisèle garde.
//!
//! Une couche de service est ensuite une couche comme une autre, lue dans cette copie. Si la copie
//! manque, sur un autre ordinateur par exemple, elle est téléchargée de nouveau.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Instant, SystemTime};

use gisele_io::address::digest;
use gisele_io::{Lost, Parts, download};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::layers::{self, Source};
use crate::services::{Service, Services};

/// Place laissée aux copies, tous projets réunis. Au-delà, celles qui n'ont pas servi depuis le plus
/// longtemps sont effacées.
const MAX_BYTES: u64 = 5_000_000_000;
/// Temps entre deux nouvelles d'un téléchargement, en millisecondes.
const PACE: u128 = 150;

/// Ce que l'on a demandé à un service, pour pouvoir le redemander.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Remote {
    pub service: Service,
    pub parts: Parts,
    /// Ouest, sud, est, nord, en degrés. `None` : toute la couche.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zone: Option<[f64; 4]>,
}

/// Téléchargement en cours, pour l'interface.
#[derive(Debug, Clone, Serialize)]
pub struct Progress {
    id: u32,
    name: String,
    done: usize,
    total: Option<usize>,
}

struct Running {
    id: u32,
    name: String,
    total: Option<usize>,
    done: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    /// Copie qu'il remplace, s'il ne s'agit pas d'une nouvelle couche.
    old: Option<PathBuf>,
}

pub struct Downloads {
    folder: PathBuf,
    running: Mutex<Vec<Running>>,
    next: AtomicU32,
}

impl Downloads {
    pub fn new(folder: PathBuf) -> Self {
        lighten(&folder, MAX_BYTES);
        Self {
            folder,
            running: Mutex::default(),
            next: AtomicU32::new(1),
        }
    }

    fn progress(&self) -> Vec<Progress> {
        let running = self.running.lock().unwrap();
        let progress = running.iter().map(|own| Progress {
            id: own.id,
            name: own.name.clone(),
            done: own.done.load(Ordering::Relaxed),
            total: own.total,
        });
        progress.collect()
    }

    pub fn stop(&self, id: u32) {
        let running = self.running.lock().unwrap();
        if let Some(own) = running.iter().find(|own| own.id == id) {
            own.stop.store(true, Ordering::Relaxed);
        }
    }

    /// Un autre projet s'ouvre : plus rien de tout cela ne sert.
    pub fn stop_all(&self) {
        for own in self.running.lock().unwrap().iter() {
            own.stop.store(true, Ordering::Relaxed);
        }
    }

    /// Vrai si cette copie est déjà en train d'être remplacée.
    fn replaces(&self, old: &Path) -> bool {
        let running = self.running.lock().unwrap();
        let mut others = running.iter();
        others.any(|own| own.old.as_deref() == Some(old) && !own.stop.load(Ordering::Relaxed))
    }

    /// Une autre demande pour la même copie : la précédente ne sert plus.
    fn give_up(&self, old: &Path) {
        for own in self.running.lock().unwrap().iter() {
            if own.old.as_deref() == Some(old) {
                own.stop.store(true, Ordering::Relaxed);
            }
        }
    }

    /// Nouveau fichier pour une copie. Une ancienne peut encore servir : elle reste à côté.
    fn place(&self, remote: &Remote) -> PathBuf {
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        let now = now.map_or(0, |time| time.as_millis());
        let name = digest(&format!(
            "{}\n{:?}\n{now}",
            remote.service.address, remote.zone
        ));
        self.folder.join(format!("{name}.gpkg"))
    }

    /// Vrai si ce fichier est une de ses copies.
    fn owns(&self, path: &Path) -> bool {
        path.parent() == Some(&self.folder)
    }
}

/// Note qu'une copie vient de servir.
pub fn touch(path: &Path) {
    if let Ok(file) = File::options().write(true).open(path) {
        let _ = file.set_modified(SystemTime::now());
    }
}

fn lighten(folder: &Path, most: u64) {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        // Un téléchargement coupé par la fermeture de Gisèle.
        if path.extension().is_some_and(|own| own == "part") {
            let _ = fs::remove_file(&path);
        } else if let Ok(about) = entry.metadata() {
            files.push((about.modified().ok(), about.len(), path));
        }
    }
    let mut total: u64 = files.iter().map(|(_, size, _)| size).sum();
    files.sort();
    for (_, size, path) in files {
        if total <= most {
            break;
        }
        if fs::remove_file(path).is_ok() {
            total -= size;
        }
    }
}

/// Télécharge ce que demande `remote`, puis appelle `then` avec le fichier. `path` : où l'écrire, si
/// ce n'est pas dans un nouveau. `old` : voir [`Running::old`].
fn fetch(
    app: AppHandle,
    name: String,
    remote: Arc<Remote>,
    path: Option<PathBuf>,
    old: Option<PathBuf>,
    then: impl FnOnce(&AppHandle, Result<PathBuf, Lost>) + Send + 'static,
) {
    let downloads = app.state::<Downloads>();
    let path = path.unwrap_or_else(|| downloads.place(&remote));
    let id = downloads.next.fetch_add(1, Ordering::Relaxed);
    let (done, stop) = (Arc::<AtomicUsize>::default(), Arc::<AtomicBool>::default());
    downloads.running.lock().unwrap().push(Running {
        id,
        name: name.clone(),
        total: None,
        done: done.clone(),
        stop: stop.clone(),
        old,
    });
    let tell = |app: &AppHandle| {
        let _ = app.emit("downloads", app.state::<Downloads>().progress());
    };
    tell(&app);
    thread::spawn(move || {
        let downloads = app.state::<Downloads>();
        let last = Mutex::new(Instant::now());
        let progress = |count: usize| {
            done.store(count, Ordering::Relaxed);
            // Plusieurs parties arrivent à la fois : une seule donne des nouvelles.
            if let Ok(mut last) = last.try_lock()
                && last.elapsed().as_millis() > PACE
            {
                *last = Instant::now();
                tell(&app);
            }
            !stop.load(Ordering::Relaxed)
        };
        let run = || {
            let (wanted, fetcher) = app.state::<Services>().wanted(&remote)?;
            let total = wanted.count(&fetcher)?;
            let mut running = downloads.running.lock().unwrap();
            if let Some(own) = running.iter_mut().find(|own| own.id == id) {
                own.total = total;
            }
            drop(running);
            if stop.load(Ordering::Relaxed) {
                return Err(Lost::Stopped);
            }
            download(&wanted, &fetcher, &path, total, progress).map(|_| path)
        };
        let found = run();
        downloads.running.lock().unwrap().retain(|own| own.id != id);
        tell(&app);
        if let Err(error) = found
            && error != Lost::Stopped
        {
            layers::report(&app, name, error.code());
        }
        // Arrêté parce qu'un autre projet s'ouvre, il n'y a plus rien à en faire.
        then(&app, found);
    });
}

/// Ajoute une couche d'un service à la carte.
pub fn add(app: AppHandle, name: String, remote: Remote) {
    let remote = Arc::new(remote);
    let session = app.state::<layers::Layers>().list().session;
    fetch(
        app,
        name.clone(),
        remote.clone(),
        None,
        None,
        move |app, found| {
            let same = app.state::<layers::Layers>().list().session == session;
            if let (Ok(path), true) = (found, same) {
                layers::open_copy(app.clone(), name, path, remote);
            }
        },
    );
}

/// Redemande les données d'une couche. `zone` : une autre partie que celle qu'elle a.
pub fn renew(app: AppHandle, id: u32, zone: Option<Option<[f64; 4]>>) {
    let Some(layer) = app.state::<layers::Layers>().layer(id) else {
        return;
    };
    let Some(mut remote) = layer.source.remote.as_deref().cloned() else {
        return;
    };
    remote.zone = zone.unwrap_or(remote.zone);
    app.state::<Downloads>().give_up(&layer.source.path);
    replace(app, layer.name, layer.source, Arc::new(remote), None);
}

/// Retrouve la copie qui manque à des couches.
pub fn recover(app: AppHandle, name: String, source: Source) {
    let Some(remote) = source.remote.clone() else {
        return;
    };
    let downloads = app.state::<Downloads>();
    if downloads.replaces(&source.path) {
        return;
    }
    // Au même endroit si possible : le projet n'a alors pas changé.
    let path = Some(source.path.clone()).filter(|path| downloads.owns(path));
    replace(app.clone(), name, source, remote, path);
}

fn replace(app: AppHandle, name: String, old: Source, remote: Arc<Remote>, path: Option<PathBuf>) {
    let away = Some(old.path.clone());
    fetch(app, name, remote.clone(), path, away, move |app, found| {
        let new = found.ok().map(|path| Source {
            path,
            table: None,
            remote: Some(remote),
            ..old.clone()
        });
        layers::swap(app.clone(), &old, new);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_copies_make_room_for_new_ones() {
        let folder = tempfile::tempdir().unwrap();
        let add = |name: &str, age: u64, size: usize| {
            let path = folder.path().join(name);
            fs::write(&path, vec![0; size]).unwrap();
            let file = File::options().write(true).open(&path).unwrap();
            let then = SystemTime::now() - std::time::Duration::from_secs(age);
            file.set_modified(then).unwrap();
        };
        add("vieille.gpkg", 900, 40);
        add("recente.gpkg", 100, 40);
        add("relue.gpkg", 950, 40);
        add("coupee.part", 1, 40);
        touch(&folder.path().join("relue.gpkg"));
        lighten(folder.path(), 100);
        let left = |name: &str| folder.path().join(name).exists();
        assert!(left("recente.gpkg") && left("relue.gpkg"));
        assert!(!left("vieille.gpkg") && !left("coupee.part"));
        lighten(&folder.path().join("absent"), 1);
    }
}
