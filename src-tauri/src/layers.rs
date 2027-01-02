//! Couches ouvertes par l'utilisateur : lecture hors du fil de rendu, et liste pour l'interface.
//! Un tableau CSV est une couche sans géométrie : il se lit, se range et se filtre comme une autre.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

use gisele_core::camera::View;
use gisele_core::crs::{Crs, Placer};
use gisele_core::hexagons::Statistic;
use gisele_core::layer::{GeometryKind, VectorData};
use gisele_core::pick::PickIndex;
use gisele_core::projection::Projection;
use gisele_core::style::LayerStyle;
use gisele_io::{
    Attributes, Contents, CsvSettings, Dataset, EXTENSIONS, Points, ReadError, Rule, Table,
    read_again, read_file, read_table, without_companions,
};
use gisele_render::{LayerMesh, has_family};
use serde::ser::SerializeStruct;
use serde::{Serialize, Serializer};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

use crate::bivariate::{self, Bivariate, Crossing, Manner};
use crate::categories::{self, Categories, Sorting};
use crate::choropleth::{self, Choropleth, Grading, Measure, Plan};
use crate::downloads::{self, Remote};
use crate::filters::{self, Columns, Facts, Kept, Lost, Refusal, Sieve, behind};
use crate::groups::LayerGroup;
use crate::h3::{self, Gathered, Grid, Hexagons, Locating};
use crate::heat::{self, Heatmap, Melted, Spreading, Weighing, Weight};
use crate::history::{History, Reach, Series};
use crate::joins::{Basis, Join, Junction, Late};
use crate::labels::{Anchored, Labels, Lettering, Words};
use crate::legend::{Arrangement, Entry, Look};
use crate::map_view::{Backdrop, Basemap, MapView, Message};
use crate::services::{Images, Known, Named, Service, Services};
use crate::size::{self, Arranged, Ground, Scale, Size, Sizing};
use crate::{project, session};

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

/// D'où vient une couche.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Source {
    pub path: PathBuf,
    /// Nom de la couche dans son fichier, si ce format permet d'en réunir plusieurs.
    pub table: Option<String>,
    /// Ce que l'utilisateur a corrigé dans la lecture d'un CSV.
    pub csv: CsvSettings,
    /// Service d'où viennent les données. Le fichier n'en est qu'une copie.
    pub remote: Option<Arc<Remote>>,
}

/// Ce que l'interface sait d'un service d'où viennent des données.
#[derive(Serialize)]
struct Origin<'a> {
    /// Seulement une partie de la couche.
    zone: bool,
    address: &'a str,
    credit: Option<&'a str>,
}

/// L'interface n'a besoin que des noms du fichier et de son dossier.
impl Serialize for Source {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut source = serializer.serialize_struct("Source", 4)?;
        source.serialize_field("file", &text(self.path.file_name()))?;
        source.serialize_field("folder", &text(self.path.parent().map(Path::as_os_str)))?;
        source.serialize_field("points", &self.csv.points)?;
        let origin = self.remote.as_deref().map(|own| Origin {
            zone: own.zone.is_some(),
            address: &own.service.address,
            credit: own.service.credit.as_deref(),
        });
        source.serialize_field("remote", &origin)?;
        source.end()
    }
}

pub fn text(part: Option<&OsStr>) -> String {
    part.unwrap_or_default().to_string_lossy().into_owned()
}

/// Où en est la lecture d'une couche. À l'ouverture d'un projet, toutes sont dans la liste avant
/// d'être lues ; celles dont le fichier manque y restent, avec leur aspect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LayerState {
    Loading,
    Ready,
    /// Fichier introuvable.
    Missing,
    /// Fichier présent, mais illisible.
    Unreadable,
    /// Images d'un service dont la clé ou le mot de passe manque.
    Locked,
}

/// Ce que l'interface sait d'une couche.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerInfo {
    pub id: u32,
    pub name: String,
    pub state: LayerState,
    pub source: Source,
    pub style: LayerStyle,
    /// `None` : un tableau, sans géométrie, ou des images.
    pub kind: Option<GeometryKind>,
    /// Service dont elle montre les images. Elle n'a alors ni fichier, ni entités.
    pub images: Option<Images>,
    pub features: usize,
    pub visible: bool,
    /// En pour cent.
    pub opacity: u8,
    /// Groupe dont elle fait partie.
    pub group: Option<u32>,
    /// Code EPSG de ses coordonnées.
    pub crs: u16,
    /// Celui que son fichier annonçait à la dernière lecture. `None` : aucun, ou pas encore lu.
    #[serde(skip)]
    pub declared: Option<u16>,
    /// Augmente quand son fichier est relu, ou quand on annule : ce qui en est affiché est à
    /// refaire.
    pub edition: u32,
    /// Rien de la couche ne tient sur la carte, dans la projection en cours.
    pub off_map: bool,
    /// Conditions pour qu'une entité se montre. La table puis la carte les suivent.
    #[serde(flatten)]
    pub sieve: Sieve,
    /// Tableaux dont les colonnes s'ajoutent aux siennes.
    pub joins: Vec<Join>,
    pub look: Look,
    /// Réglages de ce type de représentation, gardés même quand elle en a un autre.
    #[serde(serialize_with = "categories::brief")]
    pub categories: Option<Categories>,
    /// Rang de ses entités parmi ses catégories. `None` : pas encore calculé.
    #[serde(serialize_with = "filters::write")]
    pub sorting: Option<Arc<Sorting>>,
    #[serde(serialize_with = "choropleth::brief")]
    pub choropleth: Option<Choropleth>,
    /// Classe de ses entités. `None` : pas encore calculé.
    #[serde(serialize_with = "filters::write")]
    pub grading: Option<Arc<Grading>>,
    #[serde(serialize_with = "bivariate::brief")]
    pub bivariate: Option<Bivariate>,
    /// Case de ses entités. `None` : pas encore calculé.
    #[serde(serialize_with = "filters::write")]
    pub crossing: Option<Arc<Crossing>>,
    #[serde(serialize_with = "size::brief")]
    pub size: Option<Size>,
    /// Taille de ses entités. `None` : pas encore calculé.
    #[serde(serialize_with = "filters::write")]
    pub sizing: Option<Arc<Sizing>>,
    /// Cercles de ses entités, placés sur la carte.
    #[serde(skip)]
    pub arranged: Option<Arc<Arranged>>,
    #[serde(serialize_with = "heat::brief")]
    pub heatmap: Option<Heatmap>,
    /// Ce que compte chacune de ses entités. `None` : pas encore calculé.
    #[serde(serialize_with = "filters::write")]
    pub weighing: Option<Arc<Weighing>>,
    /// Densité de ses points sur la carte.
    #[serde(skip)]
    pub melted: Option<Arc<Melted>>,
    /// Hexagones, sans leurs couleurs qui se retrouvent d'elles-mêmes.
    #[serde(rename = "h3", serialize_with = "h3::brief")]
    pub hexagons: Option<Hexagons>,
    /// Où compter chaque entité. `None` : on le cherche.
    #[serde(serialize_with = "filters::write")]
    pub locating: Option<Arc<Locating>>,
    /// Ce que contient chaque hexagone. `None` : on les compte.
    #[serde(serialize_with = "filters::write")]
    pub gathered: Option<Arc<Gathered>>,
    pub labels: Option<Labels>,
    /// Texte de ses étiquettes. `None` : on le cherche.
    #[serde(serialize_with = "filters::write")]
    pub lettering: Option<Arc<Lettering>>,
    #[serde(skip)]
    pub anchored: Option<Arc<Anchored>>,
    /// Sa légende est dépliée.
    pub open: bool,
    /// Entités de la table. `None` : toutes.
    #[serde(serialize_with = "filters::write")]
    pub kept: Option<Arc<Kept>>,
    /// Entités dessinées sur la carte, qui met plus de temps à suivre.
    #[serde(skip)]
    pub shown: Option<Arc<Kept>>,
    /// Géométries dans leur système d'origine, partagées avec les copies de la couche.
    #[serde(skip)]
    pub data: Arc<VectorData>,
    /// Attributs de son fichier.
    #[serde(skip)]
    pub own: Arc<Attributes>,
    /// Les mêmes, avec ceux des tableaux reliés.
    #[serde(skip)]
    pub attributes: Arc<Attributes>,
    #[serde(skip)]
    pub basis: Basis,
    #[serde(skip)]
    pub index: Arc<PickIndex>,
}

/// Fichier lu, dont il faut demander le système de coordonnées.
#[derive(Debug, Clone, Serialize)]
pub struct UnplacedFile {
    pub id: u32,
    pub file: String,
    #[serde(skip)]
    name: String,
    #[serde(skip)]
    source: Source,
    /// Voir [`LayerInfo::declared`].
    #[serde(skip)]
    declared: Option<u16>,
    #[serde(skip)]
    data: Arc<VectorData>,
    #[serde(skip)]
    attributes: Arc<Attributes>,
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

/// Contenu de la carte. L'interface en reçoit la liste des couches, à chaque changement.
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
    /// Ce que l'on peut annuler ou rétablir.
    pub history: Reach,
    /// Change quand un autre projet s'ouvre : les travaux commencés avant n'ont plus d'effet.
    #[serde(skip)]
    pub session: u32,
    /// Projection dans laquelle les couches sont placées.
    #[serde(skip)]
    pub projection: Projection,
    /// Dernière projection demandée, pour ignorer celles qu'elle remplace.
    #[serde(skip)]
    pub wanted: Projection,
    /// Fond de carte choisi. `None` : celui du thème.
    #[serde(skip)]
    pub basemap: Option<Basemap>,
    /// Échelle de la carte, en mètres par pixel. Zéro : pas encore connue.
    #[serde(skip)]
    pub scale: f64,
}

