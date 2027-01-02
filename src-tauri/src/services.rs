//! Services d'images en ligne : les connexions de l'utilisateur, leurs clés, et de quoi les
//! interroger.
//!
//! Une clé ou un mot de passe n'est écrit que dans le coffre du système : ni dans la liste des
//! connexions, ni dans un projet. L'interface ne les reçoit que si l'utilisateur demande à les voir.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};
use std::thread;

use gisele_core::projection::lon_lat_to_mercator;
use gisele_core::tile::{TileId, Tiling};
use gisele_io::address::{self, KEY, digest};
use gisele_io::{HttpFetcher, Sample, TileSource, Trouble, read_connections, sample};
use serde::{Deserialize, Serialize};

use crate::layers::{LayerList, LayerState};

/// Nom sous lequel le coffre range les clés.
const OWNER: &str = "Gisèle";
/// Photos aériennes du monde.
const WORLD: &str = "https://tiles.versatiles.org/tiles/satellite-raster/{z}/{x}/{y}";
/// Zooms d'un service qui n'en dit rien.
const ZOOMS: [u8; 2] = [0, 22];

/// Service prêt à être interrogé.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Online {
    pub source: TileSource,
    pub tiling: Tiling,
}

impl Online {
    pub fn openstreetmap() -> Arc<Self> {
        static OSM: LazyLock<Arc<Online>> = LazyLock::new(|| {
            Arc::new(Online {
                source: TileSource::openstreetmap(),
                tiling: Tiling::default(),
            })
        });
        OSM.clone()
    }

    /// Photos aériennes du monde entier, sans clé. VersaTiles réunit des images libres : le monde par
    /// satellite, et des photos détaillées là où un pays les publie. Son serveur ne promet rien :
    /// celles de l'IGN, qui couvrent aussi le monde de plus loin, le remplacent au besoin.
    pub fn world() -> Arc<Self> {
        static PHOTOS: LazyLock<Arc<Online>> = LazyLock::new(|| {
            let spare = "https://data.geopf.fr/wmts?SERVICE=WMTS&VERSION=1.0.0&REQUEST=GetTile\
                &LAYER=ORTHOIMAGERY.ORTHOPHOTOS&STYLE=normal&FORMAT=image/jpeg\
                &TILEMATRIXSET=PM&TILEMATRIX={z}&TILECOL={x}&TILEROW={y}";
            Arc::new(Online {
                source: TileSource {
                    spare: Some(spare.into()),
                    folder: "monde".into(),
                    frail: true,
                    ..TileSource::new(WORLD)
                },
                tiling: Tiling {
                    side: 512,
                    ..Tiling::default()
                },
            })
        });
        PHOTOS.clone()
    }
}

/// Service tel qu'un projet le retient.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Service {
    /// Voir `gisele_io::address` : ses clés en sont retirées.
    pub address: String,
    /// Zooms servis, bornes comprises.
    pub zooms: [u8; 2],
    /// Côté de ses images, en pixels. `None` : pas encore vu.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<u32>,
    /// Images faites pour les écrans à forte densité.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dense: bool,
    /// Page d'où les demandes doivent venir.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub referer: Option<String>,
    /// Nom d'utilisateur, si le service demande aussi un mot de passe.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    /// Source à citer sur la carte. `None` : le nom de la connexion.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credit: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Named {
    pub name: String,
    #[serde(flatten)]
    pub service: Service,
}

/// Photos aériennes du monde, comme un service de l'utilisateur, pour les essais.
#[cfg(test)]
pub fn world() -> Named {
    let Tiling { zooms, side, dense } = Online::world().tiling;
    Named {
        name: "VersaTiles".into(),
        service: Service {
            address: WORLD.into(),
            zooms,
            side: Some(side),
            dense,
            referer: None,
            user: None,
            credit: Some("VersaTiles".into()),
        },
    }
}

/// Connexion enregistrée par l'utilisateur.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Connection {
    pub id: u32,
    /// Toujours proposée parmi les fonds de carte.
    #[serde(default)]
    pub pinned: bool,
    #[serde(flatten)]
    pub own: Named,
}

/// Ce que garde le coffre pour un service. Ne jamais l'afficher.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
struct Secret {
    /// Clés de l'adresse, dans l'ordre.
    keys: Vec<String>,
    password: Option<String>,
}

