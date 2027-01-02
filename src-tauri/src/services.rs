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

use gisele_core::layer::WorldBounds;
use gisele_core::projection::Projection;
use gisele_core::tile::Tiling;
use gisele_io::address::{self, KEY, digest};
use gisele_io::{
    Catalog, Fetch, FetchError, Field, HttpFetcher, Lost, Pyramid, Sample, Style, TileSource,
    Trouble, Unfit, Wanted, catalog, read_catalog, read_connections, read_info, sample,
};
use serde::{Deserialize, Serialize};

use crate::downloads::Remote;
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
    /// Les mêmes images, faites pour une projection de la carte.
    native: Vec<(Projection, Arc<Online>)>,
    /// Voir [`Service::region`].
    region: Option<[f64; 4]>,
}

impl Online {
    /// Ses images pour cette projection, s'il en a. Sinon, les autres, que la carte déforme.
    pub fn on(self: &Arc<Self>, projection: Projection) -> Arc<Self> {
        let own = self.native.iter().find(|(own, _)| *own == projection);
        own.map_or(self, |(_, online)| online).clone()
    }

    /// Ce que couvrent ses images sur la carte. `None` : le service ne le dit pas.
    pub fn bounds(&self, projection: Projection) -> Option<WorldBounds> {
        let [west, south, east, north] = self.region?;
        // Les bords d'une région sont courbes en Lambert 93 : quelques points le long de chacun.
        let along = |a: f64, b: f64| (0..=8).map(move |k| a + (b - a) * f64::from(k) / 8.0);
        let places =
            along(west, east).flat_map(|lon| along(south, north).map(move |lat| [lon, lat]));
        let places = places.filter(|[lon, lat]| projection.contains(*lon, *lat));
        let bounds = places.map(|[lon, lat]| WorldBounds::point(projection.to_world(lon, lat)));
        bounds.reduce(WorldBounds::union)
    }