impl LayerInfo {
    /// Couche qui montre les images d'un service.
    pub fn of_images(id: u32, own: Named) -> Self {
        Self {
            id,
            name: own.name,
            state: LayerState::Loading,
            source: Source::default(),
            style: LayerStyle::new(COLORS[0]),
            kind: None,
            images: Some(own.service.into()),
            features: 0,
            visible: true,
            opacity: 100,
            group: None,
            crs: Crs::WGS_84.code(),
            declared: None,
            edition: 0,
            off_map: false,
            sieve: Sieve::default(),
            joins: Vec::new(),
            look: Look::default(),
            categories: None,
            sorting: None,
            choropleth: None,
            grading: None,
            bivariate: None,
            crossing: None,
            size: None,
            sizing: None,
            arranged: None,
            heatmap: None,
            weighing: None,
            melted: None,
            hexagons: None,
            locating: None,
            gathered: None,
            labels: None,
            lettering: None,
            anchored: None,
            open: true,
            kept: None,
            shown: None,
            data: Arc::default(),
            own: Arc::default(),
            attributes: Arc::default(),
            basis: Basis::default(),
            index: Arc::default(),
        }
    }

    /// Son fichier est introuvable ou illisible.
    pub fn is_lost(&self) -> bool {
        matches!(self.state, LayerState::Missing | LayerState::Unreadable)
    }

    /// Elle est sur la carte, même si elle attend d'y être replacée.
    pub fn is_drawn(&self) -> bool {
        self.data.features > 0
    }

    /// Retient ce que la carte va montrer d'elle.
    fn drawn_from(&mut self, mesh: &LayerMesh, kept: Option<Arc<Kept>>) {
        // Des filtres qui ne gardent rien ne disent rien de sa place.
        let empty = filters::features(&kept).is_some_and(<[u32]>::is_empty);
        self.off_map = self.kind.is_some() && mesh.bounds.is_none() && !empty;
        self.index = mesh.index.clone();
        self.shown = kept;
    }

    /// Oublie les couleurs et les tailles de ses entités.
    fn unshade(&mut self) {
        (self.sorting, self.grading, self.crossing) = (None, None, None);
        (self.sizing, self.arranged) = (None, None);
        (self.weighing, self.melted) = (None, None);
        (self.locating, self.gathered) = (None, None);
        (self.lettering, self.anchored) = (None, None);
    }

    /// Oublie ce que son fichier a donné. La carte doit alors la retirer.
    pub fn empty(&mut self) {
        self.features = 0;
        (self.kept, self.shown) = (None, None);
        self.unshade();
        self.data = Arc::default();
        self.own = Arc::default();
        self.attributes = self.own.clone();
        self.index = Arc::default();
    }
}

impl LayerList {
    /// Un fichier ne peut plus être lu. `gone` : il a disparu, et ses couches quittent la carte.
    /// Sinon, celles qui se voyaient restent telles quelles. Renvoie les couches à effacer.
    fn lose(&mut self, source: &Source, gone: bool) -> Vec<u32> {
        let mut erased = Vec::new();
        let layers = self.layers.iter_mut();
        for layer in layers.filter(|layer| layer.source == *source && !layer.is_lost()) {
            layer.state = match (gone, layer.is_drawn()) {
                (true, _) => LayerState::Missing,
                (false, true) => LayerState::Ready,
                (false, false) => LayerState::Unreadable,
            };
            if gone && layer.is_drawn() {
                erased.push(layer.id);
                layer.empty();
            }
        }
        erased
    }

    /// Change la façon de lire un tableau, qui attend alors son fichier. Faux : rien n'a changé.
    pub fn set_csv(&mut self, id: u32, settings: CsvSettings) -> bool {
        let mut layers = self.layers.iter_mut();
        let layer = layers.find(|layer| layer.id == id && layer.source.csv != settings);
        layer.is_some_and(|layer| {
            layer.source.csv = settings;
            layer.state = LayerState::Loading;
            layer.empty();
            true
        })
    }
}

#[derive(Default)]
pub struct Layers {
    list: Mutex<LayerList>,
    /// À prendre après la liste, jamais avant.
    history: Mutex<History>,
    pub columns: Columns,
    /// Polices dont l'absence a été dite, avec le projet où elles manquaient.
    missing_fonts: Mutex<HashSet<(u32, String)>>,
    /// Prochain identifiant. Celui d'une couche retirée ne sert plus jamais.
    next_id: AtomicU32,
    /// Un seul travail à la fois : l'ordre des couches et la mémoire restent maîtrisés.
    work: Mutex<()>,
}

/// Fichier qui n'a pas pu être ouvert ou enregistré. L'interface traduit le code.
#[derive(Debug, Clone, Serialize)]
struct FileError {
    file: String,
    code: &'static str,
}

pub fn report(app: &AppHandle, file: String, code: &'static str) {
    let _ = app.emit("file-error", FileError { file, code });
}

/// Prépare les géométries d'une couche pour la carte. Des données très abîmées ne doivent pas
/// laisser l'attente affichée pour toujours. `kept` : entités à montrer. `None` : toutes.
pub fn prepare(
    data: &VectorData,
    kept: Option<&[u32]>,
    crs: Crs,
    map: Projection,
) -> Result<LayerMesh, &'static str> {
    let work = || LayerMesh::new(data, kept, &Placer::new(crs, map)).ok_or("too_large");
    catch_unwind(AssertUnwindSafe(work)).unwrap_or(Err("content"))
}

/// De quoi montrer un fond de carte.
fn backdrop(app: &AppHandle, basemap: Option<Basemap>) -> Backdrop {
    let online = match &basemap {
        Some(Basemap::Service(own)) => match app.state::<Services>().known(&own.service) {
            Known::Open(online) => Some(online),
            Known::Locked => None,
            Known::Unread => {
                open_vault(app.clone(), vec![own.service.clone()]);
                None
            }
        },
        _ => None,
    };
    Backdrop { basemap, online }
}

/// Lit les clés de ces services dans le coffre du système, à part : il peut demander l'accord de
/// l'utilisateur.
fn open_vault(app: AppHandle, unread: Vec<Service>) {
    thread::spawn(move || {
        let services = app.state::<Services>();
        for service in &unread {
            services.learn(service);
        }
        app.state::<Layers>().reopen(&app);
    });
}

impl Layers {
    pub fn list(&self) -> LayerList {
        self.list.lock().unwrap().clone()
    }

    pub fn layer(&self, id: u32) -> Option<LayerInfo> {
        let list = self.list.lock().unwrap();
        list.layers.iter().find(|layer| layer.id == id).cloned()
    }

    /// La carte ne se cadre que sur les premières couches ouvertes : ensuite, la vue de
    /// l'utilisateur ne bouge plus toute seule.
    fn none_yet(&self) -> bool {
        self.list.lock().unwrap().layers.is_empty()
    }

    /// Modifie la liste, puis prévient la carte et l'interface.
    fn change<T>(&self, app: &AppHandle, change: impl FnOnce(&mut LayerList) -> T) -> T {
        let (result, unread, list) = {
            let mut list = self.list.lock().unwrap();
            let result = change(&mut list);
            let unread = list.unlock(&app.state::<Services>());
            // Une couche a pu arriver, ou se mettre à suivre le zoom.
            let scale = list.scale;
            list.zoomed(scale);
            list.history = self.history.lock().unwrap().reach();
            let placed = list.placed();
            app.state::<MapView>().send(Message::ArrangeLayers(placed));
            (result, unread, list.clone())
        };
        let _ = app.emit("layers-changed", list);
        session::refresh(app);
        if !unread.is_empty() {
            open_vault(app.clone(), unread);
        }
        result
    }

    /// Modifie la liste à la demande de l'utilisateur, qui pourra l'annuler.
    fn act<T>(
        &self,
        app: &AppHandle,
        series: Option<Series>,
        change: impl FnOnce(&mut LayerList) -> T,
    ) -> T {
        self.change(app, |list| {
            let mut history = self.history.lock().unwrap();
            history.record(list, series, Instant::now(), change)
        })
    }

    /// Remplace tout par le contenu d'un autre projet, ou par rien.
    pub fn replace(&self, app: &AppHandle, next: LayerList, view: Option<View>) {
        self.change(app, |list| {
            let map = app.state::<MapView>();
            for layer in &list.layers {
                map.send(Message::RemoveLayer(layer.id));
            }
            *self.history.lock().unwrap() = History::default();
            map.send(Message::Open {
                projection: next.projection,
                backdrop: backdrop(app, next.basemap.clone()),
                view,
            });
            *list = LayerList {
                session: list.session + 1,
                scale: list.scale,
                ..next
            };
        });
    }

