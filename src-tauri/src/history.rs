//! Annuler et rétablir. Chaque action garde la liste telle qu'elle était avant elle, sans les
//! données des couches : une couche retirée se relit dans son fichier.

use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::joins::Basis;
use crate::layers::{LayerInfo, LayerList, LayerState};
use crate::legend::Look;
use crate::project::Project;

/// Actions que l'on peut annuler, au plus.
const MOST: usize = 100;
/// Un réglage repris après une pause plus longue est une autre action.
const PAUSE: Duration = Duration::from_millis(800);

/// Changements qui se suivent et ne font qu'une action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Series {
    /// Curseur ou couleur d'une couche, tant que la main bouge.
    Opacity(u32),
    Style(u32),
    Labels(u32),
    /// Une ligne d'une légende, d'après son type et son rang.
    Entry(u32, Look, Option<u32>),
    /// Nombre de classes d'une choroplèthe.
    Classes(u32),
    /// Ses limites, ou celles d'un des deux nombres d'une bivariée, d'après son rang.
    Limits(u32, usize),
    /// Valeurs cochées l'une après l'autre dans un filtre.
    Filter(u32),
    /// Fichiers ouverts ensemble : numéro du travail qui les lit.
    Opening(u32),
}

/// Ce que l'interface en sait.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Reach {
    pub undo: bool,
    pub redo: bool,
}

#[derive(Default)]
pub struct History {
    past: Vec<LayerList>,
    future: Vec<LayerList>,
    /// Dernière action, si la suivante peut la prolonger.
    last: Option<(Series, Instant)>,
}

/// La liste, sans les données des couches ni ce qui ne s'annule pas.
fn light(list: &LayerList) -> LayerList {
    let layers = list.layers.iter().map(|layer| LayerInfo {
        data: Arc::default(),
        own: Arc::default(),
        attributes: Arc::default(),
        basis: Basis::default(),
        index: Arc::default(),
        kept: None,
        shown: None,
        sorting: None,
        grading: None,
        crossing: None,
        sizing: None,
        arranged: None,
        weighing: None,
        melted: None,
        lettering: None,
        anchored: None,
        ..layer.clone()
    });
    LayerList {
        layers: layers.collect(),
        groups: list.groups.clone(),
        wanted: list.wanted,
        basemap: list.basemap.clone(),
        ..LayerList::default()
    }
}

impl History {
    /// Fait une action. Elle ne compte que si elle change ce qu'un projet enregistre : replier un
    /// groupe ne s'annule pas.
    pub fn record<T>(
        &mut self,
        list: &mut LayerList,
        series: Option<Series>,
        at: Instant,
        change: impl FnOnce(&mut LayerList) -> T,
    ) -> T {
        let before = light(list);
        let result = change(list);
        if Project::content(&before) == Project::content(list) {
            return result;
        }
        let follows = self.last.is_some_and(|(last, time)| {
            let paused = !matches!(last, Series::Opening(_)) && at - time > PAUSE;
            Some(last) == series && !paused
        });
        self.last = series.map(|series| (series, at));
        self.future.clear();
        if !follows {
            self.past.push(before);
            if self.past.len() > MOST {
                self.past.remove(0);
            }
        }
        result
    }

    /// Contenu à retrouver, en arrière ou en avant.
    pub fn step(&mut self, back: bool, now: &LayerList) -> Option<LayerList> {
        self.last = None;
        let (from, to) = if back {
            (&mut self.past, &mut self.future)
        } else {
            (&mut self.future, &mut self.past)
        };
        let current = Project::content(now);
        while let Some(found) = from.pop() {
            // Un curseur revenu à son point de départ n'a rien changé.
            if Project::content(&found) != current {
                to.push(light(now));
                return Some(found);
            }
        }
        None
    }

    pub fn reach(&self) -> Reach {
        Reach {
            undo: !self.past.is_empty(),
            redo: !self.future.is_empty(),
        }
    }
}

