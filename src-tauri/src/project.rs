//! Fichier projet : où sont les données, comment les montrer, et la vue de la carte. Les données
//! elles-mêmes n'y sont pas. C'est du texte (JSON), lisible et modifiable à la main.

use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use gisele_core::camera::View;
use gisele_core::layer::GeometryKind;
use gisele_core::projection::Projection;
use gisele_core::style::LayerStyle;
use gisele_io::{CsvSettings, Filter};
use serde::{Deserialize, Deserializer, Serialize};

use crate::bivariate::Bivariate;
use crate::categories::Categories;
use crate::choropleth::Choropleth;
use crate::downloads::Remote;
use crate::filters::Sieve;
use crate::groups::LayerGroup;
use crate::h3::Hexagons;
use crate::heat::Heatmap;
use crate::joins::{Basis, Junction};
use crate::labels::Labels;
use crate::layers::{LayerInfo, LayerList, LayerState, Source};
use crate::legend::Look;
use crate::map_view::Basemap;
use crate::services::{Named, Service};
use crate::size::Size;

pub const EXTENSION: &str = "gisele";
/// Version du format. Elle n'augmente que si un Gisèle plus ancien se tromperait en lisant le
/// fichier. Une rubrique ajoutée doit rester facultative (`#[serde(default)]`), pour que les
/// projets déjà enregistrés s'ouvrent toujours.
const VERSION: u32 = 3;
/// Suffit à un projet sans service en ligne, ni fond que les versions d'avant ignorent.
const WITHOUT_SERVICE: u32 = 2;
/// Suffit s'il n'a pas de tableau non plus.
const WITHOUT_TABLE: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    version: u32,
    map: MapSettings,
    groups: Vec<SavedGroup>,
    /// De bas en haut.
    layers: Vec<SavedLayer>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct MapSettings {
    /// `None` : celui du thème.
    #[serde(default, deserialize_with = "read_basemap")]
    basemap: Option<Basemap>,
    /// Code EPSG de la projection.
    crs: u16,
    view: Option<View>,
}

/// Les premiers projets peuvent porter « osm », un fond adouci qui suivait le thème. Il n'existe
/// plus : le fond du thème le remplace.
fn read_basemap<'de, D: Deserializer<'de>>(reader: D) -> Result<Option<Basemap>, D::Error> {
    #[derive(Deserialize)]
    #[serde(rename_all = "kebab-case")]
    enum Former {
        Osm,
    }
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Saved {
        Former(Former),
        Known(Basemap),
    }
    Ok(match Option::deserialize(reader)? {
        Some(Saved::Known(basemap)) => Some(basemap),
        Some(Saved::Former(Former::Osm)) | None => None,
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct SavedGroup {
    name: String,
    visible: bool,
    open: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedLayer {
    name: String,
    /// Vide pour les images d'un service.
    #[serde(default, skip_serializing_if = "SavedPath::is_empty")]
    file: SavedPath,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    images: Option<Service>,
    /// Service d'où vient son fichier, qui n'en est qu'une copie.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    remote: Option<Remote>,
    /// Nom de la couche dans son fichier. Voir [`Source::table`].
    table: Option<String>,
    crs: u16,
    /// Pour présenter la couche même si son fichier manque. `None` : un tableau, sans géométrie.
    kind: Option<GeometryKind>,
    /// Rang de son groupe dans la liste.
    group: Option<usize>,
    visible: bool,
    opacity: u8,
    style: LayerStyle,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    filters: Vec<Filter>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    query: Option<String>,
    #[serde(default, skip_serializing_if = "CsvSettings::is_empty")]
    csv: CsvSettings,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    joins: Vec<SavedJoin>,
    #[serde(default, skip_serializing_if = "Look::is_simple")]
    look: Look,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    categories: Option<Categories>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    choropleth: Option<Choropleth>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bivariate: Option<Bivariate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    size: Option<Size>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    heatmap: Option<Heatmap>,
    #[serde(default, rename = "h3", skip_serializing_if = "Option::is_none")]
    hexagons: Option<Hexagons>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    labels: Option<Labels>,
    /// Sa légende est repliée.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    folded: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct SavedJoin {
    /// Rang du tableau parmi les couches.
    table: usize,
    #[serde(flatten)]
    how: Junction,
}

/// Emplacement d'un fichier. Le premier suit un projet déplacé avec ses données, le second un
/// projet déplacé seul.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct SavedPath {
    /// Depuis le dossier du projet, avec des barres `/`. `None` : il est sur un autre disque.
    relative: Option<String>,
    absolute: String,
}

impl SavedPath {
    fn is_empty(&self) -> bool {
        self.absolute.is_empty()
    }

    fn new(path: &Path, folder: Option<&Path>) -> Self {
        Self {
            relative: folder.and_then(|folder| relative(folder, path)),
            absolute: path.to_string_lossy().into_owned(),
        }
    }

    /// Où se trouve le fichier. S'il n'est nulle part : où il devrait être.
    fn find(self, folder: &Path) -> PathBuf {
        let absolute = PathBuf::from(self.absolute);
        let Some(near) = self.relative.map(|path| settle(&folder.join(path))) else {
            return absolute;
        };
        if !near.is_file() && absolute.is_file() {
            absolute
        } else {
            near
        }
    }
}

/// Chemin d'un fichier depuis un dossier.
fn relative(folder: &Path, path: &Path) -> Option<String> {
    let (mut from, mut to) = (folder.components().peekable(), path.components().peekable());
    if from.peek() != to.peek() {
        return None;
    }
    while from.peek().is_some() && from.peek() == to.peek() {
        from.next();
        to.next();
    }
    let up = from.map(|_| Some(".."));
    let down = to.map(|part| part.as_os_str().to_str());
    Some(up.chain(down).collect::<Option<Vec<_>>>()?.join("/"))
}

/// Le même chemin, sans détour par `..`.
fn settle(path: &Path) -> PathBuf {
    let mut settled = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                settled.pop();
            }
            part => settled.push(part),
        }
    }
    settled
}