impl Service {
    fn is_private(&self) -> bool {
        self.user.is_some() || self.address.contains(KEY)
    }

    /// Nom du serveur, pour que l'utilisateur reconnaisse ses clés dans le coffre.
    fn host(&self) -> &str {
        let rest = self.address.split_once("://").map_or("", |(_, rest)| rest);
        let host = rest.split(['/', '?']).next().unwrap_or_default();
        host.rsplit_once('@').map_or(host, |(_, host)| host)
    }

    /// Où ranger ses clés. Un projet venu d'ailleurs retrouve ainsi celles que l'on a déjà.
    fn account(&self) -> String {
        let user = self.user.as_deref().unwrap_or_default();
        let place = digest(&format!("{}\n{user}", self.address));
        format!("{}/{place}", self.host())
    }

    fn open(&self, secret: &Secret) -> Option<Online> {
        let login = match &self.user {
            Some(user) => Some((user.clone(), secret.password.clone()?)),
            None => None,
        };
        let plain = Tiling::default();
        Some(Online {
            source: TileSource {
                referer: self.referer.clone(),
                login,
                folder: digest(&self.address),
                ..TileSource::new(address::join(&self.address, &secret.keys)?)
            },
            tiling: Tiling {
                zooms: self.zooms,
                side: self.side.unwrap_or(plain.side),
                dense: self.dense,
            },
        })
    }
}

/// Couche faite des images d'un service.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Images {
    #[serde(flatten)]
    pub service: Service,
    /// `None` : sa clé manque, ou n'est pas encore lue.
    #[serde(skip)]
    pub online: Option<Arc<Online>>,
}

impl From<Service> for Images {
    fn from(service: Service) -> Self {
        Self {
            service,
            online: None,
        }
    }
}

/// Coffre où ranger les clés.
pub trait Vault: Send + Sync {
    fn read(&self, account: &str) -> Option<String>;
    /// Faux : le coffre a refusé.
    fn write(&self, account: &str, text: &str) -> bool;
    fn forget(&self, account: &str);
}

/// Gestionnaire d'identification de Windows, ou Trousseau de macOS.
pub struct SystemVault;

impl SystemVault {
    pub fn new() -> Self {
        #[cfg(windows)]
        if let Ok(store) = windows_native_keyring_store::Store::new() {
            keyring_core::set_default_store(store);
        }
        #[cfg(target_os = "macos")]
        if let Ok(store) = apple_native_keyring_store::keychain::Store::new() {
            keyring_core::set_default_store(store);
        }
        Self
    }

    fn entry(account: &str) -> keyring_core::Result<keyring_core::Entry> {
        #[cfg(windows)]
        {
            let target = format!("{OWNER}/{account}");
            // Sur cet ordinateur seulement, pas sur ceux du même domaine.
            let how = HashMap::from([("target", &*target), ("persistence", "Local")]);
            keyring_core::Entry::new_with_modifiers(OWNER, account, &how)
        }
        #[cfg(not(windows))]
        keyring_core::Entry::new(OWNER, account)
    }
}

impl Vault for SystemVault {
    fn read(&self, account: &str) -> Option<String> {
        Self::entry(account).ok()?.get_password().ok()
    }

    fn write(&self, account: &str, text: &str) -> bool {
        Self::entry(account).is_ok_and(|entry| entry.set_password(text).is_ok())
    }

    fn forget(&self, account: &str) {
        if let Ok(entry) = Self::entry(account) {
            let _ = entry.delete_credential();
        }
    }
}

/// Clé d'une connexion que l'on modifie.
#[derive(Clone, Deserialize)]
#[serde(untagged)]
pub enum Held {
    New(String),
    /// Celle du coffre, d'après son rang dans l'adresse d'avant.
    Stored(usize),
}

/// Connexion à enregistrer, telle que l'interface la donne.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    /// `None` : une nouvelle.
    pub id: Option<u32>,
    pub name: String,
    pub address: String,
    /// Une pour chaque clé déjà retirée de l'adresse.
    pub keys: Vec<Held>,
    pub zooms: [Option<u8>; 2],
    pub dense: bool,
    pub referer: Option<String>,
    pub user: Option<String>,
    /// `None` : celui du coffre.
    pub password: Option<String>,
    pub credit: Option<String>,
}

/// Endroit où demander un aperçu : longitude, latitude et zoom.
#[derive(Debug, Clone, Copy)]
pub struct Spot {
    pub place: (f64, f64),
    pub zoom: f64,
}