    pub fn openstreetmap() -> Arc<Self> {
        static OSM: LazyLock<Arc<Online>> = LazyLock::new(|| {
            Arc::new(Online {
                source: TileSource::openstreetmap(),
                ..Online::default()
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
                ..Online::default()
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
    /// Style de ses images, s'il y en a plusieurs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    /// Tous ceux que propose le service, avec leur légende.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub styles: Vec<Style>,
    /// Adresse où demander ce qu'il y a à un endroit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub info: Option<String>,
    /// Adresse du service dont cette couche fait partie. Ses clés sont rangées à ce nom.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    /// Adresse où un service donne ses données, si elle ne se déduit pas de celle de ses images.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
    /// Découpages propres à cette couche. Vide : celui du web.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pyramids: Vec<Pyramid>,
    /// Ce que couvrent ses images : ouest, sud, est, nord, en degrés.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<[f64; 4]>,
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
    let Tiling {
        zooms, side, dense, ..
    } = Online::world().tiling;
    Named {
        name: "VersaTiles".into(),
        service: Service {
            zooms,
            side: Some(side),
            dense,
            credit: Some("VersaTiles".into()),
            ..Service::new(WORLD)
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
    /// Couches de ce service toujours proposées, elles aussi.
    #[serde(default)]
    pub pins: Vec<Pin>,
    #[serde(flatten)]
    pub own: Named,
}

/// Couche d'un service, gardée parmi les fonds de carte.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pin {
    /// Son nom pour le service.
    pub layer: String,
    #[serde(flatten)]
    pub own: Named,
}

/// Fichier des connexions.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Stored {
    /// Avant que Gisèle propose un service d'elle-même.
    Old(Vec<Connection>),
    Now {
        connections: Vec<Connection>,
    },
}

/// Ses images, et ses données.
const GEOPLATEFORME: [&str; 2] = [
    "https://data.geopf.fr/wmts?SERVICE=WMTS",
    "https://data.geopf.fr/wfs/ows?SERVICE=WFS",
];

/// Ce que l'on demande à un service : ses images, ou ses données.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Side {
    Images,
    Data,
}

/// Service proposé d'office. L'utilisateur peut le supprimer comme un autre.
fn geoplateforme(id: u32) -> Connection {
    Connection {
        id,
        pinned: false,
        pins: Vec::new(),
        own: Named {
            name: "Géoplateforme (IGN)".into(),
            service: Service {
                data: Some(GEOPLATEFORME[1].into()),
                ..Service::new(GEOPLATEFORME[0])
            },
        },
    }
}

/// Liste des couches d'un service.
#[derive(Debug, Default)]
pub struct Listed {
    pub catalog: Catalog,
    /// Clés que le service a mises lui-même dans l'adresse de certaines couches, et qui ne sont pas
    /// celles de l'utilisateur. Une liste qui en a n'est pas écrite sur le disque.
    keys: HashMap<String, Vec<String>>,
}

/// Ce que l'interface montre d'une couche.
#[derive(Serialize)]
pub struct Glimpse<'a> {
    id: &'a str,
    title: &'a str,
    about: Option<&'a str>,
    group: Option<&'a str>,
    keywords: &'a [String],
    styles: &'a [Style],
    trouble: Option<Unfit>,
}

impl Listed {
    /// Cache les clés des adresses que donne le service.
    fn new(mut catalog: Catalog, secret: &Secret) -> Self {
        let mut keys = HashMap::new();
        for offer in &mut catalog.layers {
            let (hidden, found) = address::split(&offer.address);
            if address::join(&hidden, &secret.keys).as_ref() != Some(&offer.address) {
                keys.insert(offer.id.clone(), found.into_iter().flatten().collect());
            }
            offer.address = hidden;
            // Sans la clé qu'il faudrait, mieux vaut ne rien montrer.
            let hide = |address: String| {
                let (hidden, _) = address::split(&address);
                let same = address::join(&hidden, &secret.keys).as_ref() == Some(&address);
                same.then_some(hidden)
            };
            offer.info = offer.info.take().and_then(hide);
            for style in &mut offer.styles {
                style.legend = style.legend.take().and_then(hide);
            }
        }
        Self { catalog, keys }
    }

    pub fn glimpses(&self) -> Vec<Glimpse<'_>> {
        let all = self.catalog.layers.iter().map(|own| Glimpse {
            id: &own.id,
            title: &own.title,
            about: own.about.as_deref(),
            group: own.group.as_deref(),
            keywords: &own.keywords,
            styles: &own.styles,
            trouble: own.trouble,
        });
        all.collect()
    }
}

/// Ce que garde le coffre pour un service. Ne jamais l'afficher.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
struct Secret {
    /// Clés de l'adresse, dans l'ordre.
    keys: Vec<String>,
    password: Option<String>,
}

impl Service {
    pub fn new(address: &str) -> Self {
        Self {
            address: address.into(),
            zooms: ZOOMS,
            side: None,
            dense: false,
            referer: None,
            user: None,
            credit: None,
            style: None,
            styles: Vec::new(),
            info: None,
            server: None,
            data: None,
            pyramids: Vec::new(),
            region: None,
        }
    }

    /// Ce service, pour ses images ou pour ses données. `None` : il n'en a pas.
    fn side(&self, side: Side) -> Option<Self> {
        let whole = address::kind(&self.address).is_some_and(|kind| kind == "WFS");
        let address = match side {
            Side::Images => (!whole).then(|| self.address.clone())?,
            Side::Data => (self.data.clone())
                .unwrap_or_else(|| address::of_service(&self.address, Some("WFS"))),
        };
        // Ses clés restent rangées à son nom.
        Some(Self {
            server: Some(self.address.clone()),
            address,
            ..self.clone()
        })
    }

    /// Vrai si cette adresse est celle d'un service entier, et non d'images.
    pub fn is_server(&self) -> bool {
        !address::is_complete(&self.address)
    }

    fn is_private(&self) -> bool {
        self.user.is_some() || self.address.contains(KEY)
    }

    /// Nom du serveur, pour que l'utilisateur reconnaisse ses clés dans le coffre.
    fn host(&self) -> &str {
        let rest = self.address.split_once("://").map_or("", |(_, rest)| rest);
        let host = rest.split(['/', '?']).next().unwrap_or_default();
        host.rsplit_once('@').map_or(host, |(_, host)| host)
    }

    /// Où ranger la liste de ses couches : il peut en avoir une d'images, et une de données.
    fn list_name(&self) -> String {
        let account = self.account();
        match address::kind(&self.address).as_deref() {
            Some("WFS") => format!("{account}/wfs"),
            _ => account,
        }
    }

    /// Où ranger ses clés. Un projet venu d'ailleurs retrouve ainsi celles que l'on a déjà.
    fn account(&self) -> String {
        let user = self.user.as_deref().unwrap_or_default();
        let address = self.server.as_ref().unwrap_or(&self.address);
        let place = digest(&format!("{address}\n{user}"));
        format!("{}/{place}", self.host())
    }

    fn open(&self, secret: &Secret) -> Option<Online> {
        let login = match &self.user {
            Some(user) => Some((user.clone(), secret.password.clone()?)),
            None => None,
        };
        // Un service WMS montre de lui-même son premier style. Mieux vaut ne pas le nommer : GeoServer
        // refuse celui qu'il annonce pour un groupe de couches.
        let drawn = self.address.contains(catalog::BOX);
        let usual = self.styles.first().map(|own| &own.id);
        let style = self
            .style
            .as_ref()
            .filter(|own| !drawn || Some(*own) != usual);
        let style = address::encode(style.map_or("", |own| own));
        let address = self.address.replace(catalog::STYLE, &style);
        let info = self
            .info
            .as_ref()
            .map(|info| info.replace(catalog::STYLE, &style));
        let source = TileSource {
            referer: self.referer.clone(),
            login,
            folder: digest(&address),
            info: info.and_then(|info| address::join(&info, &secret.keys)),
            ..TileSource::new(address::join(&address, &secret.keys)?)
        };
        if !self.pyramids.is_empty() {
            return self.open_pyramids(&source);
        }
        let plain = Tiling::default();
        Some(Online {
            source,
            tiling: Tiling {
                zooms: self.zooms,
                side: self.side.unwrap_or(plain.side),
                dense: self.dense,
                ..plain
            },
            native: Vec::new(),
            region: self.region,
        })
    }

    /// Le premier découpage sert partout, et les autres sur la carte qui a leur projection.
    fn open_pyramids(&self, source: &TileSource) -> Option<Online> {
        let all = self.pyramids.iter().filter_map(|pyramid| {
            let online = Online {
                source: TileSource {
                    url: (source.url).replace(catalog::SET, &address::encode(&pyramid.set)),
                    info: (source.info.as_ref())
                        .map(|info| info.replace(catalog::SET, &address::encode(&pyramid.set))),
                    folder: digest(&format!("{}\n{}", source.folder, pyramid.set)),
                    pyramid: Some(Arc::new(pyramid.clone())),
                    ..source.clone()
                },
                tiling: pyramid.tiling()?,
                native: Vec::new(),
                region: self.region,
            };
            Some((Projection::from_code(pyramid.crs), online))
        });
        let mut all = all.collect::<Vec<_>>().into_iter();
        let (own, first) = all.next()?;
        let native = all.filter_map(|(projection, online)| Some((projection?, Arc::new(online))));
        Some(Online {
            native: native.filter(|(other, _)| Some(*other) != own).collect(),
            ..first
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
    /// Cet endroit s'il est dans la région. Sinon son milieu, d'assez loin pour la voir en entier.
    pub fn in_region(self, region: Option<[f64; 4]>) -> Self {
        let Some([west, south, east, north]) = region else {
            return self;
        };
        let (lon, lat) = self.place;
        if (west..=east).contains(&lon) && (south..=north).contains(&lat) {
            return self;
        }
        let size = (east - west).max(north - south).max(1e-6);
        Self {
            place: ((west + east) / 2.0, (south + north) / 2.0),
            zoom: (360.0 / size).log2().clamp(0.0, self.zoom.max(14.0)),
        }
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
    /// Listes de couches déjà lues, rangées comme les clés.
    lists: Mutex<HashMap<String, Arc<Listed>>>,
}

/// Attend le réseau depuis un fil à part : ceux où s'exécutent les commandes de l'interface n'en ont
/// pas le droit.
fn apart<T: Send>(ask: impl FnOnce() -> T + Send) -> Option<T> {
    thread::scope(|scope| scope.spawn(ask).join()).ok()
}

fn filled(text: Option<String>) -> Option<String> {
    let text = text?.trim().to_owned();
    (!text.is_empty()).then_some(text)
}

fn next_id(list: &[Connection]) -> u32 {
    list.iter().map(|own| own.id).max().unwrap_or_default() + 1
}

impl Services {
    pub fn new(store: PathBuf, vault: Box<dyn Vault>, fetcher: Option<HttpFetcher>) -> Self {
        let stored = fs::read(&store).ok();
        let stored = stored.and_then(|text| serde_json::from_slice(&text).ok());
        let connections = match stored.unwrap_or(Stored::Old(Vec::new())) {
            Stored::Now { mut connections } => {
                // Ses données sont venues après ses images.
                for own in &mut connections {
                    let service = &mut own.own.service;
                    if service.address == GEOPLATEFORME[0] && service.data.is_none() {
                        service.data = Some(GEOPLATEFORME[1].into());
                    }
                }
                connections
            }
            // Proposée une seule fois : supprimée, elle ne revient pas.
            Stored::Old(mut connections) => {
                connections.insert(0, geoplateforme(next_id(&connections)));
                connections
            }
        };
        Self {
            fetcher,
            vault,
            store,
            connections: Mutex::new(connections),
            secrets: Mutex::default(),
            lists: Mutex::default(),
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

    /// Oublie les clés et la liste d'un service, si aucune connexion ne s'en sert plus.
    fn release(&self, service: &Service) {
        let account = service.account();
        let used = |own: &Connection| own.own.service.account() == account;
        if self.list().iter().any(used) {
            return;
        }
        for side in [Side::Images, Side::Data] {
            let Some(own) = service.side(side).filter(|_| service.is_server()) else {
                continue;
            };
            let name = own.list_name();
            let _ = fs::remove_file(self.list_file(&name));
            self.lists.lock().unwrap().remove(&name);
        }
        if service.is_private() {
            self.vault.forget(&account);
            self.secrets.lock().unwrap().insert(account, None);
        }
    }

    /// Change la liste des connexions, et l'enregistre.
    fn change<T>(&self, change: impl FnOnce(&mut Vec<Connection>) -> T) -> T {
        let mut list = self.connections.lock().unwrap();
        let result = change(&mut list);
        let stored = Stored::Now {
            connections: list.clone(),
        };
        if let Ok(text) = serde_json::to_vec_pretty(&stored) {
            let _ = self.store.parent().map(fs::create_dir_all);
            let _ = fs::write(&self.store, text);
        }
        result
    }

    /// Première image d'un service, autour d'un endroit.
    fn look(&self, online: &Online, at: Spot) -> Result<Sample, Trouble> {
        let fetcher = self.fetcher.as_ref().ok_or(Trouble::Network)?;
        let fetcher = fetcher.to(&online.source);
        let [least, _] = online.tiling.zooms;
        let tile = online.tiling.sample(at.place, at.zoom);
        apart(|| sample(&online.source, &fetcher, tile, least)).unwrap_or(Err(Trouble::Network))
    }

    /// Demande à un service la liste de ses couches. Dit aussi de quel type il est.
    fn ask(
        &self,
        service: &Service,
        secret: &Secret,
    ) -> Result<(Listed, &'static str), &'static str> {
        let network = Trouble::Network.code();
        let source = TileSource {
            referer: service.referer.clone(),
            login: service.user.clone().zip(secret.password.clone()),
            ..TileSource::default()
        };
        let fetcher = self.fetcher.as_ref().ok_or(network)?;
        let fetcher = fetcher.to(&source).patient();
        let address = address::join(&service.address, &secret.keys).ok_or("service_key")?;
        let read = |(kind, version): (&'static str, &str)| {
            let asked = address::of_list(&address, kind, version);
            match fetcher.fetch(&asked, None) {
                Ok(response) => {
                    let found = read_catalog(&response.body.unwrap_or_default(), &asked);
                    let found = found.map_err(|_| "service_list")?;
                    Ok((Listed::new(found, secret), kind))
                }
                Err(FetchError::Status(401 | 403)) => Err(Trouble::Refused.code()),
                Err(FetchError::Status(_)) => Err("service_list"),
                Err(FetchError::Network) => Err(network),
            }
        };
        let mut kinds = vec![("WMS", "1.3.0"), ("WMTS", "1.0.0"), ("WFS", "2.0.0")];
        // Le plus probable d'abord, ou seulement celui que nomme l'adresse.
        let plain = address.to_ascii_lowercase();
        kinds.sort_by_key(|(kind, _)| !plain.contains(&kind.to_ascii_lowercase()));
        if let Some(kind) = address::kind(&address) {
            kinds.retain(|(own, _)| *own == kind);
        }
        let all = || {
            let mut found = Err("service_list");
            for kind in kinds {
                found = read(kind);
                // Un service muet ou fermé ne le sera pas moins à la seconde demande.
                if !matches!(found, Err("service_list")) {
                    break;
                }
            }
            found
        };
        apart(all).unwrap_or(Err(network))
    }

    /// Fichier où garder la liste d'un service : elle peut être longue à venir.
    fn list_file(&self, account: &str) -> PathBuf {
        let folder = self.store.with_file_name("flux");
        folder.join(format!("{}.json", digest(account)))
    }

    fn keep_list(&self, service: &Service, listed: Listed) -> Arc<Listed> {
        let account = service.list_name();
        let file = self.list_file(&account);
        if let (true, Ok(text)) = (listed.keys.is_empty(), serde_json::to_vec(&listed.catalog)) {
            let _ = file.parent().map(fs::create_dir_all);
            let _ = fs::write(file, text);
        }
        let listed = Arc::new(listed);
        self.lists.lock().unwrap().insert(account, listed.clone());
        listed
    }

    /// Liste déjà lue, sans rien demander au réseau.
    fn known_list(&self, service: &Service) -> Option<Arc<Listed>> {
        let account = service.list_name();
        let known = self.lists.lock().unwrap().get(&account).cloned();
        known.or_else(|| {
            let text = fs::read(self.list_file(&account)).ok()?;
            let listed = Arc::new(Listed {
                catalog: serde_json::from_slice(&text).ok()?,
                keys: HashMap::new(),
            });
            self.lists.lock().unwrap().insert(account, listed.clone());
            Some(listed)
        })
    }

    /// Couches d'un service. `again` : la lui redemander, même si on l'a déjà.
    pub fn layers(&self, id: u32, side: Side, again: bool) -> Result<Arc<Listed>, &'static str> {
        let service = self.get(id).ok_or("service_gone")?.service;
        let service = service.side(side).ok_or("service_no_images")?;
        if let Some(listed) = self.known_list(&service).filter(|_| !again) {
            return Ok(listed);
        }
        if self.learn(&service) == Known::Locked {
            return Err("service_key");
        }
        let secrets = self.secrets.lock().unwrap();
        let secret = secrets.get(&service.account()).cloned().flatten();
        drop(secrets);
        let (listed, _) =
            self.ask(&service, &secret.unwrap_or_default())
                .map_err(|code| match (side, code) {
                    (Side::Data, "service_list") => "service_no_data",
                    _ => code,
                })?;
        Ok(self.keep_list(&service, listed))
    }

    /// Entités d'une couche d'un service, à télécharger. `zone` : voir [`Remote::zone`].
    pub fn features(
        &self,
        id: u32,
        layer: &str,
        zone: Option<[f64; 4]>,
    ) -> Option<(String, Remote)> {
        let server = self.get(id)?.service;
        let listed = self.known_list(&server.side(Side::Data)?)?;
        let offer = (listed.catalog.layers.iter()).find(|offer| offer.id == layer)?;
        let parts = offer.parts.filter(|_| offer.trouble.is_none())?;
        // Une clé que le service a mise lui-même dans ses adresses : rien ne dit qu'elle dure.
        if listed.keys.contains_key(layer) {
            return None;
        }
        let service = Service {
            referer: server.referer,
            user: server.user,
            credit: server.credit.or_else(|| listed.catalog.provider.clone()),
            server: Some(server.address),
            region: offer.region,
            ..Service::new(&offer.address)
        };
        let remote = Remote {
            service,
            parts,
            zone,
        };
        Some((offer.title.clone(), remote))
    }

    /// De quoi télécharger une couche, ou compter ses entités.
    pub fn wanted(&self, remote: &Remote) -> Result<(Wanted, HttpFetcher), Lost> {
        let Known::Open(online) = self.learn(&remote.service) else {
            return Err(Lost::Refused);
        };
        let fetcher = self.fetcher.as_ref().ok_or(Lost::Network)?;
        let wanted = Wanted {
            address: online.source.url.clone(),
            parts: remote.parts,
            zone: remote.zone,
        };
        Ok((wanted, fetcher.to(&online.source)))
    }

    /// Nombre d'entités d'une couche. `None` : le service ne sait pas les compter.
    pub fn count(&self, remote: &Remote) -> Result<Option<usize>, &'static str> {
        let (wanted, fetcher) = self.wanted(remote).map_err(Lost::code)?;
        let count = apart(|| wanted.count(&fetcher));
        count
            .unwrap_or(Ok(None))
            .map_err(|error| Lost::from(error).code())
    }

    /// Couche d'un service, prête à être montrée. `style` : `None` pour celui du service.
    pub fn offered(&self, id: u32, layer: &str, style: Option<&str>) -> Option<Named> {
        let server = self.get(id)?.service;
        let listed = self.known_list(&server.side(Side::Images)?)?;
        let offer = (listed.catalog.layers.iter()).find(|offer| offer.id == layer)?;
        if offer.trouble.is_some() {
            return None;
        }
        let styles = || offer.styles.iter().map(|style| &style.id);
        let style = style.and_then(|style| styles().find(|own| *own == style));
        let pyramids = offer.pyramids();
        let pyramid = pyramids.first()?;
        let mut service = Service {
            zooms: pyramid.tiling()?.zooms,
            side: Some(pyramid.side),
            referer: server.referer.clone(),
            user: server.user.clone(),
            credit: (server.credit)
                .or_else(|| offer.credit.clone())
                .or_else(|| listed.catalog.provider.clone()),
            style: style.or_else(|| styles().next()).cloned(),
            styles: offer.styles.clone(),
            info: offer.info.clone(),
            server: Some(server.address),
            region: offer.region,
            pyramids,
            ..Service::new(&offer.address)
        };
        if let Some(keys) = listed.keys.get(layer) {
            // Cette couche a ses propres clés : elle a donc sa propre place dans le coffre.
            service.server = None;
            let secret = Secret {
                keys: keys.clone(),
                password: self.reveal(id).and_then(|(_, password)| password),
            };
            self.keep(&service, secret).then_some(())?;
        }
        Some(Named {
            name: offer.title.clone(),
            service,
        })
    }

    /// Image de la légende d'une couche, dans son style.
    pub fn legend(&self, service: &Service) -> Result<Vec<u8>, &'static str> {
        let network = Trouble::Network.code();
        let Known::Open(online) = self.learn(service) else {
            return Err("service_key");
        };
        let style = (service.styles.iter()).find(|own| Some(&own.id) == service.style.as_ref());
        let legend = style.and_then(|own| own.legend.as_ref());
        let account = service.account();
        let secret = self
            .secrets
            .lock()
            .unwrap()
            .get(&account)
            .cloned()
            .flatten();
        let keys = secret.map(|secret| secret.keys).unwrap_or_default();
        let url = legend.and_then(|legend| address::join(legend, &keys));
        let url = url.ok_or("service_nothing")?;
        let fetcher = self.fetcher.as_ref().ok_or(network)?.to(&online.source);
        let found = apart(|| fetcher.fetch(&url, None)).unwrap_or(Err(FetchError::Network));
        found.ok().and_then(|found| found.body).ok_or(network)
    }

    /// Demande à un service ce qu'il y a à un endroit. Voir [`TileSource::info_url`].
    pub fn identify(
        &self,
        online: &Online,
        (place, pixel): ([f64; 2], f64),
    ) -> Result<Vec<Vec<Field>>, &'static str> {
        let network = Trouble::Network.code();
        let Some(url) = online.source.info_url(place, pixel) else {
            return Ok(Vec::new());
        };
        let fetcher = self.fetcher.as_ref().ok_or(network)?.to(&online.source);
        match apart(|| fetcher.fetch(&url, None)) {
            Some(Ok(found)) => Ok(read_info(&found.body.unwrap_or_default())),
            // Il n'a rien là, ou ne sait pas le dire.
            Some(Err(FetchError::Status(_))) => Ok(Vec::new()),
            _ => Err(network),
        }
    }

    /// Garde une couche d'un service parmi les fonds de carte, ou l'en retire.
    pub fn pin_layer(&self, id: u32, layer: &str, style: Option<&str>, pinned: bool) {
        let offered = pinned.then(|| self.offered(id, layer, style)).flatten();
        self.change(|list| {
            let Some(own) = list.iter_mut().find(|own| own.id == id) else {
                return;
            };
            own.pins.retain(|pin| pin.layer != layer);
            own.pins.extend(offered.map(|own| Pin {
                layer: layer.to_owned(),
                own,
            }));
        });
    }

    pub fn pinned(&self, id: u32, layer: &str) -> Option<Named> {
        let list = self.connections.lock().unwrap();
        let own = list.iter().find(|own| own.id == id)?;
        let pin = own.pins.iter().find(|pin| pin.layer == layer)?;
        Some(pin.own.clone())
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
        let partial = ["{z}", "{x}", "{y}", "{-y}"]
            .iter()
            .any(|part| address.contains(part));
        if !address::is_complete(&address) && (partial || !address::is_web(&address)) {
            return Err("service_address");
        }
        let user = filled(draft.user.clone());
        let password = filled(draft.password.clone()).or(stored.password);
        let [least, most] = [0, 1].map(|k| draft.zooms[k].unwrap_or(ZOOMS[k]).min(ZOOMS[1]));
        let service = Service {
            dense: draft.dense || address.contains("@2x"),
            zooms: [least, most.max(least)],
            referer: filled(draft.referer.clone()),
            credit: filled(draft.credit.clone()),
            user,
            ..Service::new(&address)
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
        let mut listed = None;
        if service.is_server() {
            let asked = at.map(|_| self.ask(&service, &secret)).transpose()?;
            let known = address::kind(&service.address);
            let (found, kind) = asked.unzip();
            let kind = kind.map(str::to_owned).or(known);
            service.address = address::of_service(&service.address, kind.as_deref());
            listed = found;
        } else if let Some(at) = at {
            let online = service.open(&secret).ok_or("service_key")?;
            let found = self.look(&online, at).map_err(Trouble::code)?;
            service.side = Some(found.image.width);
        }
        if !self.keep(&service, secret) {
            return Err("service_vault");
        }
        let listed = listed.map(|listed| self.keep_list(&service, listed));
        let title = listed
            .as_ref()
            .and_then(|listed| listed.catalog.title.as_deref());
        let name = match draft.name.trim() {
            "" => title.unwrap_or(service.host()),
            name => name,
        };
        let own = Named {
            name: name.to_owned(),
            service,
        };
        let before = draft.id.and_then(|id| self.get(id));
        let saved = self.change(|list| {
            if let Some(there) = list.iter_mut().find(|there| Some(there.id) == draft.id) {
                // Les couches épinglées d'un autre service n'ont plus rien à faire là.
                if there.own.service.account() != own.service.account() {
                    there.pins.clear();
                }
                there.own = own;
                return there.clone();
            }
            list.push(Connection {
                id: next_id(list),
                pinned: false,
                pins: Vec::new(),
                own,
            });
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

    /// Ajoute les connexions d'un fichier XML, tel que QGIS les exporte, et dit combien. Un service
    /// entier sera interrogé quand on y entrera. Une connexion de même nom et de
    /// même adresse est remplacée.
    pub fn import(&self, text: &str) -> Result<usize, &'static str> {
        let found = read_connections(text).map_err(|_| "service_file")?;
        let mut count = 0;
        for own in found {
            let (mut address, _) = address::split(&own.url);
            // Une adresse incomplète n'empêche pas de prendre les autres.
            if !own.whole && !address::is_complete(&address) {
                continue;
            }
            if own.whole {
                address = address::of_service(&address, address::kind(&address).as_deref());
            }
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

    use gisele_core::camera::Camera;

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
        // Sans le service proposé d'office.
        if !store.exists() {
            fs::write(&store, r#"{"connections":[]}"#).unwrap();
        }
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
        let pinned = |services: &Services| {
            let list = services.list();
            list.iter().any(|own| own.id == 4 && own.pinned)
        };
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
        for partial in ["a.org/{z}/{x}/{y}", "https://a.org/{z}/carte.png", "carte"] {
            assert_eq!(refused(draft("", partial)), address, "{partial}");
        }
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
        // Les services entiers ont leur propre fichier.
        let whole = r#"<qgsWMSConnections version="1.0">
            <wms name="Géologie" url="https://g.org/geologie?request=GetCapabilities" username=""/>
            <wms name="Tuiles" url="https://t.org/wmts?SERVICE=WMTS&amp;apikey=CLE"/>
        </qgsWMSConnections>"#;
        for _ in 0..2 {
            assert_eq!(services.import(whole), Ok(2));
        }
        let addresses: Vec<String> = (services.list().into_iter().skip(2))
            .map(|own| own.own.service.address)
            .collect();
        let expected = [
            "https://g.org/geologie",
            "https://t.org/wmts?apikey={key}&SERVICE=WMTS",
        ];
        assert_eq!(addresses, expected);
        assert_eq!(services.import("<autre/>"), Err("service_file"));
    }

    /// Image d'un pixel.
    const PIXEL: &[u8] = b"\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\x49\x48\x44\x52\x00\x00\x00\x01\x00\x00\x00\x01\x08\x02\x00\x00\x00\x90\x77\x53\xde\x00\x00\x00\x0c\x49\x44\x41\x54\x78\x9c\x63\xf8\xdf\xc0\x00\x00\x04\x01\x01\x80\xc5\x2a\x18\x5d\x00\x00\x00\x00\x49\x45\x4e\x44\xae\x42\x60\x82";

    /// Une couche en deux projections, et une qui n'est pas une image.
    const LIST: &str = r#"<Capabilities xmlns:ows="x">
        <ows:ServiceIdentification><ows:Title>Cartes</ows:Title></ows:ServiceIdentification>
        <ows:ServiceProvider><ows:ProviderName>Moi</ows:ProviderName></ows:ServiceProvider>
        <Contents><Layer><ows:Title>Les bois</ows:Title><ows:WGS84BoundingBox>
        <ows:LowerCorner>-5 41</ows:LowerCorner><ows:UpperCorner>10 51</ows:UpperCorner>
        </ows:WGS84BoundingBox><ows:Identifier>bois</ows:Identifier>
        <Style><ows:Identifier>clair</ows:Identifier></Style>
        <Style><ows:Identifier>sombre</ows:Identifier></Style><Format>image/png</Format>
        <TileMatrixSetLink><TileMatrixSet>L93</TileMatrixSet></TileMatrixSetLink>
        <TileMatrixSetLink><TileMatrixSet>PM</TileMatrixSet></TileMatrixSetLink></Layer>
        <Layer><ows:Title>Relief</ows:Title><ows:Identifier>relief</ows:Identifier>
        <Format>image/x-bil</Format></Layer>
        <TileMatrixSet><ows:Identifier>PM</ows:Identifier><ows:SupportedCRS>EPSG:3857
        </ows:SupportedCRS><TileMatrix><ows:Identifier>0</ows:Identifier><ScaleDenominator>
        559082264.0287178</ScaleDenominator><TopLeftCorner>-20037508.3428 20037508.3428
        </TopLeftCorner><TileWidth>256</TileWidth><TileHeight>256</TileHeight><MatrixWidth>1
        </MatrixWidth><MatrixHeight>1</MatrixHeight></TileMatrix></TileMatrixSet>
        <TileMatrixSet><ows:Identifier>L93</ows:Identifier><ows:SupportedCRS>EPSG:2154
        </ows:SupportedCRS><TileMatrix><ows:Identifier>0</ows:Identifier><ScaleDenominator>
        16000000</ScaleDenominator><TopLeftCorner>0 7200000</TopLeftCorner><TileWidth>256
        </TileWidth><TileHeight>256</TileHeight><MatrixWidth>1</MatrixWidth><MatrixHeight>1
        </MatrixHeight></TileMatrix></TileMatrixSet></Contents></Capabilities>"#;

    /// La même chose en WMS, avec une légende et de quoi répondre à un clic.
    const DRAWN: &str = r#"<WMS_Capabilities version="1.3.0"><Service><Title>Sols</Title></Service>
        <Capability><Request><GetMap><Format>image/png</Format></GetMap><GetFeatureInfo>
        <Format>application/json</Format></GetFeatureInfo></Request><Layer><CRS>EPSG:3857</CRS>
        <CRS>EPSG:2154</CRS><EX_GeographicBoundingBox><westBoundLongitude>-5</westBoundLongitude>
        <eastBoundLongitude>10</eastBoundLongitude><southBoundLatitude>41</southBoundLatitude>
        <northBoundLatitude>51</northBoundLatitude></EX_GeographicBoundingBox>
        <Layer queryable="1"><Name>sols</Name><Title>Les sols</Title><Style><Name>a</Name>
        <LegendURL><OnlineResource href="http://localhost/legende?style=a"/></LegendURL></Style>
        <Style><Name>b</Name></Style></Layer></Layer></Capability></WMS_Capabilities>"#;
    /// La même chose en WFS.
    const GIVEN: &str = r#"<WFS_Capabilities version="2.0.0"><OperationsMetadata>
        <Operation name="GetFeature"><Parameter name="outputFormat"><AllowedValues>
        <Value>application/json</Value></AllowedValues></Parameter></Operation>
        </OperationsMetadata><FeatureTypeList><FeatureType><Name>sols</Name><Title>Les sols</Title>
        </FeatureType></FeatureTypeList></WFS_Capabilities>"#;
    const CLICK: &[u8] = br#"{"features":[{"properties":{"code":"Cb"}}]}"#;

    /// Petit serveur, sur cet ordinateur. Il n'a d'image que pour qui montre `login`, et garde ce
    /// qu'on lui demande.
    /// Il donne aussi la liste de ses couches.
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
                let listing = text.contains("GetCapabilities");
                let drawn = text.contains("SERVICE=WMS");
                let given = text.contains("SERVICE=WFS");
                let clicked = text.contains("GetFeatureInfo");
                kept.lock().unwrap().push(text);
                let (status, body) = match (open, listing) {
                    (false, _) => ("401 No", &b""[..]),
                    (true, true) if drawn => ("200 OK", DRAWN.as_bytes()),
                    (true, true) if given => ("200 OK", GIVEN.as_bytes()),
                    (true, true) => ("200 OK", LIST.as_bytes()),
                    (true, false) if clicked => ("200 OK", CLICK),
                    (true, false) => ("200 OK", PIXEL),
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
    fn a_service_gives_its_layers() {
        let folder = tempfile::tempdir().unwrap();
        let drawer = Arc::new(Drawer::default());
        let store = folder.path().join("connexions.json");
        let (host, asked) = server(None);
        let open = |fetcher| Services::new(store.clone(), Box::new(drawer.clone()), fetcher);
        let services = Arc::new(open(HttpFetcher::new("Gisele/essai").ok()));
        // La Géoplateforme est là d'office. Supprimée, elle ne revient pas.
        let first = services.list().remove(0);
        assert!(first.own.service.is_server());
        let data = first.own.service.side(Side::Data).unwrap();
        assert_eq!(data.address, GEOPLATEFORME[1]);
        services.remove(first.id);
        assert!(open(None).list().is_empty());

        let at = Spot {
            place: (4.8, 43.95),
            zoom: 12.0,
        };
        // Une adresse copiée avec sa demande, et sans donner de nom.
        let address = format!("{host}/wmts?request=GetCapabilities&key=SECRET1&version=1.0.0");
        let own = services.clone();
        let save = move || own.save(&draft("", &address), Some(at));
        let saved = as_a_command(save).unwrap();
        assert_eq!(saved.own.name, "Cartes");
        let kept = format!("{host}/wmts?key={{key}}&SERVICE=WMTS");
        assert_eq!(saved.own.service.address, kept);

        // Sa liste n'est demandée qu'une fois, même après avoir fermé Gisèle, et sans la clé.
        let count = asked.lock().unwrap().len();
        let listed = open(None).layers(saved.id, Side::Images, false).unwrap();
        let text = serde_json::to_string(&listed.glimpses()).unwrap();
        assert!(
            text.contains(r#""id":"relief","title":"Relief""#) && text.contains("service_format")
        );
        assert_eq!(asked.lock().unwrap().len(), count);
        for file in [
            store.clone(),
            services.list_file(&saved.own.service.account()),
        ] {
            assert!(!fs::read_to_string(file).unwrap().contains("SECRET1"));
        }

        // Une couche partage la clé du service, et prend ses images dans la projection de la carte.
        let offered = services.offered(saved.id, "bois", Some("sombre")).unwrap();
        assert_eq!(
            (&*offered.name, offered.service.credit.as_deref()),
            ("Les bois", Some("Moi"))
        );
        assert_eq!(services.offered(saved.id, "relief", None), None);
        let Known::Open(online) = services.learn(&offered.service) else {
            panic!("fermée")
        };
        let url = |projection| {
            let own = online.on(projection);
            own.source.tile_url(own.tiling.sample(at.place, 0.0))
        };
        let end = |set: &str| {
            format!(
                "{host}/wmts?key=SECRET1&SERVICE=WMTS&REQUEST=GetTile&VERSION=1.0.0&LAYER=bois\
                 &STYLE=sombre&FORMAT=image%2Fpng&TILEMATRIXSET={set}&TILEMATRIX=0&TILECOL=0&TILEROW=0"
            )
        };
        // « Zoomer sur la couche » : là où le service dit avoir des images.
        let bounds = online.bounds(Projection::WebMercator).unwrap();
        let [x, y] = Projection::WebMercator.to_world(4.8, 43.95);
        assert!((bounds.min[0]..bounds.max[0]).contains(&x));
        assert!((bounds.min[1]..bounds.max[1]).contains(&y));
        assert!(online.bounds(Projection::Lambert93).is_some());
        assert_eq!(url(Projection::WebMercator), end("PM"));
        assert_eq!(url(Projection::Wgs84), end("PM"));
        assert_eq!(url(Projection::Lambert93), end("L93"));
        let preview = move || services.preview(&online, at).map(|image| (image, services));
        let (image, services) = as_a_command(preview).unwrap();
        assert_eq!(image, PIXEL);

        // Épinglée, elle reste connue sans sa liste.
        services.pin_layer(saved.id, "bois", Some("sombre"), true);
        services.pin_layer(saved.id, "bois", Some("sombre"), true);
        let later = open(None);
        assert_eq!(later.list()[0].pins.len(), 1);
        assert_eq!(later.pinned(saved.id, "bois"), Some(offered));
        later.pin_layer(saved.id, "bois", None, false);
        assert!(later.list()[0].pins.is_empty());

        // Une page qui n'est pas un service.
        let wrong = draft("Rien", "https://a.org/{z}/carte");
        assert_eq!(later.save(&wrong, None), Err("service_address"));
        // Supprimée, il ne reste ni sa clé, ni sa liste.
        later.remove(saved.id);
        assert!(drawer.held.lock().unwrap().is_empty());
        assert_eq!(fs::read_dir(folder.path().join("flux")).unwrap().count(), 0);
    }

    #[test]
    fn a_drawn_service_has_a_legend_and_answers_clicks() {
        let folder = tempfile::tempdir().unwrap();
        let drawer = Arc::new(Drawer::default());
        let (host, asked) = server(None);
        let store = folder.path().join("connexions.json");
        let fetcher = HttpFetcher::new("Gisele/essai").ok();
        let services = Arc::new(Services::new(store, Box::new(drawer), fetcher));
        let at = Spot {
            place: (4.8, 43.95),
            zoom: 12.0,
        };
        // L'adresse ne dit pas de quel type est le service : c'est lui qui le dit.
        let own = services.clone();
        let address = format!("{host}/ows?key=SECRET1");
        let saved = as_a_command(move || own.save(&draft("", &address), Some(at))).unwrap();
        let kept = format!("{host}/ows?key={{key}}&SERVICE=WMS");
        assert_eq!(
            (&*saved.own.name, &*saved.own.service.address),
            ("Sols", &*kept)
        );

        let mut offered = services.offered(saved.id, "sols", None).unwrap();
        assert_eq!(offered.service.style.as_deref(), Some("a"));
        let Known::Open(online) = services.learn(&offered.service) else {
            panic!("fermée")
        };
        for (projection, system) in [
            (Projection::Lambert93, "CRS=EPSG:2154"),
            (Projection::Wgs84, "CRS=EPSG:3857"),
        ] {
            let own = online.on(projection);
            let url = own.source.tile_url(own.tiling.sample(at.place, 12.0));
            assert!(
                url.contains(system) && url.contains("key=SECRET1&"),
                "{url}"
            );
            assert!(url.contains("STYLES=&") && url.contains("WIDTH=1024"));
        }
        // Le clic et la légende partent avec la clé, et vers l'adresse qui a répondu.
        let camera = Camera {
            center: Projection::Lambert93.to_world(4.8, 43.95),
            zoom: 12.0,
            projection: Projection::Lambert93,
            ..Camera::default()
        };
        let native = online.on(Projection::Lambert93);
        let place = camera.place_in(&native.tiling, camera.center).unwrap();
        let away = Projection::Lambert93.to_world(-74.0, 40.7);
        assert_eq!(camera.place_in(&native.tiling, away), None);
        let (own, service) = (services.clone(), offered.service.clone());
        let found = as_a_command(move || (own.identify(&native, place), own.legend(&service)));
        let fields = found.0.unwrap();
        assert_eq!((&*fields[0][0].name, fields.len()), ("code", 1));
        assert_eq!(found.1.as_deref(), Ok(PIXEL));
        let calls = asked.lock().unwrap().clone();
        let last = |k: usize| calls[calls.len() - k].lines().next().unwrap().to_owned();
        assert!(
            last(1).starts_with("GET /legende?style=a&key=SECRET1 "),
            "{}",
            last(1)
        );
        assert!(last(2).contains("QUERY_LAYERS=sols") && last(2).contains("CRS=EPSG:2154"));
        // Le même service donne aussi ses données, avec la même clé, et garde deux listes.
        let own = services.clone();
        let listed = as_a_command(move || own.layers(saved.id, Side::Data, false)).unwrap();
        assert_eq!(listed.catalog.layers[0].title, "Les sols");
        let (name, remote) = services.features(saved.id, "sols", None).unwrap();
        assert_eq!((&*name, remote.parts.page), ("Les sols", None));
        let (wanted, _) = services.wanted(&remote).unwrap();
        assert!(
            wanted
                .address
                .contains("/ows?key=SECRET1&SERVICE=WFS&REQUEST=GetFeature")
        );
        let text = serde_json::to_string(&remote).unwrap();
        assert!(!text.contains("SECRET1"), "{text}");
        assert_eq!(serde_json::from_str::<Remote>(&text).unwrap(), remote);
        let lists = || fs::read_dir(folder.path().join("flux")).unwrap().count();
        assert_eq!(lists(), 2);
        // Un autre style a d'autres images, et pas de légende ici.
        offered.service.style = Some("b".into());
        let Known::Open(other) = services.learn(&offered.service) else {
            panic!("fermée")
        };
        assert_ne!(other.source.folder, online.source.folder);
        assert!(other.source.url.contains("STYLES=b&"));
        assert_eq!(services.legend(&offered.service), Err("service_nothing"));
        services.remove(saved.id);
        assert_eq!(lists(), 0);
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
        // Une couche ailleurs se montre par son milieu, d'assez loin pour la voir en entier.
        let region = [55.0, -21.5, 56.0, -20.5];
        let away = at(12.0).in_region(Some(region));
        assert_eq!(away.place, (55.5, -21.0));
        assert!((8.0..9.0).contains(&away.zoom));
        let here = at(12.0).in_region(Some([-5.0, 41.0, 10.0, 51.0]));
        assert_eq!((here.place, here.zoom), ((4.8, 43.95), 12.0));
        assert_eq!(at(12.0).in_region(None).place, here.place);
    }

    /// Vérification manuelle de la vraie Géoplateforme : `cargo test -p gisele -- --ignored`.
    #[test]
    #[ignore = "interroge la Géoplateforme de l'IGN"]
    fn the_real_geoplateforme_answers() {
        let folder = tempfile::tempdir().unwrap();
        let store = folder.path().join("connexions.json");
        let fetcher = HttpFetcher::new("Gisele/essai").ok();
        let services = Services::new(store, Box::new(Arc::new(Drawer::default())), fetcher);
        let id = services.list()[0].id;
        let listed = services.layers(id, Side::Images, false).unwrap();
        let good = listed
            .glimpses()
            .iter()
            .filter(|own| own.trouble.is_none())
            .count();
        assert!(good > 500, "{good}");
        let at = Spot {
            place: (4.8, 43.95),
            zoom: 13.0,
        };
        for (layer, projection) in [
            ("GEOGRAPHICALGRIDSYSTEMS.PLANIGNV2", Projection::WebMercator),
            ("ORTHOIMAGERY.ORTHOPHOTOS", Projection::Lambert93),
        ] {
            let own = services.offered(id, layer, None).unwrap();
            let Known::Open(online) = services.learn(&own.service) else {
                panic!("fermée")
            };
            let image = services.preview(&online.on(projection), at).unwrap();
            assert!(image.len() > 1000, "{layer}");
        }
    }

    /// Vérification manuelle de vrais services WMS : `cargo test -p gisele -- --ignored`.
    #[test]
    #[ignore = "interroge l'IGN et le BRGM"]
    fn real_drawn_services_answer() {
        let at = Spot {
            place: (4.805, 43.95),
            zoom: 11.0,
        };
        thread::scope(|scope| {
            for (address, layer, field) in [
                (
                    "https://data.geopf.fr/wms-v/ows",
                    "ADMINEXPRESS-COG.2026",
                    "nom_officiel",
                ),
                (
                    "https://geoservices.brgm.fr/geologie",
                    "SCAN_F_GEOL50_CATALOG",
                    "nom",
                ),
            ] {
                scope.spawn(move || {
                    let folder = tempfile::tempdir().unwrap();
                    let store = folder.path().join("connexions.json");
                    let fetcher = HttpFetcher::new("Gisele/essai").ok();
                    let drawer = Box::new(Arc::new(Drawer::default()));
                    let services = Services::new(store, drawer, fetcher);
                    let saved = services.save(&draft("", address), Some(at)).unwrap();
                    assert!(saved.own.service.address.ends_with("?SERVICE=WMS"));
                    let own = services.offered(saved.id, layer, None).unwrap().service;
                    let Known::Open(online) = services.learn(&own) else {
                        panic!("fermée")
                    };
                    let native = online.on(Projection::Lambert93);
                    assert!(
                        services.preview(&native, at).unwrap().len() > 1000,
                        "{layer}"
                    );
                    assert!(services.legend(&own).unwrap().len() > 100, "{layer}");
                    let camera = Camera {
                        center: Projection::Lambert93.to_world(at.place.0, at.place.1),
                        zoom: at.zoom,
                        projection: Projection::Lambert93,
                        ..Camera::default()
                    };
                    let place = camera.place_in(&native.tiling, camera.center).unwrap();
                    let found = services.identify(&native, place).unwrap();
                    let named = found.iter().flatten().any(|own| {
                        let text = format!("{:?}", own.value).to_lowercase();
                        own.name == field && text.contains("avignon")
                    });
                    assert!(named, "{layer}");
                });
            }
        });
    }

    /// Vérification manuelle de vrais services WFS : `cargo test -p gisele -- --ignored`.
    #[test]
    #[ignore = "interroge l'IGN, GéoBretagne, le Shom et le BRGM"]
    fn real_data_services_answer() {
        let avignon = Some([4.80, 43.94, 4.82, 43.96]);
        thread::scope(|scope| {
            for (address, layer, zone) in [
                (
                    "https://data.geopf.fr/wmts?SERVICE=WMTS",
                    "BDTOPO_V3:batiment",
                    avignon,
                ),
                (
                    "https://geobretagne.fr/geoserver/wfs",
                    "cd35:cantons_35",
                    None,
                ),
                (
                    "https://services.data.shom.fr/INSPIRE/wfs",
                    "BALISAGE_BDD_WFS:boylat",
                    None,
                ),
                (
                    "https://geoservices.brgm.fr/geologie",
                    "ms:BSS_TOTAL_SANS_LABEL",
                    avignon,
                ),
            ] {
                scope.spawn(move || {
                    let folder = tempfile::tempdir().unwrap();
                    let store = folder.path().join("connexions.json");
                    let fetcher = HttpFetcher::new("Gisele/essai").ok();
                    let drawer = Box::new(Arc::new(Drawer::default()));
                    let services = Services::new(store, drawer, fetcher);
                    let id = match services.list().first() {
                        Some(own) if own.own.service.address == address => own.id,
                        _ => services.save(&draft("", address), None).unwrap().id,
                    };
                    services.layers(id, Side::Data, false).unwrap();
                    let (_, remote) = services.features(id, layer, zone).unwrap();
                    let count = services.count(&remote).unwrap();
                    let (wanted, fetcher) = services.wanted(&remote).unwrap();
                    let path = folder.path().join("copie.gpkg");
                    let start = std::time::Instant::now();
                    let got =
                        gisele_io::download(&wanted, &fetcher, &path, count, |_| true).unwrap();
                    eprintln!(
                        "{layer} : {count:?} annoncées, {got} reçues, {:?}",
                        start.elapsed()
                    );
                    let Ok(gisele_io::Contents::Layer(read)) = gisele_io::read_file(&path) else {
                        panic!("{layer} : illisible")
                    };
                    assert_eq!(read.data.features, got, "{layer}");
                    assert!(got > 0 && read.crs.is_some(), "{layer}");
                    eprintln!(
                        "    {:?}, {} colonnes",
                        read.crs,
                        read.attributes.columns().unwrap().len()
                    );
                });
            }
        });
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
