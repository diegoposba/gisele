//! Chargement des tuiles en arrière-plan.
//!
//! Le cache disque a son propre fil : une connexion lente ne retarde jamais une tuile déjà connue.
//! Seules les tuiles visibles sont demandées ; celles qui sortent de l'écran sont abandonnées.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use gisele_core::tile::{TileId, TileImage};

use crate::{Fetch, FetchError, TileCache, TileSource, address};

/// Requêtes simultanées, et pour un serveur qui vit de dons.
const NETWORK_THREADS: usize = 8;
const FRAIL_THREADS: usize = 4;
/// Attente avant de redemander une tuile qui a échoué.
const RETRY_DELAY: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TileEvent {
    Loaded {
        id: TileId,
        image: TileImage,
        from_network: bool,
    },
    /// Le service n'a pas d'image à cet endroit, ou pas aussi détaillée.
    Absent {
        id: TileId,
    },
    Failed {
        id: TileId,
        why: Trouble,
    },
}

/// Pourquoi une image n'est pas arrivée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    /// Pas de réponse : hors ligne, délai dépassé, serveur en panne.
    Network,
    /// La clé ou le mot de passe manque, ou ne convient pas.
    Refused,
    /// La réponse n'est pas une image.
    NotImage,
    /// Il n'y a aucune image, même de loin.
    Nothing,
}

impl Trouble {
    pub fn code(self) -> &'static str {
        match self {
            Self::Network => "service_network",
            Self::Refused => "service_refused",
            Self::NotImage => "service_not_image",
            Self::Nothing => "service_nothing",
        }
    }

    fn of(error: FetchError) -> Self {
        match error {
            FetchError::Status(401 | 403) => Self::Refused,
            _ => Self::Network,
        }
    }
}

/// Le service répond, mais n'a pas cette image. En WMTS, 400 dit qu'un carré est hors de la zone
/// couverte.
fn is_absence(source: &TileSource, error: &FetchError) -> bool {
    match error {
        FetchError::Status(204 | 404 | 410) => true,
        FetchError::Status(400) => source.pyramid.is_some(),
        _ => false,
    }
}

/// Première image que donne un service, telle qu'il l'envoie.
pub struct Sample {
    pub id: TileId,
    pub bytes: Vec<u8>,
    pub image: TileImage,
}

/// Demande une image, puis de moins en moins détaillées s'il n'y en a pas à cet endroit. `least` :
/// zoom où s'arrêter.
pub fn sample(
    source: &TileSource,
    fetcher: &dyn Fetch,
    id: TileId,
    least: u8,
) -> Result<Sample, Trouble> {
    let ancestors = std::iter::successors(Some(id), |id| id.parent());
    for id in ancestors.take_while(|id| id.z >= least) {
        match fetcher.fetch(&source.tile_url(id), None) {
            Ok(response) => {
                let bytes = response.body.unwrap_or_default();
                let image = decode(&bytes).ok_or(Trouble::NotImage)?;
                return Ok(Sample { id, bytes, image });
            }
            Err(error) if is_absence(source, &error) => {}
            Err(error) => return Err(Trouble::of(error)),
        }
    }
    Err(Trouble::Nothing)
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
    /// Il a déjà donné une image.
    served: AtomicBool,
    on_event: Box<dyn Fn(TileEvent) + Send + Sync>,
}

#[derive(Default)]
struct State {
    disk: VecDeque<TileId>,
    network: VecDeque<Job>,
    busy: HashSet<TileId>,
    failed: HashMap<TileId, Instant>,
    absent: HashSet<TileId>,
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
            served: AtomicBool::new(false),
            on_event: Box::new(on_event),
        });
        spawn("tuiles-disque", &shared, Shared::run_disk);
        let threads = if shared.source.frail {
            FRAIL_THREADS
        } else {
            NETWORK_THREADS
        };
        for _ in 0..threads {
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
                    && !state.absent.contains(id)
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
            let event = self.download(job);
            {
                let mut state = self.lock();
                state.busy.remove(&id);
                match &event {
                    Some(TileEvent::Failed { .. }) => {
                        state.failed.insert(id, Instant::now() + RETRY_DELAY);
                    }
                    Some(TileEvent::Absent { .. }) => {
                        state.absent.insert(id);
                    }
                    _ => {}
                }
            }
            if let Some(event) = event {
                (self.on_event)(event);
            }
        }
    }

    /// `None` : l'image déjà montrée est toujours la bonne.
    fn download(&self, Job { id, etag }: Job) -> Option<TileEvent> {
        let url = self.source.tile_url(id);
        let failed = |why| Some(TileEvent::Failed { id, why });
        let response = match self.fetcher.fetch(&url, etag.as_deref()) {
            Ok(response) => response,
            Err(error) if is_absence(&self.source, &error) => {
                return Some(TileEvent::Absent { id });
            }
            Err(error) => {
                let why = Trouble::of(error);
                return match why {
                    // Certains serveurs refusent ce qu'ils n'ont pas. Celui-ci a déjà répondu : la
                    // clé est bonne.
                    Trouble::Refused if self.served.load(Ordering::Relaxed) => {
                        Some(TileEvent::Absent { id })
                    }
                    Trouble::Refused => failed(why),
                    _ => self.rescue(id).or(failed(why)),
                };
            }
        };
        let new_etag = response.etag.as_deref().or(etag.as_deref());
        // Un disque plein ou protégé n'empêche pas d'afficher la carte : on ignore l'erreur.
        let Some(bytes) = response.body else {
            let _ = self.cache.touch(id, new_etag, response.max_age);
            return None;
        };
        let Some(image) = decode(&bytes) else {
            return failed(Trouble::NotImage);
        };
        self.served.store(true, Ordering::Relaxed);
        if response.kept {
            let etag = response.etag.as_deref();
            let _ = self.cache.write(id, &bytes, etag, response.max_age);
        }
        Some(TileEvent::Loaded {
            id,
            image,
            from_network: true,
        })
    }

    /// La même image chez l'autre service. Elle n'est pas gardée : le premier peut revenir.
    fn rescue(&self, id: TileId) -> Option<TileEvent> {
        let url = address::of_tile(self.source.spare.as_deref()?, id);
        let image = decode(&self.fetcher.fetch(&url, None).ok()?.body?)?;
        Some(TileEvent::Loaded {
            id,
            image,
            from_network: true,
        })
    }
}

/// Côté d'une image, en pixels. Au-delà, ce n'est pas un morceau de carte.
const LARGEST: u32 = 2048;

fn decode(bytes: &[u8]) -> Option<TileImage> {
    let image = image::load_from_memory(bytes).ok()?.into_rgba8();
    if image.width().max(image.height()) > LARGEST || image.is_empty() {
        return None;
    }
    Some(TileImage {
        width: image.width(),
        height: image.height(),
        rgba: image.into_raw(),
    })
}