impl Spot {
    fn tile(&self, [least, most]: [u8; 2]) -> TileId {
        let (lon, lat) = self.place;
        let z = self
            .zoom
            .round()
            .clamp(f64::from(least), f64::from(most.max(least))) as u8;
        let count = f64::from(z).exp2();
        let [x, y] =
            lon_lat_to_mercator(lon, lat).map(|at| (at * count).clamp(0.0, count - 1.0) as u32);
        TileId::new(z, x, y)
    }
}

/// Ce que l'on sait d'un service avant de l'interroger.
#[derive(Debug, Clone, PartialEq)]
pub enum Known {
    Open(Arc<Online>),
    /// Il manque sa clé ou son mot de passe.
    Locked,
    /// Le coffre n'a pas encore été lu.
    Unread,
}

pub struct Services {
    fetcher: Option<HttpFetcher>,
    vault: Box<dyn Vault>,
    /// Fichier qui garde la liste des connexions.
    store: PathBuf,
    connections: Mutex<Vec<Connection>>,
    /// Ce qui a déjà été lu dans le coffre. `None` : il n'a rien pour ce compte.
    secrets: Mutex<HashMap<String, Option<Secret>>>,
}

fn filled(text: Option<String>) -> Option<String> {
    let text = text?.trim().to_owned();
    (!text.is_empty()).then_some(text)
}

impl Services {
    pub fn new(store: PathBuf, vault: Box<dyn Vault>, fetcher: Option<HttpFetcher>) -> Self {
        let list = fs::read(&store).ok();
        let list = list.and_then(|text| serde_json::from_slice(&text).ok());
        Self {
            fetcher,
            vault,
            store,
            connections: Mutex::new(list.unwrap_or_default()),
            secrets: Mutex::default(),
        }
    }

    pub fn list(&self) -> Vec<Connection> {
        self.connections.lock().unwrap().clone()
    }

    pub fn get(&self, id: u32) -> Option<Named> {
        let list = self.connections.lock().unwrap();
        let found = list.iter().find(|connection| connection.id == id);
        found.map(|connection| connection.own.clone())
    }

    /// Sans attendre le coffre.
    pub fn known(&self, service: &Service) -> Known {
        if service.address == WORLD {
            return Known::Open(Online::world());
        }
        let secret = if service.is_private() {
            match self.secrets.lock().unwrap().get(&service.account()) {
                None => return Known::Unread,
                Some(secret) => secret.clone().unwrap_or_default(),
            }
        } else {
            Secret::default()
        };
        let online = service.open(&secret);
        online.map_or(Known::Locked, |online| Known::Open(Arc::new(online)))
    }

    /// Lit ses clés dans le coffre, s'il le faut. Le système peut demander l'accord de
    /// l'utilisateur : ne pas l'appeler depuis le fil principal.
    pub fn learn(&self, service: &Service) -> Known {
        let known = self.known(service);
        if known != Known::Unread {
            return known;
        }
        let account = service.account();
        let text = self.vault.read(&account);
        let secret = text.and_then(|text| serde_json::from_str(&text).ok());
        self.secrets.lock().unwrap().insert(account, secret);
        self.known(service)
    }

    /// Range les clés d'un service. Faux : le coffre a refusé.
    fn keep(&self, service: &Service, secret: Secret) -> bool {
        if !service.is_private() {
            return true;
        }
        let account = service.account();
        let Ok(text) = serde_json::to_string(&secret) else {
            return false;
        };
        let kept = self.vault.write(&account, &text);
        if kept {
            self.secrets.lock().unwrap().insert(account, Some(secret));
        }
        kept
    }

    /// Oublie les clés d'un service, si aucune connexion ne s'en sert plus.
    fn release(&self, service: &Service) {
        let account = service.account();
        let used = |own: &Connection| own.own.service.account() == account;
        if service.is_private() && !self.list().iter().any(used) {
            self.vault.forget(&account);
            self.secrets.lock().unwrap().insert(account, None);
        }
    }

    /// Change la liste des connexions, et l'enregistre.
    fn change<T>(&self, change: impl FnOnce(&mut Vec<Connection>) -> T) -> T {
        let mut list = self.connections.lock().unwrap();
        let result = change(&mut list);
        if let Ok(text) = serde_json::to_vec_pretty(&*list) {
            let _ = self.store.parent().map(fs::create_dir_all);
            let _ = fs::write(&self.store, text);
        }
        result
    }