/// Ce que la carte doit faire pour suivre un retour.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Followup {
    /// Couches revenues dont une copie est déjà sur la carte : la copie, puis la couche.
    pub copies: Vec<(u32, u32)>,
    /// Couches parties, ou à relire autrement.
    pub removed: Vec<u32>,
}

/// Une couche telle qu'elle était, avec les données de `source`.
fn dress(source: &LayerInfo, then: LayerInfo) -> LayerInfo {
    LayerInfo {
        id: then.id,
        name: then.name,
        style: then.style,
        visible: then.visible,
        opacity: then.opacity,
        group: then.group,
        sieve: then.sieve,
        joins: then.joins,
        look: then.look,
        categories: then.categories,
        choropleth: then.choropleth,
        bivariate: then.bivariate,
        size: then.size,
        heatmap: then.heatmap,
        hexagons: then.hexagons,
        labels: then.labels,
        // Les réglages affichés sont à relire.
        edition: source.edition + 1,
        ..source.clone()
    }
}

impl LayerList {
    /// Revient à un contenu gardé par l'historique. Les couches encore là gardent leurs données ;
    /// les autres, et celles qui changent de système de coordonnées, attendent leur fichier.
    pub fn restore(&mut self, then: LayerList) -> Followup {
        let mut follow = Followup::default();
        let now = std::mem::take(&mut self.layers);
        for then in then.layers {
            if then.images.is_some() {
                // Aucune donnée à retrouver.
                self.layers.push(LayerInfo {
                    edition: then.edition + 1,
                    ..then
                });
                continue;
            }
            let layer = if let Some(layer) = now.iter().find(|layer| layer.id == then.id) {
                let (crs, declared) = (then.crs, then.declared);
                let (csv, kind) = (then.source.csv.clone(), then.kind);
                let mut layer = dress(layer, then);
                // Relu entre-temps dans un autre système, le fichier a raison.
                if layer.crs != crs && layer.declared == declared {
                    layer.crs = crs;
                    if layer.state == LayerState::Ready {
                        layer.state = LayerState::Loading;
                    }
                }
                // Un tableau lu autrement n'a plus les mêmes colonnes, ou n'est plus sur la carte.
                if layer.source.csv != csv {
                    layer.source.csv = csv;
                    layer.kind = kind;
                    layer.state = LayerState::Loading;
                    layer.empty();
                    follow.removed.push(layer.id);
                }
                layer
            } else {
                let twin = now.iter().find(|layer| {
                    layer.state == LayerState::Ready
                        && layer.source == then.source
                        && layer.crs == then.crs
                });
                if let Some(twin) = twin {
                    follow.copies.push((twin.id, then.id));
                    dress(twin, then)
                } else {
                    LayerInfo {
                        state: LayerState::Loading,
                        ..then
                    }
                }
            };
            self.layers.push(layer);
        }
        let gone = now.iter().map(|layer| layer.id);
        (follow.removed).extend(gone.filter(|id| self.rank(*id).is_none()));
        // Déplier un groupe ne s'annule pas.
        let open = |id| self.groups.iter().find(|g| g.id == id).map(|g| g.open);
        let groups = then.groups.into_iter().map(|mut group| {
            group.open = open(group.id).unwrap_or(group.open);
            group
        });
        self.groups = groups.collect();
        self.wanted = then.wanted;
        self.basemap = then.basemap;
        follow
    }
}

#[cfg(test)]
mod tests {
    use gisele_core::layer::VectorData;
    use gisele_core::projection::Projection;
    use gisele_core::style::LayerStyle;
    use gisele_io::{CsvSettings, Encoding, Rule};

    use super::*;
    use crate::filters::tests::towns;
    use crate::joins::Junction;
    use crate::layers::tests::list;
    use crate::map_view::Basemap;

    /// Une liste, son histoire et une horloge.
    struct Desk {
        list: LayerList,
        history: History,
        now: Instant,
    }

    impl Desk {
        fn new(names: &[&str]) -> Self {
            Self {
                list: list(names),
                history: History::default(),
                now: Instant::now(),
            }
        }