    pub fn show_basemap(&self, app: &AppHandle, basemap: Basemap) {
        self.act(app, None, |list| list.basemap = Some(basemap));
        self.show_backdrop(app);
    }

    /// Envoie le fond de carte à la carte, avec ce qu'il faut pour l'interroger.
    fn show_backdrop(&self, app: &AppHandle) {
        let basemap = self.list.lock().unwrap().basemap.clone();
        app.state::<MapView>()
            .send(Message::ShowBasemap(backdrop(app, basemap)));
    }

    /// Les clés d'un service ont changé : ce qui s'en sert les reprend.
    pub fn reopen(&self, app: &AppHandle) {
        self.change(app, |_| ());
        self.show_backdrop(app);
    }

    /// Montre les images d'un service dans un autre de ses styles.
    pub fn set_images_style(&self, app: &AppHandle, id: u32, style: &str) {
        self.act(app, None, |list| {
            let rank = list.rank(id);
            let images = rank.and_then(|rank| list.layers[rank].images.as_mut());
            if let Some(images) = images {
                images.service.style = Some(style.to_owned());
                images.online = None;
            }
        });
    }

    /// Ajoute les images d'un service, sous les couches de données.
    pub fn add_images(&self, app: &AppHandle, own: Named) {
        let id = self.new_id();
        let mut layer = LayerInfo::of_images(id, own);
        // Une légende de service peut être immense : elle attend qu'on la déplie.
        layer.open = false;
        self.act(app, None, |list| list.add_images(layer));
        let (ids, zoom) = (vec![id], false);
        let _ = app.emit("layers-added", Added { ids, zoom });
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

    pub fn new_id(&self) -> u32 {
        self.next_id.fetch_add(1, Ordering::Relaxed)
    }

    /// Renomme une couche ou un groupe.
    pub fn rename(&self, app: &AppHandle, id: u32, name: &str) {
        self.act(app, None, |list| list.rename(id, name));
    }

    /// `name` : nom de la copie, déjà traduit. Renvoie son identifiant.
    pub fn duplicate(&self, app: &AppHandle, id: u32, name: String) -> Option<u32> {
        let copy = self.new_id();
        self.act(app, None, |list| {
            list.duplicate(id, copy, name).then(|| {
                app.state::<MapView>()
                    .send(Message::DuplicateLayer { id, copy });
                copy
            })
        })
    }

    /// Retire de la carte des couches, ou des groupes avec leurs couches. Les fichiers ne sont pas
    /// touchés.
    pub fn remove(&self, app: &AppHandle, ids: &[u32]) {
        self.act(app, None, |list| {
            for layer in list.remove_all(ids) {
                app.state::<MapView>().send(Message::RemoveLayer(layer));
            }
        });
        follow(app.clone());
    }

    /// Relie un tableau à une couche. `None` : le délie.
    pub fn set_join(&self, app: &AppHandle, id: u32, table: u32, how: Option<Junction>) {
        self.act(app, None, |list| list.set_join(id, table, how));
        follow(app.clone());
    }

    /// Change l'ordre de dessin d'une couche, et son groupe. `to` : voir [`LayerList::move_layer`].
    pub fn move_layer(&self, app: &AppHandle, id: u32, group: Option<u32>, to: usize) {
        self.act(app, None, |list| list.move_layer(id, group, to));
    }

    pub fn move_group(&self, app: &AppHandle, id: u32, to: usize) {
        self.act(app, None, |list| list.move_group(id, to));
    }

    /// Montre ou cache une couche ou un groupe.
    pub fn set_visible(&self, app: &AppHandle, id: u32, visible: bool) {
        self.act(app, None, |list| list.set_visible(id, visible));
    }

    /// `opacity` : en pour cent.
    pub fn set_opacity(&self, app: &AppHandle, id: u32, opacity: u8) {
        let series = Some(Series::Opacity(id));
        self.act(app, series, |list| list.set_opacity(id, opacity));
    }

    pub fn set_style(&self, app: &AppHandle, id: u32, style: LayerStyle) {
        let series = Some(Series::Style(id));
        self.act(app, series, |list| list.set_style(id, style));
    }

    /// Pose, change ou retire le filtre d'une colonne.
    pub fn set_filter(&self, app: &AppHandle, id: u32, column: &str, rule: Option<Rule>) {
        let series = Some(Series::Filter(id));
        self.act(app, series, |list| list.set_filter(id, column, rule));
        follow(app.clone());
    }

    /// Pose, change ou retire la requête d'une couche. Mal écrite, elle ne change rien.
    pub fn set_query(
        &self,
        app: &AppHandle,
        id: u32,
        query: Option<String>,
    ) -> Result<(), Refusal> {
        if let Some(text) = &query {
            let layer = self.layer(id).ok_or(Refusal::File("content"))?;
            let features = layer.data.features;
            self.columns.query(&layer.attributes, features, text)?;
        }
        self.act(app, None, |list| list.set_query(id, query));
        follow(app.clone());
        Ok(())
    }

    pub fn clear_filters(&self, app: &AppHandle, id: u32) {
        self.act(app, None, |list| list.clear_filters(id));
        follow(app.clone());
    }

    pub fn set_look(&self, app: &AppHandle, id: u32, look: Look) {
        self.act(app, None, |list| list.set_look(id, look));
        follow(app.clone());
    }

    /// Représente une couche par catégories d'un champ.
    pub fn sort_by(&self, app: &AppHandle, id: u32, field: &str) -> Result<(), &'static str> {
        let layer = self.layer(id).ok_or("content")?;
        let (categories, sorting) = self.columns.categories(&layer, field)?;
        let sorting = Arc::new(sorting);
        self.act(app, None, |list| {
            if let Some(rank) = list.rank(id) {
                let layer = &mut list.layers[rank];
                layer.turn_to(Look::Categories);
                layer.categories = Some(categories);
                layer.sorted_by(&sorting);
            }
        });
        follow(app.clone());
        Ok(())
    }

