//! Images en ligne que montre la carte : pour chaque service, celles qu'il lui faut, celles qui
//! manquent, et ce qui ne va pas.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Sender;

use gisele_core::camera::{Camera, Viewport, VisibleTile, unique_ids};
use gisele_core::tile::{TileId, TileImage, TileShapes, Tiling};
use gisele_io::{HttpFetcher, TileCache, TileEvent, TileLoader, Trouble};
use gisele_render::Tiles;
use serde::Serialize;

use crate::map_view::Message;
use crate::services::Online;

/// Service dont la carte se sert.
struct Feed {
    /// Son numéro, pour la carte graphique. Aucun ne sert deux fois.
    source: u32,
    online: Arc<Online>,
    loader: TileLoader,
    state: State,
}

/// Où en sont les images d'un service.
#[derive(Debug, Default)]
struct State {
    tiling: Tiling,
    /// La taille de ses images vient de l'une d'elles.
    measured: bool,
    /// Ce qu'il n'a pas.
    absent: HashSet<TileId>,
    visible: Vec<VisibleTile>,
    /// Nombre d'images encore attendues.
    missing: usize,
    shapes: TileShapes,
    trouble: Option<Trouble>,
}

impl State {
    /// Images à avoir pour couvrir ce que l'on voit : à la place de celles que le service n'a pas,
    /// la plus proche moins détaillée.
    fn needed(&self) -> Vec<TileId> {
        let [least, _] = self.tiling.zooms;
        let mut met = HashSet::new();
        let seen = unique_ids(&self.visible).into_iter().filter_map(|id| {
            let mut closer = std::iter::successors(Some(id), |id| id.parent());
            closer.find(|id| id.z < least || !self.absent.contains(id))
        });
        seen.filter(|id| id.z >= least && met.insert(*id)).collect()
    }

    fn receive(&mut self, event: TileEvent) -> Option<(TileId, TileImage)> {
        match event {
            TileEvent::Loaded {
                id,
                image,
                from_network,
            } => {
                if from_network {
                    self.trouble = None;
                }
                if !self.measured {
                    (self.measured, self.tiling.side) = (true, image.width);
                }
                Some((id, image))
            }
            TileEvent::Absent { id } => {
                self.absent.insert(id);
                None
            }
            TileEvent::Failed { why, .. } => {
                self.trouble = Some(why);
                None
            }
        }
    }
}

pub struct Feeds {
    /// Dossier où chaque service a le sien.
    folder: PathBuf,
    fetcher: HttpFetcher,
    sender: Sender<Message>,
    list: Vec<Feed>,
    next: u32,
}

impl Feeds {
    pub fn new(folder: PathBuf, fetcher: HttpFetcher, sender: Sender<Message>) -> Self {
        Self {
            folder,
            fetcher,
            sender,
            list: Vec::new(),
            next: 0,
        }
    }

    fn find(&self, online: &Online) -> Option<&Feed> {
        self.list.iter().find(|feed| *feed.online == *online)
    }

    /// Se met à suivre les services de la carte, visibles ou non. Renvoie les numéros de ceux qui
    /// n'en sont plus.
    pub fn follow(&mut self, all: &[Arc<Online>]) -> Vec<u32> {
        let used = |feed: &mut Feed| all.iter().any(|online| *feed.online == **online);
        let gone = self.list.extract_if(.., |feed| !used(feed));
        let gone = gone.map(|feed| feed.source).collect();
        for online in all {
            if self.find(online).is_none() {
                self.start(online);
            }
        }
        gone
    }

    fn start(&mut self, online: &Arc<Online>) {
        let source = self.next;
        self.next += 1;
        let sender = self.sender.clone();
        let loader = TileLoader::new(
            online.source.clone(),
            TileCache::new(self.folder.join(&online.source.folder)),
            Box::new(self.fetcher.to(&online.source)),
            move |event| {
                let _ = sender.send(Message::Tile(source, event));
            },
        );
        self.list.push(Feed {
            source,
            online: online.clone(),
            loader,
            state: State {
                tiling: online.tiling,
                ..State::default()
            },
        });
    }