        /// Une action, `wait` millisecondes après la précédente.
        fn act(&mut self, wait: u64, series: Option<Series>, change: impl FnOnce(&mut LayerList)) {
            self.now += Duration::from_millis(wait);
            (self.history).record(&mut self.list, series, self.now, change);
        }

        fn go(&mut self, back: bool) -> Option<Followup> {
            let then = self.history.step(back, &self.list)?;
            Some(self.list.restore(then))
        }

        fn names(&self) -> Vec<&str> {
            self.list.layers.iter().map(|l| l.name.as_str()).collect()
        }
    }

    #[test]
    fn several_actions_are_undone_then_redone() {
        let mut desk = Desk::new(&["a", "b"]);
        assert!(desk.go(true).is_none());
        desk.act(0, None, |list| list.rename(0, "routes"));
        desk.act(0, None, |list| list.move_layer(0, None, 1));
        desk.act(0, None, |list| list.set_visible(1, false));
        desk.act(0, None, |list| list.wanted = Projection::Lambert93);
        desk.act(0, None, |list| list.basemap = Some(Basemap::None));
        assert_eq!(desk.go(true), Some(Followup::default()));
        assert_eq!(desk.list.basemap, None);
        desk.go(true);
        assert_eq!(desk.list.wanted, Projection::default());
        desk.go(true);
        assert!(desk.list.layers[0].visible);
        assert_eq!(desk.names(), ["b", "routes"]);
        desk.go(true);
        assert_eq!(desk.names(), ["routes", "b"]);
        desk.go(true);
        assert_eq!(desk.names(), ["a", "b"]);
        assert!(desk.go(true).is_none());
        let reach = |undo, redo| Reach { undo, redo };
        assert_eq!(desk.history.reach(), reach(false, true));

        for _ in 0..5 {
            desk.go(false);
        }
        assert_eq!(desk.names(), ["b", "routes"]);
        assert!(!desk.list.layers[0].visible);
        assert_eq!(desk.list.basemap, Some(Basemap::None));
        assert_eq!(desk.history.reach(), reach(true, false));

        // Une nouvelle action efface ce qui restait à rétablir.
        desk.go(true);
        desk.act(0, None, |list| list.rename(1, "bourgs"));
        assert_eq!(desk.history.reach(), reach(true, false));
    }

    #[test]
    fn images_come_back_without_being_read() {
        let mut desk = Desk::new(&["a"]);
        desk.act(0, None, |list| {
            list.add_images(LayerInfo::of_images(5, crate::services::world()));
        });
        desk.act(0, None, |list| list.set_opacity(5, 30));
        desk.act(0, None, |list| {
            list.remove(5);
        });
        assert_eq!(desk.names(), ["a"]);
        let back = desk.go(true).unwrap();
        assert_eq!(back, Followup::default(), "rien à lire ni à copier");
        assert_eq!(desk.names(), ["VersaTiles", "a"]);
        assert_eq!(desk.list.layers[0].opacity, 30);
        desk.go(true);
        assert_eq!(desk.list.layers[0].opacity, 100);
        // Repartie, la carte l'oublie.
        assert_eq!(desk.go(true).unwrap().removed, [5]);
    }

    #[test]
    fn a_moving_slider_is_one_action() {
        let mut desk = Desk::new(&["a", "b"]);
        let opacity = |id, wait, value| {
            move |desk: &mut Desk| {
                let series = Some(Series::Opacity(id));
                desk.act(wait, series, |list| list.set_opacity(id, value));
            }
        };
        for value in [90, 70, 40] {
            opacity(0, 300, value)(&mut desk);
        }
        opacity(1, 100, 50)(&mut desk);
        opacity(1, 2000, 20)(&mut desk);
        let mut seen = Vec::new();
        while desk.go(true).is_some() {
            seen.push([0, 1].map(|rank| desk.list.layers[rank].opacity));
        }
        assert_eq!(seen, [[40, 50], [40, 100], [100, 100]]);

        // Revenu à son point de départ, le curseur n'a rien changé.
        desk.act(0, None, |list| list.rename(0, "routes"));
        for value in [60, 100] {
            opacity(0, 100, value)(&mut desk);
        }
        desk.go(true);
        assert_eq!(desk.names(), ["a", "b"]);
    }