    /// Représente une couche d'après un nombre.
    pub fn measure(&self, app: &AppHandle, id: u32, by: Measure) -> Result<(), &'static str> {
        let layer = self.layer(id).ok_or("content")?;
        self.grade(app, id, None, self.columns.measured(&layer, by)?);
        Ok(())
    }

    /// Change la méthode d'une choroplèthe, ou ses réglages.
    pub fn plan(
        &self,
        app: &AppHandle,
        id: u32,
        look: Look,
        plan: Plan,
    ) -> Result<(), &'static str> {
        let layer = self.layer(id).ok_or("content")?;
        let shades = match look {
            Look::H3 => layer.hexagons.as_ref().map(|hexagons| &hexagons.shades),
            _ => layer.choropleth.as_ref().map(|own| &own.shades),
        };
        // Le curseur du nombre de classes ne laisse qu'une étape à annuler.
        let counting = shades.is_some_and(|shades| shades.plan.method == plan.method);
        let series = counting.then_some(Series::Classes(id));
        if look == Look::H3 {
            self.act(app, series, |list| list.plan_hexagons(id, plan));
            follow(app.clone());
            return Ok(());
        }
        self.grade(app, id, series, self.columns.planned(&layer, plan)?);
        Ok(())
    }

    fn grade(
        &self,
        app: &AppHandle,
        id: u32,
        series: Option<Series>,
        (choropleth, grading): (Choropleth, Grading),
    ) {
        let grading = Arc::new(grading);
        self.act(app, series, |list| {
            if let Some(rank) = list.rank(id) {
                let layer = &mut list.layers[rank];
                layer.turn_to(Look::Choropleth);
                layer.choropleth = Some(choropleth);
                layer.graded_by(&grading);
            }
        });
        follow(app.clone());
    }

    /// Déplace les limites d'une choroplèthe.
    pub fn set_limits(&self, app: &AppHandle, id: u32, look: Look, limits: Vec<f64>) {
        let series = Some(Series::Limits(id, 0));
        self.act(app, series, |list| match look {
            Look::H3 => list.limit_hexagons(id, limits),
            _ => list.set_limits(id, limits),
        });
        follow(app.clone());
    }

    /// Représente une couche d'après deux nombres.
    pub fn cross(
        &self,
        app: &AppHandle,
        id: u32,
        measures: [Measure; 2],
    ) -> Result<(), &'static str> {
        let layer = self.layer(id).ok_or("content")?;
        self.crossed(app, id, self.columns.cross(&layer, measures)?);
        Ok(())
    }

    /// Change la grille d'une choroplèthe bivariée, ou la façon de classer ses nombres.
    pub fn rearrange(
        &self,
        app: &AppHandle,
        id: u32,
        side: usize,
        manners: [Manner; 2],
    ) -> Result<(), &'static str> {
        let layer = self.layer(id).ok_or("content")?;
        self.crossed(app, id, self.columns.rearrange(&layer, side, manners)?);
        Ok(())
    }

    fn crossed(&self, app: &AppHandle, id: u32, (bivariate, crossing): (Bivariate, Crossing)) {
        let crossing = Arc::new(crossing);
        self.act(app, None, |list| {
            if let Some(rank) = list.rank(id) {
                let layer = &mut list.layers[rank];
                (layer.look, layer.bivariate) = (Look::Bivariate, Some(bivariate));
                layer.crossed_by(&crossing);
            }
        });
        follow(app.clone());
    }

    /// Donne à chaque entité une taille d'après un nombre.
    pub fn size_by(&self, app: &AppHandle, id: u32, by: Measure) -> Result<(), &'static str> {
        let layer = self.layer(id).ok_or("content")?;
        let (size, sizing) = self.columns.sized(&layer, by)?;
        let sizing = Arc::new(sizing);
        // Les cercles arrivent avec le reste : la carte ne reste pas vide en les attendant.
        let (veil, projection) = (layer.veil(), layer.index.projection);
        let arranged = Arranged::new(&sizing, veil, &layer.shown, projection)?;
        self.act(app, None, |list| {
            if let Some(rank) = list.rank(id) {
                let layer = &mut list.layers[rank];
                (layer.look, layer.size) = (Look::Size, Some(size));
                layer.sized_by(&sizing);
                layer.circled_by(&arranged);
            }
        });
        follow(app.clone());
        Ok(())
    }

    /// `weight` : ce que compte chaque entité d'une densité. `None` : un.
    pub fn set_heat_weight(&self, app: &AppHandle, id: u32, weight: Option<Weight>) {
        self.act(app, None, |list| list.set_heat_weight(id, weight));
        follow(app.clone());
    }

    /// Change le rayon ou l'intensité d'une densité, ou montre ses entités.
    pub fn set_spreading(&self, app: &AppHandle, id: u32, spreading: Spreading) {
        let series = Some(Series::Style(id));
        self.act(app, series, |list| list.set_spreading(id, spreading));
        // Des mètres au lieu de pixels : les taches ne se comptent plus de la même façon.
        follow(app.clone());
    }

    /// Montre ou cache les étiquettes d'une couche, ou change leur texte ou leur aspect.
    pub fn set_labels(&self, app: &AppHandle, id: u32, labels: Labels) {
        let series = Some(Series::Labels(id));
        self.act(app, series, |list| list.set_labels(id, labels));
        follow(app.clone());
    }

    /// Écrit les étiquettes dans la langue de l'interface.
    pub fn set_words(&self, app: &AppHandle, words: Words) {
        let mut known = self.columns.words.lock().unwrap();
        if **known == words {
            return;
        }
        *known = Arc::new(words);
        drop(known);
        self.change(app, LayerList::forget_lettering);
        follow(app.clone());
    }

    /// Prévient, une fois par projet, qu'une police n'est pas sur cet ordinateur.
    fn check_font(&self, job: &Job, font: &str) {
        let missing = (job.session, font.to_owned());
        if !has_family(font) && self.missing_fonts.lock().unwrap().insert(missing) {
            job.report(font.to_owned(), "font");
        }
    }

    /// Change la taille ou l'aspect des hexagones d'une couche, ou montre ses entités.
    pub fn set_grid(&self, app: &AppHandle, id: u32, grid: Grid) {
        let series = Some(Series::Style(id));
        self.act(app, series, |list| list.set_grid(id, grid));
        follow(app.clone());
    }

    /// Change ce que donne chaque hexagone d'une couche.
    pub fn count_hexagons(
        &self,
        app: &AppHandle,
        id: u32,
        value: Option<Weight>,
        statistic: Statistic,
    ) {
        self.act(app, None, |list| list.count_hexagons(id, value, statistic));
        follow(app.clone());
    }

    /// Donne aux tailles d'une couche les couleurs d'un autre type.
    pub fn set_size_color(&self, app: &AppHandle, id: u32, look: Look) {
        self.act(app, None, |list| list.set_size_color(id, look));
        follow(app.clone());
    }

    /// Change la plus grande taille, le contour des cercles ou les polygones dessous.
    pub fn set_scale(&self, app: &AppHandle, id: u32, scale: Scale, ground: Ground) {
        let series = Some(Series::Style(id));
        self.act(app, series, |list| list.set_scale(id, scale, ground));
    }

    /// `axis` : rang du nombre dont les limites se déplacent.
    pub fn set_axis_limits(&self, app: &AppHandle, id: u32, axis: usize, limits: Vec<f64>) {
        let series = Some(Series::Limits(id, axis));
        self.act(app, series, |list| list.set_axis_limits(id, axis, limits));
        follow(app.clone());
    }

    pub fn set_axis_title(&self, app: &AppHandle, id: u32, axis: usize, title: Option<String>) {
        self.act(app, None, |list| list.set_axis_title(id, axis, title));
    }

    /// Change la couleur, le contour ou le nom d'une ligne de la légende, ou la cache.
    pub fn set_entry(&self, app: &AppHandle, id: u32, look: Look, rank: Option<u32>, entry: Entry) {
        let series = Some(Series::Entry(id, look, rank));
        self.act(app, series, |list| list.set_entry(id, look, rank, entry));
        follow(app.clone());
    }

    pub fn move_category(&self, app: &AppHandle, id: u32, from: usize, to: usize) {
        self.act(app, None, |list| list.move_category(id, from, to));
    }

    pub fn set_legend_title(&self, app: &AppHandle, id: u32, look: Look, title: Option<String>) {
        self.act(app, None, |list| list.set_legend_title(id, look, title));
    }

    pub fn set_outline(&self, app: &AppHandle, id: u32, look: Look, same: bool, color: [u8; 3]) {
        let series = Some(Series::Style(id));
        self.act(app, series, |list| list.set_outline(id, look, same, color));
    }

    pub fn set_palette(
        &self,
        app: &AppHandle,
        id: u32,
        look: Look,
        palette: String,
        reversed: bool,
    ) {
        self.act(app, None, |list| {
            list.set_palette(id, look, palette, reversed)
        });
        follow(app.clone());
    }

    /// Ajoute une couche à un groupe.
    pub fn join(&self, app: &AppHandle, id: u32, group: u32) {
        self.act(app, None, |list| list.join(id, group));
    }

    /// Crée un groupe autour d'une couche. `name` : son nom, déjà traduit. Renvoie son
    /// identifiant.
    pub fn wrap(&self, app: &AppHandle, id: u32, name: String) -> Option<u32> {
        let group = self.new_id();
        self.act(app, None, |list| {
            list.wrap(id, group, name).then_some(group)
        })
    }

    pub fn ungroup(&self, app: &AppHandle, id: u32) {
        self.act(app, None, |list| list.ungroup(id));
    }

    /// Déplie ou replie un groupe dans le panneau, ou la légende d'une couche.
    pub fn set_open(&self, app: &AppHandle, id: u32, open: bool) {
        self.change(app, |list| list.set_open(id, open));
    }
}

/// Travail long, à l'écart du fil principal et de celui du rendu. Si un autre projet s'ouvre
/// entre-temps, ses effets sont ignorés.
struct Job<'a> {
    app: &'a AppHandle,
    layers: &'a Layers,
    session: u32,
    /// Son numéro, pour annuler d'un coup tout ce qu'il ajoute.
    id: u32,
    /// Projection des couches. Elle ne change pas pendant un travail, sauf par lui.
    projection: Projection,
}

impl Job<'_> {
    /// `None` : un autre projet s'est ouvert.
    fn change<T>(&self, change: impl FnOnce(&mut LayerList) -> T) -> Option<T> {
        self.layers.change(self.app, |list| {
            (list.session == self.session).then(|| change(list))
        })
    }

    /// Même chose, pour ce que l'utilisateur pourra annuler.
    fn act<T>(
        &self,
        series: Option<Series>,
        change: impl FnOnce(&mut LayerList) -> T,
    ) -> Option<T> {
        self.layers.act(self.app, series, |list| {
            (list.session == self.session).then(|| change(list))
        })
    }

    fn is_over(&self) -> bool {
        self.layers.list.lock().unwrap().session != self.session
    }

    /// Une étape de finie.
    fn step(&self) {
        self.change(|list| list.loading -= 1);
    }

    fn report(&self, file: String, code: &'static str) {
        if !self.is_over() {
            report(self.app, file, code);
        }
    }

    /// Couches ajoutées ou replacées : l'interface choisit la dernière et, avec `zoom`, cadre la
    /// carte.
    fn show(&self, ids: Vec<u32>, zoom: bool) {
        if !ids.is_empty() && !self.is_over() {
            let _ = self.app.emit("layers-added", Added { ids, zoom });
        }
    }
}

fn in_background(app: AppHandle, steps: usize, work: impl FnOnce(&Job) + Send + 'static) {
    let session = app.state::<Layers>().list.lock().unwrap().session;
    thread::spawn(move || {
        let layers = app.state::<Layers>();
        let id = layers.new_id();
        let job = |projection| Job {
            app: &app,
            layers: &layers,
            session,
            id,
            projection,
        };
        job(Projection::default()).change(|list| list.loading += steps);
        let _alone = layers.work.lock().unwrap();
        let projection = layers.list.lock().unwrap().projection;
        let job = job(projection);
        if !job.is_over() {
            work(&job);
        }
    });
}