impl Project {
    /// Projet à enregistrer dans un dossier.
    pub fn new(list: &LayerList, view: Option<View>, folder: Option<&Path>) -> Self {
        let layers = list.layers.iter().map(|layer| SavedLayer {
            name: layer.name.clone(),
            file: SavedPath::new(&layer.source.path, folder),
            images: layer.images.as_ref().map(|own| own.service.clone()),
            remote: layer.source.remote.as_deref().cloned(),
            table: layer.source.table.clone(),
            crs: layer.crs,
            kind: layer.kind,
            group: list.groups.iter().position(|g| Some(g.id) == layer.group),
            visible: layer.visible,
            opacity: layer.opacity,
            style: layer.style,
            filters: layer.sieve.filters.clone(),
            query: layer.sieve.query.clone(),
            csv: layer.source.csv.clone(),
            joins: (layer.joins.iter())
                .filter_map(|join| {
                    Some(SavedJoin {
                        table: list.rank(join.table)?,
                        how: join.how.clone(),
                    })
                })
                .collect(),
            look: layer.look,
            categories: layer.categories.clone(),
            choropleth: layer.choropleth.clone(),
            bivariate: layer.bivariate.clone(),
            size: layer.size.clone(),
            heatmap: layer.heatmap.clone(),
            hexagons: layer.hexagons.clone(),
            labels: layer.labels.clone(),
            folded: !layer.open,
        });
        let groups = list.groups.iter().map(|group| SavedGroup {
            name: group.name.clone(),
            visible: group.visible,
            open: group.open,
        });
        let mut known = list.layers.iter();
        let recent = matches!(
            list.basemap,
            Some(Basemap::OsmDark | Basemap::World | Basemap::Service(_))
        );
        let online = recent || known.clone().any(|layer| layer.images.is_some());
        let tables = known.any(|layer| layer.kind.is_none() || !layer.source.csv.is_empty());
        Self {
            version: match (online, tables) {
                (true, _) => VERSION,
                (false, true) => WITHOUT_SERVICE,
                (false, false) => WITHOUT_TABLE,
            },
            map: MapSettings {
                basemap: list.basemap.clone(),
                crs: list.wanted.code(),
                view,
            },
            groups: groups.collect(),
            layers: layers.collect(),
        }
    }