    /// Cherche ce qui se voit des services `seen`, et demande ce qui manque. `loaded` : cette image
    /// est déjà sur la carte graphique.
    pub fn look(
        &mut self,
        seen: &[Arc<Online>],
        (camera, view): (&Camera, Viewport),
        loaded: impl Fn(u32, TileId) -> bool,
    ) {
        for feed in &mut self.list {
            let state = &mut feed.state;
            state.visible = if seen.iter().any(|online| **online == *feed.online) {
                camera.visible_tiles(view, &state.tiling, &mut state.shapes)
            } else {
                // Les demandes en attente sont abandonnées.
                Vec::new()
            };
            let needed = state.needed();
            let missing = needed.iter().copied();
            let missing: Vec<TileId> = missing.filter(|id| !loaded(feed.source, *id)).collect();
            state.missing = missing.len();
            if missing.is_empty() {
                state.trouble = None;
            }
            feed.loader.request(&missing, &needed);
        }
    }

    pub fn tiles(&self, online: Option<&Online>) -> Tiles<'_> {
        let feed = online.and_then(|online| self.find(online));
        Tiles {
            source: feed.map_or(u32::MAX, |feed| feed.source),
            visible: feed.map_or(&[], |feed| &feed.state.visible),
        }
    }

    /// Image à envoyer à la carte graphique.
    pub fn receive(&mut self, source: u32, event: TileEvent) -> Option<(TileId, TileImage)> {
        let feed = self.list.iter_mut().find(|feed| feed.source == source)?;
        feed.state.receive(event)
    }

    /// Nombre d'images attendues, tous services réunis.
    pub fn missing(&self) -> usize {
        self.list.iter().map(|feed| feed.state.missing).sum()
    }

    pub fn trouble(&self, online: &Online) -> Option<Trouble> {
        self.find(online)?.state.trouble
    }
}

/// Ce qui ne va pas avec les services de la carte, pour l'interface : des codes, comme les erreurs.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Troubles {
    pub base: Option<&'static str>,
    /// Par couche.
    pub layers: HashMap<u32, &'static str>,
}

impl Troubles {
    /// L'un d'eux ne répond pas.
    pub fn is_offline(&self) -> bool {
        let offline = Trouble::Network.code();
        self.base == Some(offline) || self.layers.values().any(|code| *code == offline)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(z: u8, x: u32, y: u32) -> VisibleTile {
        VisibleTile::flat(TileId::new(z, x, y), [0.0; 2], [1.0; 2])
    }

    fn image(side: u32) -> TileImage {
        TileImage {
            width: side,
            height: side,
            rgba: Vec::new(),
        }
    }

    #[test]
    fn what_a_service_lacks_is_taken_from_further_away() {
        let mut state = State {
            visible: vec![tile(4, 8, 5), tile(4, 9, 5), tile(4, 10, 5)],
            ..State::default()
        };
        let id = TileId::new;
        assert_eq!(state.needed(), [id(4, 8, 5), id(4, 9, 5), id(4, 10, 5)]);
        for missing in [id(4, 8, 5), id(4, 9, 5)] {
            assert_eq!(state.receive(TileEvent::Absent { id: missing }), None);
        }
        // La même image de loin pour les deux, demandée une fois.
        assert_eq!(state.needed(), [id(3, 4, 2), id(4, 10, 5)]);
        // Encore plus loin, jusqu'au plus petit zoom du service.
        state.tiling.zooms = [3, 9];
        state.receive(TileEvent::Absent { id: id(3, 4, 2) });
        assert_eq!(state.needed(), [id(4, 10, 5)]);
    }

    #[test]
    fn the_first_image_tells_their_size() {
        let mut state = State::default();
        let id = TileId::new(4, 8, 5);
        let mut load = |side, from_network| {
            let image = image(side);
            state.receive(TileEvent::Loaded {
                id,
                image,
                from_network,
            });
            state.tiling.side
        };
        assert_eq!(load(512, false), 512);
        assert_eq!(load(256, true), 512, "une seule fois");
    }

    #[test]
    fn a_trouble_ends_with_the_next_image() {
        let mut state = State::default();
        let id = TileId::new(4, 8, 5);
        let why = Trouble::Refused;
        state.receive(TileEvent::Failed { id, why });
        assert_eq!(state.trouble, Some(why));
        let mut load = |from_network| {
            let image = image(256);
            state.receive(TileEvent::Loaded {
                id,
                image,
                from_network,
            });
            state.trouble
        };
        assert_eq!(
            load(false),
            Some(why),
            "celle du disque ne dit rien du réseau"
        );
        assert_eq!(load(true), None);
    }
}