/// Des données très abîmées ne doivent pas arrêter la lecture des fichiers suivants.
pub fn guard<T>(read: impl FnOnce() -> Result<T, ReadError>) -> Result<T, &'static str> {
    let read = catch_unwind(AssertUnwindSafe(read));
    read.map_or(Err("content"), |read| read.map_err(ReadError::code))
}

/// Lit des fichiers et les ajoute à la carte.
pub fn open(app: AppHandle, paths: Vec<PathBuf>) {
    let paths = without_companions(paths);
    if paths.is_empty() {
        return;
    }
    in_background(app, paths.len(), move |job| {
        let zoom = job.layers.none_yet();
        let mut added = Vec::new();
        for path in paths {
            if job.is_over() {
                return;
            }
            let file = text(path.file_name());
            match guard(|| read_file(&path)) {
                Ok(Contents::Layer(dataset)) => {
                    let name = text(path.file_stem());
                    added.extend(receive(job, path, file, name, dataset, None));
                }
                Ok(Contents::Tables(tables)) => {
                    let choice = FileChoice {
                        id: job.layers.new_id(),
                        file,
                        tables,
                        path,
                    };
                    job.change(|list| list.choices.push(choice));
                }
                Err(code) => job.report(file, code),
            }
            job.step();
        }
        job.show(added, zoom);
    });
}

/// Ajoute à la carte des données qu'un service vient de donner.
pub fn open_copy(app: AppHandle, name: String, path: PathBuf, remote: Arc<Remote>) {
    in_background(app, 1, move |job| {
        let zoom = job.layers.none_yet();
        let mut added = None;
        match guard(|| read_file(&path)) {
            Ok(Contents::Layer(dataset)) => {
                added = receive(job, path, name.clone(), name, dataset, Some(remote));
            }
            // Une copie n'a qu'une couche.
            Ok(Contents::Tables(_)) => job.report(name, "content"),
            Err(code) => job.report(name, code),
        }
        job.step();
        job.show(added.into_iter().collect(), zoom);
    });
}