    /// Ce dont un changement mérite d'être enregistré : déplacer la carte ou replier un groupe
    /// n'en est pas un.
    pub fn content(list: &LayerList) -> Self {
        let mut content = Self::new(list, None, None);
        for group in &mut content.groups {
            group.open = true;
        }
        for layer in &mut content.layers {
            layer.folded = false;
            layer.hexagons = layer.hexagons.take().map(Hexagons::chosen);
        }
        content
    }

    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }

    /// Couches et groupes du projet, qui restent à lire, et vue de la carte. `folder` : celui du
    /// projet.
    pub fn open(self, folder: &Path, mut new_id: impl FnMut() -> u32) -> (LayerList, Option<View>) {
        let projection = Projection::from_code(self.map.crs).unwrap_or_default();
        let groups = self.groups.into_iter().map(|group| LayerGroup {
            id: new_id(),
            name: group.name,
            visible: group.visible,
            open: group.open,
        });
        let mut list = LayerList {
            groups: groups.collect(),
            projection,
            wanted: projection,
            basemap: self.map.basemap,
            ..LayerList::default()
        };
        let mut above = None;
        let mut joins = Vec::new();
        for layer in self.layers {
            joins.push(layer.joins);
            let group = layer.group.and_then(|rank| list.groups.get(rank));
            let mut group = group.map(|group| group.id);
            // Les couches d'un groupe se suivent. Dans un fichier retouché, les autres en sortent.
            if group != above && list.layers.iter().any(|l| l.group == group) {
                group = None;
            }
            above = group;
            if let Some(service) = layer.images {
                let name = layer.name;
                let own = LayerInfo::of_images(new_id(), Named { name, service });
                list.layers.push(LayerInfo {
                    visible: layer.visible,
                    opacity: layer.opacity.min(100),
                    group,
                    open: !layer.folded,
                    ..own
                });
                continue;
            }
            let path = layer.file.find(folder);
            list.layers.push(LayerInfo {
                id: new_id(),
                name: layer.name,
                // Une copie qui manque se retrouve auprès de son service.
                state: if path.is_file() || layer.remote.is_some() {
                    LayerState::Loading
                } else {
                    LayerState::Missing
                },
                source: Source {
                    path,
                    table: layer.table,
                    csv: layer.csv,
                    remote: layer.remote.map(Arc::new),
                },
                style: layer.style.settled(),
                kind: layer.kind,
                images: None,
                features: 0,
                visible: layer.visible,
                opacity: layer.opacity.min(100),
                group,
                crs: layer.crs,
                declared: None,
                edition: 0,
                off_map: true,
                sieve: Sieve {
                    filters: layer.filters,
                    query: layer.query,
                },
                joins: Vec::new(),
                look: layer.look,
                categories: layer.categories.map(Categories::settled),
                sorting: None,
                choropleth: layer.choropleth.map(Choropleth::settled),
                grading: None,
                bivariate: layer.bivariate.map(Bivariate::settled),
                crossing: None,
                size: layer.size.map(Size::settled),
                sizing: None,
                arranged: None,
                heatmap: layer.heatmap.map(Heatmap::settled),
                weighing: None,
                melted: None,
                hexagons: layer.hexagons.map(Hexagons::settled),
                locating: None,
                gathered: None,
                labels: layer.labels.map(Labels::settled),
                lettering: None,
                anchored: None,
                open: !layer.folded,
                kept: None,
                shown: None,
                data: Arc::default(),
                own: Arc::default(),
                attributes: Arc::default(),
                basis: Basis::default(),
                index: Arc::default(),
            });
        }
        list.forget_empty();
        let ids: Vec<u32> = list.layers.iter().map(|layer| layer.id).collect();
        for (id, joins) in ids.iter().zip(joins) {
            for SavedJoin { table, how } in joins {
                if let Some(table) = ids.get(table) {
                    list.set_join(*id, *table, Some(how));
                }
            }
        }
        (list, self.map.view)
    }

    /// Lit un projet, ou renvoie un code d'erreur.
    pub fn read(path: &Path) -> Result<Self, &'static str> {
        let text = fs::read_to_string(path).map_err(|error| match error.kind() {
            ErrorKind::InvalidData => "project_content",
            _ => "project_file",
        })?;
        Self::parse(&text)
    }

    fn parse(text: &str) -> Result<Self, &'static str> {
        #[derive(Deserialize)]
        struct Header {
            version: u32,
        }
        let header: Header = serde_json::from_str(text).map_err(|_| "project_content")?;
        if header.version > VERSION {
            return Err("project_newer");
        }
        serde_json::from_str(text).map_err(|_| "project_content")
    }

    /// Écrit à côté, puis remplace d'un coup : une coupure ne laisse pas un projet à moitié écrit.
    pub fn write(&self, path: &Path) -> Result<(), &'static str> {
        let text = serde_json::to_string_pretty(self).map_err(|_| "project_save")?;
        let draft = path.with_extension(format!("{EXTENSION}.tmp"));
        let written = File::create(&draft).and_then(|mut file| {
            file.write_all(text.as_bytes())?;
            file.sync_all()
        });
        written
            .and_then(|()| fs::rename(&draft, path))
            .map_err(|_| {
                let _ = fs::remove_file(&draft);
                "project_save"
            })
    }
}