    #[test]
    fn what_changes_nothing_is_not_an_action() {
        let mut desk = Desk::new(&["a", "b"]);
        desk.act(0, None, |list| assert!(list.wrap(0, 9, "groupe".into())));
        desk.go(true);
        desk.act(0, None, |list| list.rename(1, "  "));
        desk.act(0, None, |list| list.set_visible(1, true));
        assert!(desk.history.reach().redo, "rien n'est effacé");
        desk.go(false);
        desk.act(0, None, |list| list.set_open(9, false));
        desk.act(0, None, |list| list.rename(9, "limites"));
        desk.go(true);
        let group = &desk.list.groups[0];
        assert_eq!((group.name.as_str(), group.open), ("groupe", false));
    }

    #[test]
    fn files_opened_together_leave_together() {
        let mut desk = Desk::new(&["a"]);
        let more = list(&["a", "b", "c"]).layers;
        for layer in &more[1..] {
            let layer = layer.clone();
            desk.act(9000, Some(Series::Opening(4)), |list| {
                list.layers.push(layer);
            });
        }
        let follow = desk.go(true).unwrap();
        assert_eq!(follow.removed, [1, 2]);
        assert_eq!(desk.names(), ["a"]);
        // Rétablies, elles se relisent.
        assert_eq!(desk.go(false), Some(Followup::default()));
        let states: Vec<_> = desk.list.layers.iter().map(|l| l.state).collect();
        use LayerState::{Loading, Ready};
        assert_eq!(states, [Ready, Loading, Loading]);
    }

    #[test]
    fn a_removed_layer_comes_back_as_it_was() {
        let mut desk = Desk::new(&["a", "b", "c"]);
        let data = Arc::new(VectorData {
            features: 3,
            ..VectorData::default()
        });
        for layer in &mut desk.list.layers {
            layer.data = data.clone();
        }
        let style = LayerStyle::new([1, 2, 3]);
        desk.act(0, None, |list| assert!(list.wrap(1, 9, "groupe".into())));
        desk.act(0, None, |list| list.set_style(1, style));
        desk.act(0, None, |list| assert_eq!(list.remove(1), [1]));
        assert!(desk.list.groups.is_empty());
        desk.go(true);
        assert_eq!(desk.names(), ["a", "b", "c"]);
        let layer = &desk.list.layers[1];
        assert_eq!((layer.style, layer.group), (style, Some(9)));
        assert_eq!(layer.state, LayerState::Loading);
        assert!(!layer.is_drawn(), "l'historique ne garde pas les données");
        assert!(Arc::ptr_eq(&desk.list.layers[0].data, &data));

        // Une copie encore là évite de relire le fichier.
        desk.act(0, None, |list| {
            assert!(list.duplicate(0, 20, "copie".into()));
        });
        desk.act(0, None, |list| assert_eq!(list.remove(0), [0]));
        assert_eq!(desk.go(true).unwrap().copies, [(20, 0)]);
        assert_eq!(desk.names(), ["a", "copie", "b", "c"]);
        assert!(Arc::ptr_eq(&desk.list.layers[0].data, &data));
    }

    #[test]
    fn several_removed_layers_come_back_at_once() {
        let mut desk = Desk::new(&["a", "tableau", "b", "c"]);
        desk.list.layers[1].kind = None;
        let how = Junction {
            field: "code".into(),
            key: "code".into(),
            columns: None,
        };
        desk.act(0, None, |list| list.set_join(2, 1, Some(how)));
        desk.act(0, None, |list| assert!(list.wrap(3, 9, "groupe".into())));
        let before: Vec<String> = desk.names().iter().map(ToString::to_string).collect();
        // Une couche avec son tableau, dans les deux ordres, et la seule couche d'un groupe.
        for ids in [[2, 1, 3], [1, 3, 2]] {
            desk.act(0, None, |list| assert_eq!(list.remove_all(&ids), ids));
            assert_eq!(desk.names(), ["a"]);
            assert!(desk.list.groups.is_empty());
            desk.go(true);
            assert_eq!(desk.names(), before);
            let joined = desk.list.layers.iter().find(|layer| layer.id == 2).unwrap();
            assert_eq!(joined.joins[0].table, 1);
            assert_eq!(desk.list.groups.len(), 1);
        }
    }