/// Donne un autre fichier aux couches qui venaient de celui-ci. `None` : il n'est pas arrivé.
pub fn swap(app: AppHandle, old: &Source, new: Option<Source>) {
    let layers = app.state::<Layers>();
    layers.change(&app, |list| {
        for layer in &mut list.layers {
            if layer.source != *old {
                continue;
            }
            match &new {
                Some(new) => {
                    layer.source = new.clone();
                    layer.state = LayerState::Loading;
                    if layer.is_drawn() {
                        layer.empty();
                        app.state::<MapView>().send(Message::RemoveLayer(layer.id));
                    }
                }
                // Ce qu'elle montrait reste.
                None if layer.is_drawn() => layer.state = LayerState::Ready,
                None => layer.state = LayerState::Missing,
            }
        }
    });
    if new.is_some() {
        load(app.clone());
    }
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
    in_background(app.clone(), chosen.len(), move |job| {
        let zoom = job.layers.none_yet();
        let mut added = Vec::new();
        for table in chosen {
            if job.is_over() {
                return;
            }
            let label = format!("{file}, {}", table.name);
            match guard(|| read_table(&path, &table)) {
                Ok(dataset) => {
                    added.extend(receive(job, path.clone(), label, table.name, dataset, None));
                }
                Err(code) => job.report(label, code),
            }
            job.step();
        }
        job.show(added, zoom);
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
    job: &Job,
    path: PathBuf,
    file: String,
    name: String,
    dataset: Dataset,
    remote: Option<Arc<Remote>>,
) -> Option<u32> {
    let read = UnplacedFile {
        id: job.layers.new_id(),
        file,
        name,
        source: Source {
            path,
            table: dataset.table,
            csv: CsvSettings::default(),
            remote,
        },
        declared: dataset.crs.map(Crs::code),
        data: Arc::new(dataset.data),
        attributes: dataset.attributes,
    };
    // Un tableau n'a pas de coordonnées à placer.
    let crs = dataset
        .crs
        .or(read.data.kind().is_none().then_some(Crs::WGS_84));
    match crs {
        Some(crs) => add(job, read, crs),
        None => {
            job.change(|list| list.unplaced.push(read));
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
        in_background(app.clone(), 1, move |job| {
            let zoom = job.layers.none_yet();
            let added = add(job, file, crs);
            job.step();
            job.show(added.into_iter().collect(), zoom);
        });
    }
}

/// Corrige le système d'une couche mal placée. Le fichier n'est pas modifié.
pub fn set_crs(app: AppHandle, id: u32, crs: Crs) {
    in_background(app, 1, move |job| {
        let layer = job.layers.layer(id);
        if let Some(layer) = layer.filter(|layer| layer.state == LayerState::Ready) {
            let shown = layer.drawable();
            match prepare(&layer.data, filters::features(&shown), crs, job.projection) {
                Ok(mesh) => {
                    job.act(None, |list| {
                        if let Some(rank) = list.rank(id) {
                            list.layers[rank].crs = crs.code();
                            list.layers[rank].drawn_from(&mesh, shown);
                            let message = Message::ReplaceLayer { id, mesh };
                            job.app.state::<MapView>().send(message);
                        }
                    });
                }
                Err(code) => job.report(layer.name, code),
            }
        }
        job.step();
        job.show(vec![id], true);
        // Une surface ou un centre dépend du système de la couche.
        follow(job.app.clone());
    });
}

/// Change la projection de la carte : toutes les couches sont replacées, puis montrées d'un coup.
pub fn set_projection(app: AppHandle, projection: Projection) {
    let layers = app.state::<Layers>();
    layers.act(&app, None, |list| list.wanted = projection);
    follow_projection(app.clone());
}

/// Replace toutes les couches dans la projection voulue.
fn follow_projection(app: AppHandle) {
    in_background(app, 1, |job| {
        let wanted = job.layers.list.lock().unwrap().wanted;
        if wanted != job.projection
            && let Err((name, code)) = reproject(job, wanted)
        {
            job.report(name, code);
            job.change(|list| {
                if list.wanted == wanted {
                    list.wanted = job.projection;
                }
            });
        }
        job.step();
    });
}

fn reproject(job: &Job, projection: Projection) -> Result<(), (String, &'static str)> {
    // Une couche et ses copies partagent leurs géométries : un seul calcul suffit.
    let same = |a: &LayerInfo, b: &LayerInfo| {
        let shown = filters::features(&a.drawable()) == filters::features(&b.drawable());
        Arc::ptr_eq(&a.data, &b.data) && a.crs == b.crs && shown
    };
    let mut models: Vec<LayerInfo> = Vec::new();
    for layer in job.layers.list().layers {
        if layer.is_drawn() && !models.iter().any(|model| same(model, &layer)) {
            models.push(layer);
        }
    }
    let mut meshes: Vec<(Vec<u32>, LayerMesh)> = Vec::new();
    for model in &models {
        let crs = Crs::from_code(model.crs).ok_or((model.name.clone(), "content"))?;
        let shown = model.drawable();
        let mesh = prepare(&model.data, filters::features(&shown), crs, projection);
        meshes.push((Vec::new(), mesh.map_err(|code| (model.name.clone(), code))?));
    }
    // Les cercles et les densités aussi, pour que tout arrive ensemble.
    let mut arranged: Vec<Arrangement> = Vec::new();
    for layer in job.layers.list().layers {
        let shown = layer.drawable();
        if !(arranged.iter()).any(|known| known.answers(&layer, &shown, projection)) {
            let own = layer.arrange(&shown, projection);
            arranged.extend(own.map_err(|code| (layer.name.clone(), code))?);
        }
    }
    job.change(|list| {
        // Des couches ont pu être copiées ou retirées pendant le calcul.
        for layer in &mut list.layers {
            if let Some(rank) = models.iter().position(|model| same(model, layer)) {
                meshes[rank].0.push(layer.id);
                layer.drawn_from(&meshes[rank].1, layer.drawable());
                arranged.iter().for_each(|known| layer.arranged_by(known));
            }
        }
        list.projection = projection;
        job.app
            .state::<MapView>()
            .send(Message::SetProjection { projection, meshes });
    });
    Ok(())
}

/// Fait suivre le zoom aux hexagones qui le demandent. `scales` : échelles de la carte, au fil de ses
/// mouvements.
pub fn follow_zoom(app: &AppHandle, scales: &Receiver<f64>) {
    while let Ok(scale) = scales.recv() {
        // Seule la dernière compte.
        let scale = scales.try_iter().last().unwrap_or(scale);
        let layers = app.state::<Layers>();
        let changed = layers.list.lock().unwrap().zoomed(scale);
        if changed {
            layers.change(app, |_| {});
            follow(app.clone());
        }
    }
}

/// Fait suivre leurs tableaux aux couches, puis leurs filtres à la table et à la carte. Un filtre
/// changé entre-temps remplace le précédent : un seul dessin suit une série de clics.
fn follow(app: AppHandle) {
    if app.state::<Layers>().list().late().is_none() {
        return;
    }
    in_background(app, 1, |job| {
        while !job.is_over() {
            let list = job.layers.list();
            let layer = match list.late() {
                None => break,
                Some(Late::Join(layer)) => {
                    join(job, &list, layer);
                    continue;
                }
                Some(Late::Shading(layer)) => {
                    shade(job, layer);
                    continue;
                }
                Some(Late::Arrangement(layer)) => {
                    arrange(job, layer);
                    continue;
                }
                Some(Late::Lettering(layer)) => {
                    letter(job, layer);
                    continue;
                }
                Some(Late::Anchoring(layer)) => {
                    anchor(job, layer);
                    continue;
                }
                Some(Late::Sieve(layer)) => layer,
            };
            if let Err(code) = sift(job, layer) {
                job.report(layer.name.clone(), code);
                // Les filtres redeviennent ceux que la carte montre.
                job.change(|list| {
                    let layers = list.layers.iter_mut();
                    for layer in layers.filter(|l| same_choice(l, layer)) {
                        layer.sieve = behind(&layer.shown).clone();
                        layer.show_all();
                        let shown = layer.shown.as_ref();
                        let shown = shown.map(|kept| kept.moved(&layer.attributes, None));
                        layer.shown = shown.map(Arc::new);
                        layer.kept = layer.shown.clone();
                    }
                });
            }
        }
        job.step();
    });
}

/// Donne à une couche les colonnes de ses tableaux.
fn join(job: &Job, list: &LayerList, model: &LayerInfo) {
    let mut lost = Vec::new();
    let columns = &job.layers.columns;
    let (attributes, basis) = columns.join(list, model, &model.own, model.features, &mut lost);
    let ids = job.change(|list| {
        let layers = list.layers.iter_mut();
        let layers = layers.filter(|layer| layer.same_joins(model)).map(|layer| {
            layer.attributes = attributes.clone();
            layer.basis = basis.clone();
            layer.edition += 1;
            layer.id
        });
        layers.collect::<Vec<_>>()
    });
    // Une fiche ouverte sur la carte est à remplir de nouveau.
    let _ = job.app.emit("attributes-changed", ids.unwrap_or_default());
    warn(job, &model.name, lost);
}

/// Range les entités d'une couche dans ses catégories ou ses classes.
fn shade(job: &Job, model: &LayerInfo) {
    let shading = job.layers.columns.missing(model);
    let shading = shading.unwrap_or_else(|code| {
        job.report(model.name.clone(), code);
        None
    });
    // Un fichier illisible : la couche garde un seul aspect, sans tout recommencer sans fin.
    let Some(shading) = shading else {
        job.change(|list| {
            for layer in list.layers.iter_mut().filter(|l| l.is_unshaded()) {
                layer.look = Look::Simple;
            }
        });
        return;
    };
    let lost = shading
        .lost()
        .map(|field| (field.to_owned(), "category_column"));
    warn(job, &model.name, lost.into_iter().collect());
    job.change(|list| {
        for layer in &mut list.layers {
            layer.shaded_by(&shading);
        }
    });
}

/// Prépare les cercles ou la densité d'une couche.
fn arrange(job: &Job, model: &LayerInfo) {
    let arranged = model.arrange(&model.shown, model.index.projection);
    if let Err(code) = arranged {
        job.report(model.name.clone(), code);
    }
    job.change(|list| {
        for layer in &mut list.layers {
            match &arranged {
                Ok(Some(arranged)) => layer.arranged_by(arranged),
                Ok(None) => {}
                Err(_) if layer.is_unarranged() => layer.look = Look::Simple,
                Err(_) => {}
            }
        }
    });
}

/// Lit le texte des étiquettes d'une couche.
fn letter(job: &Job, model: &LayerInfo) {
    let lettering = match job.layers.columns.lettering(model) {
        Ok(Some(lettering)) => Arc::new(lettering),
        Ok(None) => return,
        Err(code) => {
            job.report(model.name.clone(), code);
            job.change(LayerList::hide_labels);
            return;
        }
    };
    let lost = lettering.lost().map(|own| (own.to_owned(), "label_column"));
    warn(job, &model.name, lost.into_iter().collect());
    if let Some(labels) = model.shown_labels() {
        job.layers.check_font(job, &labels.style.font);
    }
    job.change(|list| {
        for layer in &mut list.layers {
            layer.lettered_by(&lettering);
        }
    });
}

/// Place les étiquettes d'une couche sur la carte.
fn anchor(job: &Job, model: &LayerInfo) {
    match model.anchor() {
        Ok(Some(anchored)) => {
            job.change(|list| {
                for layer in &mut list.layers {
                    layer.anchored_by(&anchored);
                }
            });
        }
        Ok(None) => {}
        Err(code) => {
            job.report(model.name.clone(), code);
            job.change(|list| {
                for layer in list.layers.iter_mut().filter(|l| l.is_unanchored()) {
                    layer.labels = None;
                }
            });
        }
    }
}

fn warn(job: &Job, layer: &str, lost: Vec<Lost>) {
    for (what, code) in lost {
        job.report(format!("{layer}, {what}"), code);
    }
}

/// Une couche et ses copies partagent leurs données : les mêmes filtres y gardent les mêmes
/// entités.
fn same_choice(a: &LayerInfo, b: &LayerInfo) -> bool {
    Arc::ptr_eq(&a.data, &b.data) && Arc::ptr_eq(&a.attributes, &b.attributes) && a.sieve == b.sieve
}

/// Elles montrent aussi les mêmes sur la carte.
fn same_drawing(a: &LayerInfo, b: &LayerInfo) -> bool {
    same_choice(a, b) && a.crs == b.crs && a.hidden() == b.hidden()
}

/// Choisit les entités d'une couche d'après ses filtres, puis la redessine.
fn sift(job: &Job, model: &LayerInfo) -> Result<(), &'static str> {
    let mut kept = model.kept.clone();
    if !model.agrees(&kept) {
        let features = model.data.features;
        let columns = &job.layers.columns;
        let mut lost = Vec::new();
        kept = columns.sift(&model.attributes, features, &model.sieve, &mut lost)?;
        warn(job, &model.name, lost);
        // La table n'attend pas la carte.
        let awaited = job.change(|list| {
            let layers = list.layers.iter_mut();
            let layers = layers.filter(|layer| same_choice(layer, model));
            layers.map(|layer| layer.kept = kept.clone()).count() > 0
        });
        if awaited != Some(true) {
            return Ok(());
        }
    }
    let columns = &job.layers.columns;
    let shown = columns.hide(model.facts(), &kept, model.hidden())?;
    if filters::features(&shown) == filters::features(&model.shown) {
        // Un tableau a changé, mais pas ce que la carte montre.
        job.change(|list| {
            let layers = list.layers.iter_mut();
            for layer in layers.filter(|layer| {
                same_drawing(layer, model)
                    && filters::features(&layer.shown) == filters::features(&shown)
            }) {
                layer.shown = shown.clone();
            }
        });
        return Ok(());
    }
    let crs = Crs::from_code(model.crs).ok_or("content")?;
    let mesh = prepare(&model.data, filters::features(&shown), crs, job.projection)?;
    job.change(|list| {
        let mut drawn = Vec::new();
        let layers = list.layers.iter_mut();
        for layer in layers.filter(|l| same_drawing(l, model) && l.crs == model.crs) {
            layer.drawn_from(&mesh, shown.clone());
            drawn.push(layer.id);
        }
        let map = job.app.state::<MapView>();
        if let Some((&id, copies)) = drawn.split_first() {
            map.send(Message::ReplaceLayer { id, mesh });
            for &copy in copies {
                map.send(Message::DuplicateLayer { id, copy });
            }
        }
    });
    Ok(())
}

/// L'interface connaît la place prise par ses panneaux. Voir [`Job::show`].
#[derive(Debug, Clone, Serialize)]
struct Added {
    ids: Vec<u32>,
    zoom: bool,
}

fn add(job: &Job, file: UnplacedFile, crs: Crs) -> Option<u32> {
    let mesh = match prepare(&file.data, None, crs, job.projection) {
        Ok(mesh) => mesh,
        Err(code) => {
            job.report(file.file, code);
            return None;
        }
    };
    let UnplacedFile {
        id,
        name,
        source,
        declared,
        data,
        attributes,
        ..
    } = file;
    let style = LayerStyle::new(COLORS[id as usize % COLORS.len()]);
    let kind = data.kind();
    job.act(Some(Series::Opening(job.id)), |list| {
        list.layers.push(LayerInfo {
            id,
            name,
            state: LayerState::Ready,
            source,
            style,
            kind,
            images: None,
            features: data.features,
            visible: true,
            opacity: 100,
            group: None,
            crs: crs.code(),
            declared,
            edition: 0,
            off_map: kind.is_some() && mesh.bounds.is_none(),
            sieve: Sieve::default(),
            joins: Vec::new(),
            look: Look::default(),
            categories: None,
            sorting: None,
            choropleth: None,
            grading: None,
            bivariate: None,
            crossing: None,
            size: None,
            sizing: None,
            arranged: None,
            heatmap: None,
            weighing: None,
            melted: None,
            hexagons: None,
            locating: None,
            gathered: None,
            labels: None,
            lettering: None,
            anchored: None,
            open: true,
            kept: None,
            shown: None,
            data,
            own: attributes.clone(),
            attributes,
            basis: Basis::default(),
            index: mesh.index.clone(),
        });
        job.app
            .state::<MapView>()
            .send(Message::AddLayer { id, style, mesh });
        id
    })
}

/// Relit les fichiers de toutes les couches, qui gardent leur aspect.
pub fn refresh(app: AppHandle) {
    let layers = app.state::<Layers>();
    let busy = layers.change(&app, |list| {
        if list.loading > 0 {
            return true;
        }
        // Un fichier perdu est peut-être revenu.
        for layer in list.layers.iter_mut().filter(|layer| layer.is_lost()) {
            layer.state = LayerState::Loading;
        }
        false
    });
    if !busy {
        read(app.clone(), true, None);
    }
}

/// Revient sur la dernière action, ou la rétablit.
pub fn travel(app: AppHandle, back: bool) {
    let layers = app.state::<Layers>();
    let found = layers.change(&app, |list| {
        let then = layers.history.lock().unwrap().step(back, list)?;
        let (basemap, wanted) = (list.basemap.clone(), list.wanted);
        let follow = list.restore(then);
        let map = app.state::<MapView>();
        if list.basemap != basemap {
            let backdrop = backdrop(&app, list.basemap.clone());
            map.send(Message::ShowBasemap(backdrop));
        }
        for (id, copy) in follow.copies {
            map.send(Message::DuplicateLayer { id, copy });
        }
        for id in follow.removed {
            map.send(Message::RemoveLayer(id));
        }
        Some(list.wanted != wanted)
    });
    if found == Some(true) {
        follow_projection(app.clone());
    }
    if found.is_some() {
        load(app.clone());
        follow(app.clone());
    }
}

/// Lit les fichiers que des couches attendent.
pub fn load(app: AppHandle) {
    read(app, false, None);
}

/// `again` : relit aussi les fichiers des autres couches. `shown` : couche à montrer ensuite.
fn read(app: AppHandle, again: bool, shown: Option<u32>) {
    let mut sources: Vec<Source> = Vec::new();
    let mut away: Vec<(String, Source)> = Vec::new();
    let layers = app.state::<Layers>().list().layers.into_iter();
    for layer in layers.filter(|layer| layer.images.is_none()) {
        let wanted = again || layer.state == LayerState::Loading;
        if wanted && layer.source.remote.is_some() {
            // La copie d'un service peut manquer : on la lui redemande.
            if layer.source.path.is_file() {
                downloads::touch(&layer.source.path);
            } else {
                if !away.iter().any(|(_, source)| *source == layer.source) {
                    away.push((layer.name, layer.source));
                }
                continue;
            }
        }
        if wanted && !sources.contains(&layer.source) {
            // Les tableaux d'abord : les couches qui leur sont reliées en ont besoin.
            let place = if layer.kind.is_none() {
                0
            } else {
                sources.len()
            };
            sources.insert(place, layer.source);
        }
    }
    for (name, source) in away {
        downloads::recover(app.clone(), name, source);
    }
    if sources.is_empty() {
        return;
    }
    in_background(app, sources.len(), move |job| {
        let mut missing = false;
        for source in sources {
            if job.is_over() {
                return;
            }
            if let Err(code) = fill(job, &source, again) {
                let gone = !source.path.is_file();
                job.change(|list| {
                    for id in list.lose(&source, gone) {
                        job.app.state::<MapView>().send(Message::RemoveLayer(id));
                    }
                });
                if gone {
                    missing = true;
                } else {
                    // Le nom d'une copie ne dit rien à personne.
                    let list = job.layers.list();
                    let mut own = list.layers.into_iter().filter(|own| own.source == source);
                    let name = own.next().filter(|own| own.source.remote.is_some());
                    let file = name.map_or_else(|| text(source.path.file_name()), |own| own.name);
                    job.report(file, code);
                }
            }
            job.step();
        }
        if missing && !job.is_over() {
            let _ = job.app.emit("files-missing", ());
        }
        job.show(shown.into_iter().collect(), true);
        // Une couche qui n'a pas été relue peut dépendre d'un tableau qui l'a été.
        follow(job.app.clone());
    });
}

/// Ce que donne un fichier, partagé entre une couche et ses copies.
struct Content {
    data: Arc<VectorData>,
    attributes: Arc<Attributes>,
    table: Option<String>,
    declared: Option<u16>,
}

impl Content {
    fn read(source: &Source) -> Result<Self, &'static str> {
        let dataset = guard(|| read_again(&source.path, source.table.as_deref(), &source.csv))?;
        Ok(Self {
            data: Arc::new(dataset.data),
            attributes: dataset.attributes,
            table: dataset.table,
            declared: dataset.crs.map(Crs::code),
        })
    }

    /// Celui d'une couche déjà lue.
    fn of(layer: &LayerInfo) -> Self {
        Self {
            data: layer.data.clone(),
            attributes: layer.own.clone(),
            table: layer.source.table.clone(),
            declared: layer.declared,
        }
    }

    /// Système d'une couche avec ce contenu. Celui que l'utilisateur a choisi reste, sauf si le
    /// fichier en annonce maintenant un autre.
    fn crs(&self, layer: &LayerInfo) -> u16 {
        match layer.declared.zip(self.declared) {
            Some((before, now)) if before != now => now,
            _ => layer.crs,
        }
    }

    /// Une couche de ce fichier n'a pas encore ce contenu.
    fn is_new(&self, layer: &LayerInfo) -> bool {
        layer.state == LayerState::Loading
            || layer.state == LayerState::Ready && !Arc::ptr_eq(&layer.data, &self.data)
    }
}

/// Lit un fichier pour toutes les couches qui en viennent. Sans `again`, seulement si l'une d'elles
/// l'attend et qu'aucune autre ne l'a déjà lu.
fn fill(job: &Job, source: &Source, again: bool) -> Result<(), &'static str> {
    let mut layers = job.layers.list().layers;
    layers.retain(|layer| layer.source == *source);
    if !again
        && layers
            .iter()
            .all(|layer| layer.state != LayerState::Loading)
    {
        return Ok(());
    }
    let known = layers.iter().find(|layer| !again && layer.is_drawn());
    let content = known.map_or_else(|| Content::read(source), |known| Ok(Content::of(known)))?;
    let kind = content.data.kind();
    let concerned = |layer: &LayerInfo| layer.source == *source && content.is_new(layer);
    // Les copies d'une couche partagent tout, sauf si leur système de coordonnées diffère.
    loop {
        let list = job.layers.list();
        let next = list.layers.iter().find(|layer| concerned(layer));
        let Some(next) = next.filter(|_| !job.is_over()) else {
            return Ok(());
        };
        let (code, sieve) = (content.crs(next), &next.sieve);
        let mut lost = Vec::new();
        let (columns, features) = (&job.layers.columns, content.data.features);
        let (attributes, basis) =
            columns.join(&list, next, &content.attributes, features, &mut lost);
        let kept = columns.sift(&attributes, features, sieve, &mut lost)?;
        let crs = Crs::from_code(code).ok_or("content")?;
        // Sans attendre une seconde lecture, la carte montre d'emblée les bonnes couleurs.
        let facts = Facts {
            attributes: &attributes,
            data: &content.data,
            crs: code,
        };
        let shadings = columns.shadings(next, facts)?;
        let missing = shadings.iter().filter_map(|shading| shading.lost());
        lost.extend(missing.map(|field| (field.to_owned(), "category_column")));
        let refresh = |layer: &mut LayerInfo| {
            layer.state = LayerState::Ready;
            layer.source.table.clone_from(&content.table);
            layer.kind = kind;
            layer.features = features;
            layer.crs = code;
            layer.declared = content.declared;
            layer.edition += 1;
            layer.data = content.data.clone();
            layer.own = content.attributes.clone();
            layer.attributes = attributes.clone();
            layer.basis = basis.clone();
            layer.kept = kept.clone();
            layer.unshade();
            shadings.iter().for_each(|shading| layer.shaded_by(shading));
        };
        let hidden = next.hidden();
        let shown = columns.hide(facts, &kept, hidden.clone())?;
        let mesh = prepare(
            &content.data,
            filters::features(&shown),
            crs,
            job.projection,
        )?;
        let mut model = next.clone();
        refresh(&mut model);
        let arranged = model.arrange(&shown, job.projection)?;
        job.change(|list| {
            let mut layers: Vec<_> = (list.layers.iter_mut())
                .filter(|l| concerned(l) && content.crs(l) == code)
                .filter(|l| l.sieve == *sieve && l.joins == next.joins)
                .filter(|l| l.hidden() == hidden)
                .collect();
            // D'abord celles que la carte montre déjà : elle ne fait que les replacer.
            layers.sort_by_key(|layer| !layer.is_drawn());
            let mut drawn = Vec::new();
            for layer in layers {
                drawn.push((layer.id, layer.style, layer.is_drawn()));
                refresh(layer);
                layer.drawn_from(&mesh, shown.clone());
                if let Some(arranged) = &arranged {
                    layer.arranged_by(arranged);
                }
            }
            let map = job.app.state::<MapView>();
            if let Some((&(id, style, known), copies)) = drawn.split_first() {
                map.send(if known {
                    Message::ReplaceLayer { id, mesh }
                } else {
                    Message::AddLayer { id, style, mesh }
                });
                for &(copy, ..) in copies {
                    map.send(Message::DuplicateLayer { id, copy });
                }
            }
        });
        warn(job, &next.name, lost);
    }
}