/// Fichiers déplacés : où chercher les autres, sachant que `old` est maintenant `new`. Soit à côté
/// de lui, soit au même endroit que lui par rapport au dossier déplacé.
pub fn moved(path: &Path, old: &Path, new: &Path) -> Vec<PathBuf> {
    if path == old {
        return vec![new.to_owned()];
    }
    let beside = path.file_name().map(|name| new.with_file_name(name));
    let (mut before, mut after) = (old.to_owned(), new.to_owned());
    while before.file_name().is_some() && before.file_name() == after.file_name() {
        before.pop();
        after.pop();
    }
    let along = path.strip_prefix(&before).map(|rest| after.join(rest));
    along.into_iter().chain(beside).collect()
}

#[cfg(test)]
mod tests {
    use gisele_io::{Kind, Points, Rule};

    use super::*;
    use crate::layers::tests::list;

    /// Écrit par la première version du format. Il doit s'ouvrir pour toujours : ne pas y toucher.
    const FIRST: &str = r#"{
      "version": 1,
      "map": {
        "basemap": "osm",
        "crs": 2154,
        "view": { "center": [5.05, 44.0], "zoom": 9.5, "bearing": 0.0, "pitch": 60.0 }
      },
      "groups": [{ "name": "Cadastre", "visible": false, "open": false }],
      "layers": [
        {
          "name": "Communes",
          "file": { "relative": "données/communes.gpkg", "absolute": "Z:\\ailleurs\\communes.gpkg" },
          "table": "communes",
          "crs": 2154,
          "kind": "polygons",
          "group": 0,
          "visible": true,
          "opacity": 80,
          "style": {
            "color": [1, 2, 3], "fillOpacity": 40, "outline": [4, 5, 6], "outlineMatched": false,
            "outlineWidth": 2.0, "lineWidth": 3.0, "pointSize": 7.0, "ring": [7, 8, 9], "ringWidth": 1.0
          },
          "firstColor": [213, 149, 48]
        }
      ]
    }"#;

    fn open(project: Project, folder: &Path) -> LayerList {
        let mut ids = 100..;
        project.open(folder, || ids.next().unwrap()).0
    }

    #[test]
    fn a_project_comes_back_as_it_was_saved() {
        let folder = tempfile::tempdir().unwrap();
        let mut before = list(&["a", "b", "c", "d"]);
        for layer in &mut before.layers {
            layer.source.path = folder.path().join("été").join(&layer.name);
        }
        assert!(before.wrap(1, 10, "groupe".into()));
        before.join(2, 10);
        before.set_visible(10, false);
        before.set_open(10, false);
        before.set_opacity(3, 35);
        before.set_style(0, LayerStyle::new([9, 8, 7]));
        before.layers[2].source.table = Some("rues".into());
        let rule = Rule::Range {
            min: Some(500.0),
            max: None,
            empty: false,
        };
        before.set_filter(3, "contenance", Some(rule));
        before.set_query(3, Some("commune = 'Bourges'".into()));
        before.layers[1].kind = None;
        let how = Junction {
            field: "insee".into(),
            key: "code".into(),
            columns: Some(vec!["habitants".into()]),
        };
        before.set_join(3, 1, Some(how.clone()));
        before.basemap = Some(Basemap::None);
        before.wanted = Projection::Lambert93;
        let view = View {
            center: [5.4, 43.9],
            zoom: 12.25,
            bearing: -30.0,
            pitch: 45.0,
        };

        let path = folder.path().join("carte.gisele");
        let saved = Project::new(&before, Some(view), Some(folder.path()));
        saved.write(&path).unwrap();
        // Un second enregistrement remplace le premier, sans laisser de brouillon.
        saved.write(&path).unwrap();
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
        let read = Project::read(&path).unwrap();
        assert_eq!(read, saved);

        let mut ids = 100..;
        let (after, shown) = read.open(folder.path(), || ids.next().unwrap());
        assert_eq!(shown, Some(view));
        assert_eq!(Project::new(&after, shown, Some(folder.path())), saved);
        assert_eq!(after.projection, Projection::Lambert93);
        // Relié, le tableau a quitté le groupe pour le haut de la liste.
        let groups: Vec<_> = after.layers.iter().map(|layer| layer.group).collect();
        assert_eq!(groups, [None, Some(100), None, None]);
        let join = &after.layers[2].joins[0];
        assert_eq!((join.table, &join.how), (after.layers[3].id, &how));

        // Dans un fichier retouché, un tableau peut manquer ou ne pas en être un.
        let mut odd = saved;
        for table in [0, 2, 42] {
            let how = how.clone();
            odd.layers[2].joins.push(SavedJoin { table, how });
        }
        assert_eq!(open(odd, folder.path()).layers[2].joins.len(), 1);
    }

    #[test]
    fn a_project_from_the_first_version_still_opens() {
        let folder = tempfile::tempdir().unwrap();
        let list = open(Project::parse(FIRST).unwrap(), folder.path());
        let layer = &list.layers[0];
        assert_eq!((layer.name.as_str(), layer.opacity), ("Communes", 80));
        assert_eq!(layer.source.table.as_deref(), Some("communes"));
        assert_eq!(
            (layer.style.color, layer.style.line_width),
            ([1, 2, 3], 3.0)
        );
        assert_eq!(list.basemap, None, "le fond adouci n'existe plus");
        assert_eq!(list.groups[0].name, "Cadastre");
        assert_eq!(layer.state, LayerState::Missing);
        assert!(layer.sieve.is_empty());
        let expected = folder.path().join("données").join("communes.gpkg");
        assert_eq!(layer.source.path, expected, "là où il devrait être");
    }

    #[test]
    fn a_file_is_found_after_a_move() {
        let root = tempfile::tempdir().unwrap();
        let place = |name: &str| {
            let path = root.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, "").unwrap();
            path
        };
        let file = place("avant/données/routes.shp");
        let saved = SavedPath::new(&file, Some(&root.path().join("avant/cartes")));
        assert_eq!(saved.relative.as_deref(), Some("../données/routes.shp"));

        // Projet déplacé avec ses données : les siennes passent avant les anciennes.
        let copy = place("après/données/routes.shp");
        let after = root.path().join("après").join("cartes");
        assert_eq!(saved.clone().find(&after), copy);
        // Projet déplacé seul.
        let alone = root.path().join("seul").join("cartes");
        assert_eq!(saved.find(&alone), file);
    }

    #[test]
    fn paths_are_relative_when_they_can_be() {
        let from = |folder: &str, path: &str| relative(Path::new(folder), Path::new(path));
        assert_eq!(from("/a/b", "/a/b/c.shp").as_deref(), Some("c.shp"));
        assert_eq!(
            from("/a/b/c", "/a/d/e.shp").as_deref(),
            Some("../../d/e.shp")
        );
        assert_eq!(from("/a", "/b.shp").as_deref(), Some("../b.shp"));
        if cfg!(windows) {
            assert_eq!(from(r"C:\a", r"D:\a\b.shp"), None, "autre disque");
            assert_eq!(from(r"C:\a", r"C:\a\b.shp").as_deref(), Some("b.shp"));
        }
        assert_eq!(settle(Path::new("/a/b/../../c")), Path::new("/c"));
    }

    #[test]
    fn other_lost_files_are_looked_for_nearby() {
        let old = Path::new("/disque/sig/vaucluse/communes.shp");
        let new = Path::new("/sauvegarde/sig/vaucluse/communes.shp");
        let places = |path: &str| moved(Path::new(path), old, new);
        assert_eq!(moved(old, old, new), [new]);
        let along = Path::new("/sauvegarde/sig/gard/routes.shp");
        let beside = Path::new("/sauvegarde/sig/vaucluse/routes.shp");
        assert_eq!(places("/disque/sig/gard/routes.shp"), [along, beside]);
        assert_eq!(places("/réseau/routes.shp"), [beside]);
    }

    #[test]
    fn a_table_is_saved_with_its_settings() {
        let mut before = list(&["communes", "population"]);
        assert_eq!(Project::new(&before, None, None).version, WITHOUT_TABLE);
        let settings = CsvSettings {
            kinds: [("code".into(), Kind::Text)].into(),
            ..CsvSettings::default()
        };
        before.layers[1].kind = None;
        before.layers[1].source.csv = settings.clone();
        let saved = Project::new(&before, None, None);
        assert_eq!(saved.version, WITHOUT_SERVICE);
        let text = serde_json::to_string(&saved).unwrap();
        assert_eq!(
            text.matches(r#""csv":{"kinds":{"code":"text"}}"#).count(),
            1
        );
        let after = open(Project::parse(&text).unwrap(), Path::new("."));
        assert_eq!(after.layers[1].kind, None);
        assert_eq!(after.layers[1].source.csv, settings);
        assert!(after.layers[0].source.csv.is_empty());

        // Placé sur la carte, il demande encore cette version.
        before.layers[1].kind = Some(GeometryKind::Points);
        before.layers[1].source.csv.points = Some(Points {
            x: "lon".into(),
            y: "lat".into(),
        });
        let saved = Project::new(&before, None, None);
        assert_eq!(saved.version, WITHOUT_SERVICE);
        let text = serde_json::to_string(&saved).unwrap();
        assert!(text.contains(r#""points":{"x":"lon","y":"lat"}"#));
        let after = open(Project::parse(&text).unwrap(), Path::new("."));
        assert_eq!(after.layers[1].source.csv, before.layers[1].source.csv);
        assert_eq!(after.layers[1].kind, Some(GeometryKind::Points));
    }

    #[test]
    fn images_are_saved_without_their_key() {
        let mut before = list(&["communes"]);
        let service = Service {
            zooms: [2, 18],
            side: Some(512),
            user: Some("moi".into()),
            ..Service::new("https://a.org/{z}/{x}/{y}?key={key}")
        };
        let own = Named {
            name: "Rues".into(),
            service: service.clone(),
        };
        let mut layer = LayerInfo::of_images(7, own.clone());
        (layer.opacity, layer.visible) = (40, false);
        before.add_images(layer);
        before.basemap = Some(Basemap::Service(own.clone().into()));
        let saved = Project::new(&before, None, None);
        assert_eq!(saved.version, VERSION);
        let text = serde_json::to_string(&saved).unwrap();
        let expected = r#"{"address":"https://a.org/{z}/{x}/{y}?key={key}","zooms":[2,18],"side":512,"user":"moi"}"#;
        assert!(text.contains(&format!(r#""images":{expected}"#)), "{text}");
        assert!(text.contains(r#""basemap":{"service":{"name":"Rues","address""#));
        assert_eq!(
            text.matches(r#""file""#).count(),
            1,
            "elle n'a pas de fichier"
        );

        let after = open(Project::parse(&text).unwrap(), Path::new("."));
        let layer = &after.layers[0];
        assert_eq!(
            (&*layer.name, layer.opacity, layer.visible),
            ("Rues", 40, false)
        );
        assert_eq!(layer.images.as_ref().unwrap().service, service);
        assert!(!layer.is_lost());
        assert_eq!(after.basemap, before.basemap);
        // Ces fonds n'existaient pas non plus dans les versions d'avant.
        for basemap in [Basemap::World, Basemap::OsmDark] {
            let mut recent = list(&[]);
            recent.basemap = Some(basemap);
            assert_eq!(Project::new(&recent, None, None).version, VERSION);
        }
    }

    #[test]
    fn data_from_a_service_remembers_where_it_comes_from() {
        let folder = tempfile::tempdir().unwrap();
        let mut before = list(&["bâtiments"]);
        let remote = Remote {
            service: Service::new("https://a.org/ows?SERVICE=WFS&key={key}"),
            parts: gisele_io::Parts {
                page: Some(5000),
                recent: true,
            },
            zone: Some([4.5, 43.5, 5.5, 44.5]),
        };
        let source = &mut before.layers[0].source;
        source.path = folder.path().join("ailleurs").join("copie.gpkg");
        source.remote = Some(Arc::new(remote.clone()));
        let text = serde_json::to_string(&Project::new(&before, None, None)).unwrap();
        // Sur un autre ordinateur, la copie manque : la couche l'attend, au lieu d'être perdue.
        let after = open(Project::parse(&text).unwrap(), folder.path());
        let layer = &after.layers[0];
        assert_eq!(layer.source.remote.as_deref(), Some(&remote));
        assert_eq!(layer.state, LayerState::Loading);
    }

    #[test]
    fn a_damaged_project_is_refused() {
        let error = |text: &str| Project::parse(text).unwrap_err();
        assert_eq!(error(""), "project_content");
        assert_eq!(error("{}"), "project_content");
        assert_eq!(error(&FIRST[..400]), "project_content");
        assert_eq!(
            error(&FIRST.replace("\"visible\"", "\"autre\"")),
            "project_content"
        );
        assert_eq!(error(r#"{"version": 99, "autre": 1}"#), "project_newer");
        // Une rubrique inconnue ne gêne pas.
        let more = FIRST.replacen('{', r#"{"note": "à revoir","#, 1);
        assert!(Project::parse(&more).is_ok());

        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("carte.gisele");
        assert_eq!(Project::read(&path), Err("project_file"));
        fs::write(&path, [0x7b, 0xe9]).unwrap();
        assert_eq!(Project::read(&path), Err("project_content"));
        let project = Project::parse(FIRST).unwrap();
        assert_eq!(
            project.write(&path.join("absent").join("x")),
            Err("project_save")
        );
    }

    /// Un fichier retouché à la main ne doit pas mélanger les couches de deux groupes.
    #[test]
    fn groups_stay_in_one_piece() {
        let mut project = Project::new(&list(&["a", "b", "c", "d"]), None, None);
        for (layer, group) in project.layers.iter_mut().zip([0, 1, 0, 42]) {
            layer.group = Some(group);
            layer.opacity = 200;
        }
        let group = |name: &str| SavedGroup {
            name: name.into(),
            visible: true,
            open: true,
        };
        project.groups = vec![group("x"), group("y"), group("vide")];
        let list = open(project, Path::new("/"));
        let groups: Vec<_> = list.layers.iter().map(|layer| layer.group).collect();
        assert_eq!(groups, [Some(100), Some(101), None, None]);
        assert_eq!(list.groups.len(), 2);
        assert!(list.layers.iter().all(|layer| layer.opacity == 100));
    }

    #[test]
    fn looking_around_is_not_a_change() {
        let mut list = list(&["a", "b"]);
        list.wrap(0, 10, "groupe".into());
        let saved = Project::content(&list);
        list.set_open(10, false);
        list.layers[1].state = LayerState::Missing;
        assert_eq!(Project::content(&list), saved);
        list.set_visible(1, false);
        assert_ne!(Project::content(&list), saved);
        list.set_visible(1, true);
        assert_eq!(Project::content(&list), saved, "annulé à la main");
        list.basemap = Some(Basemap::None);
        assert_ne!(Project::content(&list), saved);
    }
}