    /// Première image d'un service, autour d'un endroit. Demandée depuis un fil à elle : ceux où
    /// s'exécutent les commandes de l'interface n'ont pas le droit d'attendre le réseau.
    fn look(&self, online: &Online, at: Spot) -> Result<Sample, Trouble> {
        let fetcher = self.fetcher.as_ref().ok_or(Trouble::Network)?;
        let fetcher = fetcher.to(&online.source);
        let [least, _] = online.tiling.zooms;
        let tile = at.tile(online.tiling.zooms);
        let ask = || sample(&online.source, &fetcher, tile, least);
        thread::scope(|scope| scope.spawn(ask).join()).unwrap_or(Err(Trouble::Network))
    }

    /// Clés et mot de passe d'une connexion, quand l'utilisateur demande à les voir.
    pub fn reveal(&self, id: u32) -> Option<(Vec<String>, Option<String>)> {
        let own = self.get(id)?;
        self.learn(&own.service);
        let secrets = self.secrets.lock().unwrap();
        let secret = secrets.get(&own.service.account()).cloned().flatten()?;
        Some((secret.keys, secret.password))
    }

    /// Image d'un service, telle qu'il l'envoie, pour en montrer un aperçu.
    pub fn preview(&self, online: &Online, at: Spot) -> Result<Vec<u8>, &'static str> {
        let found = self.look(online, at).map_err(Trouble::code)?;
        Ok(found.bytes)
    }

    /// Service et clés d'un brouillon.
    fn settle(&self, draft: &Draft) -> Result<(Service, Secret), &'static str> {
        let before = draft.id.and_then(|id| self.get(id));
        let stored = before.and_then(|before| {
            self.learn(&before.service);
            let secrets = self.secrets.lock().unwrap();
            secrets.get(&before.service.account()).cloned().flatten()
        });
        let stored = stored.unwrap_or_default();
        let (address, found) = address::split(&draft.address);
        let mut held = draft.keys.iter();
        let keys = found.into_iter().map(|new| {
            new.or_else(|| match held.next()? {
                Held::New(key) => Some(key.clone()),
                Held::Stored(rank) => stored.keys.get(*rank).cloned(),
            })
        });
        let keys: Option<Vec<String>> = keys.collect();
        if !address::is_complete(&address) {
            return Err("service_address");
        }
        let user = filled(draft.user.clone());
        let password = filled(draft.password.clone()).or(stored.password);
        let [least, most] = [0, 1].map(|k| draft.zooms[k].unwrap_or(ZOOMS[k]).min(ZOOMS[1]));
        let service = Service {
            dense: draft.dense || address.contains("@2x"),
            address,
            zooms: [least, most.max(least)],
            side: None,
            referer: filled(draft.referer.clone()),
            credit: filled(draft.credit.clone()),
            user,
        };
        let secret = Secret {
            keys: keys.ok_or("service_key")?,
            password: password.filter(|_| service.user.is_some()),
        };
        if service.user.is_some() && secret.password.is_none() {
            return Err("service_password");
        }
        Ok((service, secret))
    }

    /// Enregistre une connexion, après l'avoir essayée. `at` : `None` pour ne pas l'essayer.
    pub fn save(&self, draft: &Draft, at: Option<Spot>) -> Result<Connection, &'static str> {
        let (mut service, secret) = self.settle(draft)?;
        if let Some(at) = at {
            let online = service.open(&secret).ok_or("service_key")?;
            let found = self.look(&online, at).map_err(Trouble::code)?;
            service.side = Some(found.image.width);
        }
        if !self.keep(&service, secret) {
            return Err("service_vault");
        }
        let name = draft.name.trim();
        let name = if name.is_empty() {
            service.host()
        } else {
            name
        };
        let own = Named {
            name: name.to_owned(),
            service,
        };
        let before = draft.id.and_then(|id| self.get(id));
        let saved = self.change(|list| {
            if let Some(there) = list.iter_mut().find(|there| Some(there.id) == draft.id) {
                there.own = own;
                return there.clone();
            }
            let id = list.iter().map(|own| own.id).max().unwrap_or_default() + 1;
            let pinned = false;
            list.push(Connection { id, pinned, own });
            list[list.len() - 1].clone()
        });
        if let Some(before) = before {
            self.release(&before.service);
        }
        Ok(saved)
    }

    /// Garde une connexion parmi les fonds de carte, ou l'en retire.
    pub fn pin(&self, id: u32, pinned: bool) {
        self.change(|list| {
            if let Some(own) = list.iter_mut().find(|own| own.id == id) {
                own.pinned = pinned;
            }
        });
    }

    pub fn remove(&self, id: u32) {
        let gone = self.get(id);
        self.change(|list| list.retain(|own| own.id != id));
        if let Some(gone) = gone {
            self.release(&gone.service);
        }
    }

    /// Ajoute les connexions d'un fichier XML, tel que QGIS les exporte, et dit combien. Une connexion de même nom et de
    /// même adresse est remplacée.
    pub fn import(&self, text: &str) -> Result<usize, &'static str> {
        let found = read_connections(text).map_err(|_| "service_file")?;
        let mut count = 0;
        for own in found {
            let (address, _) = address::split(&own.url);
            let twin = self.list().into_iter().find(|there| {
                there.own.name == own.name.trim() && there.own.service.address == address
            });
            let (user, password) = own.login.unzip();
            let draft = Draft {
                id: twin.map(|twin| twin.id),
                name: own.name,
                address: own.url,
                keys: Vec::new(),
                zooms: own.zooms,
                dense: own.dense,
                referer: own.referer,
                user,
                password,
                credit: None,
            };
            match self.save(&draft, None) {
                Ok(_) => count += 1,
                // Une adresse incomplète n'empêche pas de prendre les autres.
                Err("service_address" | "service_password") => {}
                Err(code) => return Err(code),
            }
        }
        if count == 0 {
            Err("service_file")
        } else {
            Ok(count)
        }
    }
}