/// Change la façon de lire un tableau, qui est relu aussitôt.
pub fn set_csv(app: AppHandle, id: u32, settings: CsvSettings) {
    let layers = app.state::<Layers>();
    let changed = layers.act(&app, None, |list| list.set_csv(id, settings));
    if changed {
        app.state::<MapView>().send(Message::RemoveLayer(id));
        load(app.clone());
    }
}

/// Place les lignes d'un tableau sur la carte, qui s'y cadre. `None` : en refait un tableau.
pub fn set_points(app: AppHandle, id: u32, points: Option<Points>, crs: Crs) {
    let layers = app.state::<Layers>();
    let copy = layers.new_id();
    let placed = points.is_some();
    let changed = layers.act(&app, None, |list| list.set_points(id, points, crs, copy));
    if let Some(id) = changed {
        app.state::<MapView>().send(Message::RemoveLayer(id));
        read(app.clone(), false, placed.then_some(id));
    }
}

/// Indique le nouvel emplacement d'un fichier de projet, et cherche les autres au même endroit.
pub fn relocate(app: AppHandle, id: u32, new: &Path) {
    let layers = app.state::<Layers>();
    let Some(old) = layers.layer(id).map(|layer| layer.source.path) else {
        return;
    };
    let lost = layers.list().layers.into_iter().filter(LayerInfo::is_lost);
    let mut found: Vec<(PathBuf, PathBuf)> = Vec::new();
    for Source { path, .. } in lost.map(|layer| layer.source) {
        if !found.iter().any(|(old, _)| *old == path) {
            let mut places = project::moved(&path, &old, new).into_iter();
            found.extend(places.find(|place| place.is_file()).map(|new| (path, new)));
        }
    }
    layers.change(&app, |list| {
        for layer in list.layers.iter_mut().filter(|layer| layer.is_lost()) {
            if let Some((_, new)) = found.iter().find(|(old, _)| *old == layer.source.path) {
                layer.source.path.clone_from(new);
                layer.state = LayerState::Loading;
            }
        }
    });
    load(app.clone());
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
            state: LayerState::Ready,
            source: Source {
                path: Path::new("données").join(format!("{name}.shp")),
                ..Source::default()
            },
            style: LayerStyle::new(COLORS[0]),
            kind: Some(GeometryKind::Polygons),
            images: None,
            features: 151,
            visible: true,
            opacity: 100,
            group: None,
            crs: 2154,
            declared: None,
            edition: 0,
            off_map: false,
            sieve: Sieve::default(),
            joins: Vec::new(),
            look: Look::default(),
            categories: None,
            sorting: None,
            choropleth: None,
            grading: None,
            bivariate: None,
            crossing: None,
            size: None,
            sizing: None,
            arranged: None,
            heatmap: None,
            weighing: None,
            melted: None,
            hexagons: None,
            locating: None,
            gathered: None,
            labels: None,
            lettering: None,
            anchored: None,
            open: true,
            kept: None,
            shown: None,
            data: Arc::default(),
            own: Arc::default(),
            attributes: Arc::default(),
            basis: Basis::default(),
            index: Arc::default(),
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

    fn drawn(list: &mut LayerList, id: u32) -> &mut LayerInfo {
        let rank = list.rank(id).unwrap();
        let layer = &mut list.layers[rank];
        layer.data = Arc::new(VectorData {
            features: 3,
            ..VectorData::default()
        });
        layer
    }

    #[test]
    fn a_file_that_vanishes_leaves_the_map() {
        let after = |gone| {
            let mut list = list(&["a", "b", "c"]);
            let source = drawn(&mut list, 0).source.clone();
            drawn(&mut list, 1);
            // Une copie de la première, que la carte n'a pas encore.
            list.layers[2].source = source.clone();
            list.layers[2].state = LayerState::Loading;
            let erased = list.lose(&source, gone);
            let states: Vec<_> = list
                .layers
                .iter()
                .map(|l| (l.state, l.is_drawn()))
                .collect();
            (erased, states)
        };
        use LayerState::{Missing, Ready, Unreadable};
        let left = vec![(Missing, false), (Ready, true), (Missing, false)];
        assert_eq!(after(true), (vec![0], left));
        // Un fichier abîmé, ou qu'un autre logiciel est en train d'écrire.
        let kept = vec![(Ready, true), (Ready, true), (Unreadable, false)];
        assert_eq!(after(false), (vec![], kept));
    }

    #[test]
    fn a_file_read_again_keeps_the_chosen_system() {
        let mut list = list(&["a"]);
        let layer = drawn(&mut list, 0);
        (layer.crs, layer.declared) = (2154, Some(4326));
        let mut content = Content::of(layer);
        assert!(!content.is_new(layer), "le même contenu");
        content.data = Arc::default();
        assert!(content.is_new(layer));
        assert_eq!(content.crs(layer), 2154, "corrigé par l'utilisateur");
        content.declared = None;
        assert_eq!(content.crs(layer), 2154);
        content.declared = Some(3857);
        assert_eq!(content.crs(layer), 3857, "le fichier a été converti");
        // Un projet ne sait pas ce que le fichier annonçait : la couche garde son système.
        layer.declared = None;
        assert_eq!(content.crs(layer), 2154);
        layer.state = LayerState::Missing;
        assert!(!content.is_new(layer));
    }

    /// L'interface lit ces champs par leur nom : ce test fige le contrat.
    #[test]
    fn a_table_is_a_layer_without_geometry() {
        let folder = tempfile::tempdir().unwrap();
        let source = Source {
            path: folder.path().join("population.csv"),
            ..Source::default()
        };
        std::fs::write(&source.path, "code;habitants\n01004;14035\n01005;1761\n").unwrap();
        let content = Content::read(&source).unwrap();
        assert_eq!((content.data.kind(), content.data.features), (None, 2));
        let mut list = list(&["population"]);
        let layer = &mut list.layers[0];
        layer.source = source;
        (layer.kind, layer.data) = (None, content.data);
        let mesh = prepare(&layer.data, None, Crs::WGS_84, Projection::default()).unwrap();
        layer.drawn_from(&mesh, None);
        assert!(!layer.off_map, "rien ne manque sur la carte");

        // Lu autrement, il attend son fichier, une seule fois.
        let tab = CsvSettings {
            separator: Some(gisele_io::Separator::Tab),
            ..CsvSettings::default()
        };
        assert!(list.set_csv(0, tab.clone()));
        let layer = &list.layers[0];
        assert_eq!((layer.state, layer.features), (LayerState::Loading, 0));
        let columns = Content::read(&layer.source).unwrap().attributes.columns();
        assert_eq!(columns.unwrap().len(), 1);
        assert!(!list.set_csv(0, tab));
    }

    #[test]
    fn the_list_matches_what_the_interface_reads() {
        let list = LayerList {
            layers: vec![LayerInfo {
                group: Some(3),
                joins: vec![Join {
                    table: 7,
                    how: Junction {
                        field: "insee".into(),
                        key: "code".into(),
                        columns: None,
                    },
                }],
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
                source: Source::default(),
                declared: None,
                data: Arc::default(),
                attributes: Arc::default(),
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
            ..LayerList::default()
        };
        let expected = r#"{"layers":[{"id":0,"name":"communes","state":"ready","source":{"file":"communes.shp","folder":"données","points":null,"remote":null},"style":STYLE,"kind":"polygons","images":null,"features":151,"visible":true,"opacity":100,"group":3,"crs":2154,"edition":0,"offMap":false,"filters":[],"query":null,"joins":[{"table":7,"field":"insee","key":"code","columns":null}],"look":"simple","categories":null,"sorting":null,"choropleth":null,"grading":null,"bivariate":null,"crossing":null,"size":null,"sizing":null,"heatmap":null,"weighing":null,"h3":null,"locating":null,"gathered":null,"labels":null,"lettering":null,"open":true,"kept":null}],"groups":[{"id":3,"name":"limites","visible":true,"open":false}],"loading":1,"unplaced":[{"id":1,"file":"cc44.geojson"}],"choices":[{"id":2,"file":"ville.gpkg","tables":[{"name":"rues","kind":"lines","features":3},{"name":"divers","kind":null,"features":3}]}],"history":{"undo":false,"redo":false}}"#;
        // Le détail d'un style est figé dans gisele-core.
        let style = serde_json::to_string(&LayerStyle::new(COLORS[0])).unwrap();
        let expected = expected.replace("STYLE", &style);
        assert_eq!(serde_json::to_string(&list).unwrap(), expected);
    }
}