    #[test]
    fn a_coordinate_system_is_undone_unless_the_file_changed() {
        let mut desk = Desk::new(&["a"]);
        desk.list.layers[0].declared = Some(2154);
        desk.act(0, None, |list| list.layers[0].crs = 3857);
        desk.go(true);
        let layer = &mut desk.list.layers[0];
        assert_eq!((layer.crs, layer.state), (2154, LayerState::Loading));
        layer.state = LayerState::Ready;
        desk.go(false);
        // Le fichier, relu, annonce maintenant un autre système.
        let layer = &mut desk.list.layers[0];
        layer.state = LayerState::Ready;
        (layer.crs, layer.declared) = (4326, Some(4326));
        desk.go(true);
        let layer = &desk.list.layers[0];
        assert_eq!((layer.crs, layer.state), (4326, LayerState::Ready));
    }

    #[test]
    fn the_reading_of_a_table_is_undone() {
        let mut desk = Desk::new(&["population"]);
        desk.list.layers[0].kind = None;
        let settings = CsvSettings {
            encoding: Some(Encoding::Dos),
            ..CsvSettings::default()
        };
        desk.act(0, None, |list| assert!(list.set_csv(0, settings.clone())));
        desk.list.layers[0].state = LayerState::Ready;
        // La carte retire le tableau, qui revient une fois relu.
        assert_eq!(desk.go(true).unwrap().removed, [0]);
        let layer = &desk.list.layers[0];
        assert!(layer.source.csv.is_empty());
        assert_eq!((layer.state, layer.features), (LayerState::Loading, 0));
        desk.go(false);
        assert_eq!(desk.list.layers[0].source.csv, settings);
    }

    #[test]
    fn filters_are_undone() {
        let mut desk = Desk::new(&["a"]);
        desk.list = towns();
        let rule = |max| Rule::Range {
            min: None,
            max: Some(max),
            empty: false,
        };
        let filter = |desk: &mut Desk, wait, max| {
            desk.act(wait, Some(Series::Filter(0)), |list| {
                list.set_filter(0, "surface", Some(rule(max)));
            });
        };
        filter(&mut desk, 0, 100.0);
        filter(&mut desk, 2000, 50.0);
        filter(&mut desk, 200, 10.0);
        assert!(desk.list.layers[0].is_behind());
        desk.go(true);
        assert_eq!(desk.list.layers[0].sieve.filters[0].rule, rule(100.0));
        desk.go(true);
        let layer = &desk.list.layers[0];
        assert!(layer.sieve.is_empty() && !layer.is_behind());
        desk.go(false);
        assert_eq!(desk.list.layers[0].sieve.filters[0].rule, rule(100.0));
        desk.act(0, None, |list| {
            list.set_query(0, Some("surface > 5".into()));
        });
        assert!(desk.list.layers[0].is_behind());
        desk.go(true);
        assert_eq!(desk.list.layers[0].sieve.query, None);
        // Une couche retirée revient avec ses filtres.
        desk.act(0, None, |list| assert_eq!(list.remove(0), [0]));
        desk.go(true);
        assert_eq!(desk.list.layers[0].sieve.filters[0].rule, rule(100.0));
    }

    #[test]
    fn old_actions_are_forgotten() {
        let mut desk = Desk::new(&["a"]);
        for n in 0..MOST + 5 {
            desk.act(0, None, |list| list.rename(0, &n.to_string()));
        }
        let mut count = 0;
        while desk.go(true).is_some() {
            count += 1;
        }
        assert_eq!((count, desk.names()), (MOST, vec!["4"]));
    }
}