impl LayerList {
    /// Ouvre les couches d'images dont les clés sont connues. Renvoie les services dont il faut
    /// encore lire le coffre.
    pub fn unlock(&mut self, services: &Services) -> Vec<Service> {
        let mut unread = Vec::new();
        for layer in &mut self.layers {
            let Some(images) = &mut layer.images else {
                continue;
            };
            let known = services.known(&images.service);
            layer.state = match &known {
                Known::Open(_) => LayerState::Ready,
                Known::Locked => LayerState::Locked,
                Known::Unread => LayerState::Loading,
            };
            images.online = match known {
                Known::Open(online) => Some(online),
                Known::Locked => None,
                Known::Unread => {
                    unread.push(images.service.clone());
                    None
                }
            };
        }
        unread
    }
}

#[cfg(test)]
pub mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    use super::*;
    use crate::layers::LayerInfo;

    /// Coffre en mémoire.
    #[derive(Default)]
    pub struct Drawer {
        pub held: Mutex<HashMap<String, String>>,
        pub shut: bool,
    }

    impl Vault for Arc<Drawer> {
        fn read(&self, account: &str) -> Option<String> {
            self.held.lock().unwrap().get(account).cloned()
        }

        fn write(&self, account: &str, text: &str) -> bool {
            if !self.shut {
                let mut held = self.held.lock().unwrap();
                held.insert(account.into(), text.into());
            }
            !self.shut
        }

        fn forget(&self, account: &str) {
            self.held.lock().unwrap().remove(account);
        }
    }

    pub fn services(folder: &tempfile::TempDir, drawer: &Arc<Drawer>) -> Services {
        let store = folder.path().join("connexions.json");
        Services::new(store, Box::new(drawer.clone()), None)
    }

    pub fn draft(name: &str, address: &str) -> Draft {
        Draft {
            id: None,
            name: name.into(),
            address: address.into(),
            keys: Vec::new(),
            zooms: [None, None],
            dense: false,
            referer: None,
            user: None,
            password: None,
            credit: None,
        }
    }

    fn url(services: &Services, service: &Service) -> String {
        match services.learn(service) {
            Known::Open(online) => online.source.url.clone(),
            other => panic!("{other:?}"),
        }
    }

    const PLAIN: &str = "https://a.org/{z}/{x}/{y}.png";

    #[test]
    fn a_key_is_only_in_the_vault() {
        let folder = tempfile::tempdir().unwrap();
        let drawer = Arc::new(Drawer::default());
        let services = services(&folder, &drawer);
        let whole = format!("{PLAIN}?key=SECRET1");
        let saved = services.save(&draft("  Rues ", &whole), None).unwrap();
        assert_eq!(saved.own.name, "Rues");
        assert_eq!(saved.own.service.address, format!("{PLAIN}?key={{key}}"));
        let text = fs::read_to_string(folder.path().join("connexions.json")).unwrap();
        assert!(!text.contains("SECRET1") && text.contains("Rues"));
        assert_eq!(drawer.held.lock().unwrap().len(), 1);
        assert_eq!(url(&services, &saved.own.service), whole);
        let shown = services.reveal(saved.id);
        assert_eq!(shown, Some((vec!["SECRET1".into()], None)));
        // Ce que l'on écrirait dans un journal ne la montre pas non plus.
        let known = services.known(&saved.own.service);
        assert!(!format!("{known:?}").contains("SECRET1"));

        // À la prochaine ouverture, il faut d'abord lire le coffre.
        let next = super::tests::services(&folder, &drawer);
        assert_eq!(next.list(), services.list());
        assert_eq!(next.known(&saved.own.service), Known::Unread);
        assert_eq!(url(&next, &saved.own.service), whole);
        // Retirée, elle emporte sa clé.
        next.remove(saved.id);
        assert!(next.list().is_empty() && drawer.held.lock().unwrap().is_empty());
        assert_eq!(next.learn(&saved.own.service), Known::Locked);
    }

    #[test]
    fn a_connection_changes_without_its_key_being_typed_again() {
        let folder = tempfile::tempdir().unwrap();
        let drawer = Arc::new(Drawer::default());
        let services = services(&folder, &drawer);
        let first = draft("Rues", &format!("{PLAIN}?key=UN&token=DEUX"));
        let saved = services.save(&first, None).unwrap();
        // Une autre carte du même service : seule l'adresse change.
        let other = Draft {
            id: Some(saved.id),
            keys: vec![Held::Stored(0), Held::Stored(1)],
            ..draft(
                "Photos",
                "https://a.org/v2/{z}/{x}/{y}?key={key}&token={key}",
            )
        };
        let now = services.save(&other, None).unwrap();
        assert_eq!((now.id, services.list().len()), (saved.id, 1));
        let expected = "https://a.org/v2/{z}/{x}/{y}?key=UN&token=DEUX";
        assert_eq!(url(&services, &now.own.service), expected);
        assert_eq!(
            drawer.held.lock().unwrap().len(),
            1,
            "l'ancienne est oubliée"
        );
        // La première clé remplacée, la seconde gardée.
        let fresh = Draft {
            keys: vec![Held::Stored(1)],
            address: "https://a.org/v2/{z}/{x}/{y}?key=TROIS&token={key}".into(),
            ..other.clone()
        };
        let now = services.save(&fresh, None).unwrap();
        let expected = "https://a.org/v2/{z}/{x}/{y}?key=TROIS&token=DEUX";
        assert_eq!(url(&services, &now.own.service), expected);
        // Une clé attendue et jamais donnée.
        let lost = Draft {
            keys: Vec::new(),
            ..other
        };
        assert_eq!(services.save(&lost, None), Err("service_key"));
    }

    #[test]
    fn a_pinned_connection_stays_so() {
        let folder = tempfile::tempdir().unwrap();
        let drawer = Arc::new(Drawer::default());
        let first = services(&folder, &drawer);
        // Une liste d'avant les épingles se lit toujours.
        let old =
            r#"[{"id":4,"name":"Rues","address":"https://a.org/{z}/{x}/{y}","zooms":[0,22]}]"#;
        fs::write(&first.store, old).unwrap();
        let again = || Services::new(first.store.clone(), Box::new(drawer.clone()), None);
        let services = again();
        // Il n'y a qu'une connexion.
        let pinned = |services: &Services| services.list()[0].pinned;
        assert!(!pinned(&services));
        services.pin(4, true);
        // Ni un changement, ni une nouvelle ouverture ne l'enlèvent.
        let other = Draft {
            id: Some(4),
            ..draft("Rues claires", PLAIN)
        };
        services.save(&other, None).unwrap();
        let services = again();
        assert!(pinned(&services));
        services.pin(4, false);
        assert!(!pinned(&again()));
    }

    #[test]
    fn what_cannot_work_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let drawer = Arc::new(Drawer {
            shut: true,
            ..Drawer::default()
        });
        let services = services(&folder, &drawer);
        let refused = |draft: Draft| services.save(&draft, None).err();
        let address = Some("service_address");
        assert_eq!(refused(draft("", "https://a.org/carte.png")), address);
        assert_eq!(refused(draft("", "")), address);
        let login = |password: Option<&str>| Draft {
            user: Some("moi".into()),
            password: password.map(str::to_owned),
            ..draft("", PLAIN)
        };
        assert_eq!(refused(login(None)), Some("service_password"));
        assert_eq!(refused(login(Some("mot"))), Some("service_vault"));
        assert!(services.list().is_empty());
        // Sans rien à garder, le coffre ne sert pas. Un nom vide devient celui du serveur.
        let saved = services.save(&draft(" ", PLAIN), None).unwrap();
        assert_eq!(saved.own.name, "a.org");
        // Hors ligne, l'essai échoue.
        let at = Spot {
            place: (4.8, 43.9),
            zoom: 8.0,
        };
        assert_eq!(
            services.save(&draft("", PLAIN), Some(at)),
            Err("service_network")
        );
    }

    #[test]
    fn a_list_from_qgis_becomes_connections() {
        let folder = tempfile::tempdir().unwrap();
        let drawer = Arc::new(Drawer::default());
        let services = services(&folder, &drawer);
        let text = r#"<qgsXYZTilesConnections version="1.0">
            <xyztiles name="Rues" url="https://a.org/{z}/{x}/{y}?key=UN" zmin="2" zmax="18"/>
            <xyztiles name="Privé" url="https://b.org/{z}/{x}/{y}" username="moi" password="mot"/>
            <xyztiles name="Cassée" url="https://c.org/carte"/>
        </qgsXYZTilesConnections>"#;
        assert_eq!(services.import(text), Ok(2));
        let list = services.list();
        assert_eq!(list[0].own.service.zooms, [2, 18]);
        assert_eq!(list[1].own.service.user.as_deref(), Some("moi"));
        let Known::Open(online) = services.learn(&list[1].own.service) else {
            panic!("fermée")
        };
        assert_eq!(online.source.login, Some(("moi".into(), "mot".into())));
        // Le même fichier, une seconde fois, ne double rien.
        assert_eq!(services.import(text), Ok(2));
        assert_eq!(services.list().len(), 2);
        assert_eq!(services.import("<autre/>"), Err("service_file"));
    }

    /// Image d'un pixel.
    const PIXEL: &[u8] = b"\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\x49\x48\x44\x52\x00\x00\x00\x01\x00\x00\x00\x01\x08\x02\x00\x00\x00\x90\x77\x53\xde\x00\x00\x00\x0c\x49\x44\x41\x54\x78\x9c\x63\xf8\xdf\xc0\x00\x00\x04\x01\x01\x80\xc5\x2a\x18\x5d\x00\x00\x00\x00\x49\x45\x4e\x44\xae\x42\x60\x82";

    /// Petit serveur, sur cet ordinateur. Il n'a d'image que pour qui montre `login`, et garde ce
    /// qu'on lui demande.
    fn server(login: Option<&'static str>) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let host = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let kept = asked.clone();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(&stream).lines();
                let lines = std::iter::from_fn(|| lines.next()?.ok());
                let lines: Vec<String> = lines.take_while(|line| !line.is_empty()).collect();
                let text = lines.join("\n");
                let open = login.is_none_or(|login| text.contains(login));
                kept.lock().unwrap().push(text);
                let (status, body) = if open {
                    ("200 OK", PIXEL)
                } else {
                    ("401 No", &b""[..])
                };
                let size = body.len();
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n"
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(body);
            }
        });
        (host, asked)
    }

    /// Les commandes lentes de l'interface s'exécutent là, où attendre le réseau est défendu.
    fn as_a_command<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
        let task = tauri::async_runtime::spawn(async move { work() });
        tauri::async_runtime::block_on(task).expect("la commande s'est arrêtée en route")
    }

    #[test]
    fn a_connection_is_tried_with_all_its_settings() {
        let folder = tempfile::tempdir().unwrap();
        let drawer = Arc::new(Drawer::default());
        // « moi:mot », écrit comme le veut le protocole.
        let (host, asked) = server(Some("Basic bW9pOm1vdA=="));
        let fetcher = HttpFetcher::new("Gisele/essai").ok();
        let store = folder.path().join("connexions.json");
        let services = Arc::new(Services::new(store, Box::new(drawer), fetcher));
        let at = Spot {
            place: (4.8, 43.95),
            zoom: 12.0,
        };
        let own = Draft {
            user: Some("moi".into()),
            password: Some("mot".into()),
            referer: Some("https://mon-site.fr/".into()),
            zooms: [Some(2), Some(5)],
            credit: Some(" © Moi ".into()),
            ..draft("Privé", &format!("{host}/{{z}}/{{x}}/{{y}}.png?key=CLE"))
        };
        let wrong = Draft {
            password: Some("autre".into()),
            ..own.clone()
        };
        let save = |draft: Draft| {
            let services = services.clone();
            as_a_command(move || services.save(&draft, Some(at)))
        };
        assert_eq!(save(wrong).err(), Some("service_refused"));
        let saved = save(own).unwrap();
        // Jamais au-delà du zoom permis, avec la clé, le nom, le mot de passe et le référent.
        let last = asked.lock().unwrap().pop().unwrap().to_lowercase();
        assert!(last.starts_with("get /5/16/11.png?key=cle http"), "{last}");
        assert!(last.contains("referer: https://mon-site.fr/"), "{last}");
        assert!(last.contains("user-agent: gisele/essai"), "{last}");
        assert_eq!(saved.own.service.side, Some(1));
        assert_eq!(saved.own.service.credit.as_deref(), Some("© Moi"));
        // L'aperçu suit le même chemin.
        let preview = move || {
            let Known::Open(online) = services.learn(&saved.own.service) else {
                return Err("fermée");
            };
            services.preview(&online, at)
        };
        assert_eq!(as_a_command(preview).as_deref(), Ok(PIXEL));
    }

    #[test]
    fn a_layer_waits_for_its_key() {
        let folder = tempfile::tempdir().unwrap();
        let drawer = Arc::new(Drawer::default());
        let services = services(&folder, &drawer);
        // Un projet reçu de quelqu'un : la clé n'y est pas.
        let service = Service {
            address: format!("{PLAIN}?key={{key}}"),
            ..world().service
        };
        let named = |service| Named {
            name: "Rues".into(),
            service,
        };
        let mut list = LayerList::default();
        for (id, service) in [(1, service.clone()), (2, world().service)] {
            list.add_images(LayerInfo::of_images(id, named(service)));
        }
        let mut states = |services: &Services| {
            let unread = list.unlock(services).len();
            let states: Vec<_> = list.layers.iter().map(|layer| layer.state).collect();
            let open = list
                .layers
                .iter()
                .filter_map(|l| l.images.as_ref()?.online.as_ref());
            (unread, states, open.count())
        };
        let (wait, ready) = (LayerState::Loading, LayerState::Ready);
        assert_eq!(states(&services), (1, vec![wait, ready], 1));
        services.learn(&service);
        let locked = LayerState::Locked;
        assert_eq!(states(&services), (0, vec![locked, ready], 1));
        // La même adresse, avec sa propre clé : la couche s'ouvre.
        let own = draft("Mes rues", &format!("{PLAIN}?key=MOI"));
        services.save(&own, None).unwrap();
        assert_eq!(states(&services), (0, vec![ready, ready], 2));
    }

    #[test]
    fn a_spot_gives_the_tile_under_it() {
        let at = |zoom| Spot {
            place: (4.8, 43.95),
            zoom,
        };
        assert_eq!(at(5.4).tile([0, 22]), TileId::new(5, 16, 11));
        assert_eq!(at(18.0).tile([0, 5]), TileId::new(5, 16, 11));
        assert_eq!(at(1.0).tile([5, 9]), TileId::new(5, 16, 11));
        let edge = Spot {
            place: (180.0, -89.0),
            zoom: 3.0,
        };
        assert_eq!(edge.tile([0, 22]), TileId::new(3, 7, 7));
    }

    /// Vérification manuelle du vrai coffre : `cargo test -p gisele -- --ignored`.
    #[test]
    #[ignore = "écrit dans le coffre du système, puis efface"]
    fn the_real_vault_keeps_and_forgets() {
        let vault = SystemVault::new();
        let account = "essai.exemple.org/0000";
        assert!(vault.write(account, "clé d'essai"));
        assert_eq!(vault.read(account).as_deref(), Some("clé d'essai"));
        vault.forget(account);
        assert_eq!(vault.read(account), None);
    }
}
