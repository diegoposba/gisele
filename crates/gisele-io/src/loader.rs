//! Chargement des tuiles en arrière-plan.
//!
//! Le cache disque a son propre fil : une connexion lente ne retarde jamais une tuile déjà connue.
//! Seules les tuiles visibles sont demandées ; celles qui sortent de l'écran sont abandonnées.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use gisele_core::tile::{TileId, TileImage};

use crate::{Fetch, TileCache, TileSource};

/// Requêtes simultanées. Volontairement bas : les serveurs d'OSM vivent de dons.
const NETWORK_THREADS: usize = 4;
/// Attente avant de redemander une tuile qui a échoué.
const RETRY_DELAY: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TileEvent {
    Loaded {
        id: TileId,
        image: TileImage,
        from_network: bool,
    },
    Failed {
        id: TileId,
    },
}

pub struct TileLoader {
    shared: Arc<Shared>,
}

struct Shared {
    state: Mutex<State>,
    disk_work: Condvar,
    network_work: Condvar,
    source: TileSource,
    cache: TileCache,
    fetcher: Box<dyn Fetch>,
    on_event: Box<dyn Fn(TileEvent) + Send + Sync>,
}

#[derive(Default)]
struct State {
    disk: VecDeque<TileId>,
    network: VecDeque<Job>,
    busy: HashSet<TileId>,
    failed: HashMap<TileId, Instant>,
    closed: bool,
}

struct Job {
    id: TileId,
    etag: Option<String>,
}

impl TileLoader {
    pub fn new(
        source: TileSource,
        cache: TileCache,
        fetcher: Box<dyn Fetch>,
        on_event: impl Fn(TileEvent) + Send + Sync + 'static,
    ) -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::default(),
            disk_work: Condvar::new(),
            network_work: Condvar::new(),
            source,
            cache,
            fetcher,
            on_event: Box::new(on_event),
        });
        spawn("tuiles-disque", &shared, Shared::run_disk);
        for _ in 0..NETWORK_THREADS {
            spawn("tuiles-réseau", &shared, Shared::run_network);
        }
        Self { shared }
    }

    /// Remplace les demandes en attente. `missing` : tuiles à charger, les plus utiles d'abord ;
    /// `visible` : toutes celles qui sont à l'écran.
    pub fn request(&self, missing: &[TileId], visible: &[TileId]) {
        let mut state = self.shared.lock();
        let state = &mut *state;
        let now = Instant::now();
        state.failed.retain(|_, retry_at| *retry_at > now);
        state.network.retain(|job| visible.contains(&job.id));
        state.disk = missing
            .iter()
            .copied()
            .filter(|id| {
                !state.busy.contains(id)
                    && !state.failed.contains_key(id)
                    && !state.network.iter().any(|job| job.id == *id)
            })
            .collect();
        if !state.disk.is_empty() {
            self.shared.disk_work.notify_one();
        }
    }
}

impl Drop for TileLoader {
    fn drop(&mut self) {
        self.shared.lock().closed = true;
        self.shared.disk_work.notify_all();
        self.shared.network_work.notify_all();
    }
}

fn spawn(name: &str, shared: &Arc<Shared>, run: fn(&Shared)) {
    let shared = Arc::clone(shared);
    thread::Builder::new()
        .name(name.into())
        .spawn(move || run(&shared))
        .expect("impossible de lancer un fil de chargement");
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn run_disk(&self) {
        loop {
            let id = {
                let mut state = self.lock();
                loop {
                    if state.closed {
                        return;
                    }
                    if let Some(id) = state.disk.pop_front() {
                        state.busy.insert(id);
                        break id;
                    }
                    state = self
                        .disk_work
                        .wait(state)
                        .unwrap_or_else(PoisonError::into_inner);
                }
            };

            // Une image illisible est traitée comme absente : elle sera retéléchargée.
            let cached = self
                .cache
                .read(id)
                .and_then(|tile| Some((decode(&tile.bytes)?, tile)));
            let job = match cached {
                Some((image, tile)) => {
                    (self.on_event)(TileEvent::Loaded {
                        id,
                        image,
                        from_network: false,
                    });
                    (!tile.fresh).then_some(Job {
                        id,
                        etag: tile.etag,
                    })
                }
                None => Some(Job { id, etag: None }),
            };
            let mut state = self.lock();
            state.busy.remove(&id);
            if let Some(job) = job {
                state.network.push_back(job);
                self.network_work.notify_one();
            }
        }
    }

    fn run_network(&self) {
        loop {
            let job = {
                let mut state = self.lock();
                loop {
                    if state.closed {
                        return;
                    }
                    if let Some(job) = state.network.pop_front() {
                        state.busy.insert(job.id);
                        break job;
                    }
                    state = self
                        .network_work
                        .wait(state)
                        .unwrap_or_else(PoisonError::into_inner);
                }
            };
            let id = job.id;
            let ok = self.download(job);
            {
                let mut state = self.lock();
                state.busy.remove(&id);
                if !ok {
                    state.failed.insert(id, Instant::now() + RETRY_DELAY);
                }
            }
            if !ok {
                (self.on_event)(TileEvent::Failed { id });
            }
        }
    }

    fn download(&self, Job { id, etag }: Job) -> bool {
        let url = self.source.tile_url(id);
        let Ok(response) = self.fetcher.fetch(&url, etag.as_deref()) else {
            return false;
        };
        let new_etag = response.etag.as_deref().or(etag.as_deref());
        // Un disque plein ou protégé n'empêche pas d'afficher la carte : on ignore l'erreur.
        let Some(bytes) = response.body else {
            let _ = self.cache.touch(id, new_etag, response.max_age);
            return true;
        };
        let Some(image) = decode(&bytes) else {
            return false;
        };
        let _ = self
            .cache
            .write(id, &bytes, response.etag.as_deref(), response.max_age);
        (self.on_event)(TileEvent::Loaded {
            id,
            image,
            from_network: true,
        });
        true
    }
}

fn decode(bytes: &[u8]) -> Option<TileImage> {
    let image = image::load_from_memory(bytes).ok()?.into_rgba8();
    Some(TileImage {
        width: image.width(),
        height: image.height(),
        rgba: image.into_raw(),
    })
}
