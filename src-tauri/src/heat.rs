//! Densité des points : chacun s'étale en une tache, et les taches s'ajoutent. Un point compte pour
//! un, ou pour la valeur d'un champ.
//!
//! L'endroit le plus dense de toute la couche prend la couleur la plus forte : se déplacer ne change
//! aucune couleur. Un filtre, si : il ne reste que ce qu'il garde.

use std::ops::RangeInclusive;
use std::sync::{Arc, Weak};

use gisele_core::crs::{Crs, Placer};
use gisele_core::density::Density;
use gisele_core::layer::{Position, Shape, VectorData};
use gisele_core::projection::Projection;
use gisele_io::Attributes;
use gisele_render::Heat;
use serde::{Deserialize, Serialize, Serializer};

use crate::choropleth::{Measure, Numbers};
use crate::filters::{Columns, Facts, Kept, features, same_features};
use crate::layers::{LayerInfo, LayerList, LayerState, guard};
use crate::legend::{Entry, Legend, Look, Paint, first_heat, heat};

/// Bornes des réglages. Les mêmes que dans `ui/src/heatmap.ts`.
const PIXELS: RangeInclusive<f32> = 3.0..=150.0;
const METERS: RangeInclusive<f32> = 1.0..=1_000_000.0;
const INTENSITY: RangeInclusive<f32> = 1.0..=20.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Spreading {
    /// Rayon d'une tache.
    radius: f32,
    /// Il est en mètres, au sol. Sinon, en pixels.
    metric: bool,
    /// À 1, seul l'endroit le plus dense prend la dernière couleur. Au-delà, les autres s'en
    /// rapprochent d'autant.
    intensity: f32,
    /// Les points restent visibles, par-dessus.
    dots: bool,
}

impl Default for Spreading {
    fn default() -> Self {
        Self {
            radius: 25.0,
            metric: false,
            intensity: 1.0,
            dots: false,
        }
    }
}

impl Spreading {
    fn settled(self) -> Self {
        let within = |value: f32, range: RangeInclusive<f32>| {
            let kept = value.clamp(*range.start(), *range.end());
            if kept.is_nan() { *range.start() } else { kept }
        };
        Self {
            radius: within(self.radius, if self.metric { METERS } else { PIXELS }),
            intensity: within(self.intensity, INTENSITY),
            ..self
        }
    }
}

/// Réglages gardés par la couche, même quand elle est représentée autrement.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Heatmap {
    /// Ce que compte chaque point. `None` : un.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    spreading: Spreading,
    #[serde(flatten)]
    pub legend: Legend,
}

/// Ce que l'interface en sait.
pub fn brief<S: Serializer>(map: &Option<Heatmap>, serializer: S) -> Result<S::Ok, S::Error> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Brief<'a> {
        field: Option<&'a str>,
        spreading: Spreading,
        title: Option<&'a str>,
        palette: &'a str,
        reversed: bool,
        empty: &'a Entry,
        same_outline: bool,
        outline: [u8; 3],
    }
    let brief = map.as_ref().map(|map| Brief {
        field: map.field.as_deref(),
        spreading: map.spreading,
        title: map.legend.title.as_deref(),
        palette: &map.legend.palette,
        reversed: map.legend.reversed,
        empty: &map.legend.empty,
        same_outline: map.legend.same_outline,
        outline: map.legend.outline,
    });
    brief.serialize(serializer)
}

impl Heatmap {
    pub fn new(layer: &LayerInfo) -> Self {
        Self {
            field: None,
            spreading: Spreading::default(),
            legend: Legend::new(first_heat(), layer.kind, &layer.style),
        }
    }

    /// Écarte ce qui n'a pas de sens, dans un projet retouché.
    pub fn settled(self) -> Self {
        Self {
            field: self.field,
            spreading: self.spreading.settled(),
            legend: self.legend.settled(),
        }
    }

    fn measure(&self) -> Option<Measure> {
        let field = self.field.clone()?;
        Some(Measure {
            field,
            divisor: None,
        })
    }
}

/// Ce que compte chaque entité.
#[derive(Debug)]
pub struct Weighing {
    /// D'où cela vient. Sans champ, les attributs peuvent changer.
    attributes: Weak<Attributes>,
    data: Weak<VectorData>,
    crs: u16,
    field: Option<String>,
    /// `None` : un chacune. Ou le champ qui n'existe pas, ou plus.
    numbers: Result<Option<Arc<Numbers>>, String>,
}

impl Serialize for Weighing {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Brief {
            found: bool,
        }
        let found = self.numbers.is_ok();
        Brief { found }.serialize(serializer)
    }
}

impl Weighing {
    /// Champ qui n'existe pas, ou plus.
    pub fn lost(&self) -> Option<&str> {
        self.numbers.as_ref().err().map(String::as_str)
    }

    fn answers(&self, map: &Heatmap, facts: Facts) -> bool {
        let same = self.attributes.as_ptr() == Arc::as_ptr(facts.attributes);
        (same || self.field.is_none())
            && self.data.as_ptr() == Arc::as_ptr(facts.data)
            && self.crs == facts.crs
            && self.field == map.field
    }

    /// Points des entités gardées, et ce que compte chacun. Une entité faite de plusieurs points
    /// partage sa valeur entre eux.
    fn points(&self, data: &VectorData, kept: Option<&[u32]>) -> Vec<(Position, f64)> {
        let values = self.numbers.as_ref().ok().and_then(Option::as_ref);
        let one = |feature: usize| {
            let own = data.parts(Shape::Points, feature);
            let weight = values.map_or(1.0, |numbers| {
                let value = numbers.values.get(feature).copied().unwrap_or(f64::NAN);
                value / own.len() as f64
            });
            data.points[own].iter().map(move |point| (*point, weight))
        };
        match kept {
            Some(kept) => kept.iter().flat_map(|rank| one(*rank as usize)).collect(),
            None => (0..data.features).flat_map(one).collect(),
        }
    }
}

/// Densité d'une couche, prête à être dessinée.
#[derive(Debug)]
pub struct Melted {
    weighing: Arc<Weighing>,
    /// Entités que gardaient ses filtres.
    kept: Option<Arc<Kept>>,
    density: Arc<Density>,
}

impl Melted {
    fn new(
        weighing: &Arc<Weighing>,
        data: &VectorData,
        metric: bool,
        kept: &Option<Arc<Kept>>,
        map: Projection,
    ) -> Result<Arc<Self>, &'static str> {
        let placer = Placer::new(Crs::from_code(weighing.crs).ok_or("content")?, map);
        let work = || {
            let points = weighing.points(data, features(kept));
            Ok(Density::new(&points, metric, &placer))
        };
        Ok(Arc::new(Self {
            weighing: weighing.clone(),
            kept: kept.clone(),
            density: Arc::new(guard(work)?),
        }))
    }
}

impl LayerInfo {
    /// Densité qu'elle montre, si elle est représentée ainsi.
    pub fn shown_heatmap(&self) -> Option<&Heatmap> {
        let shown = self.heatmap.as_ref();
        shown.filter(|_| self.look == Look::Heatmap)
    }

    /// On sait ce que compte chacun de ses points, d'après ses attributs actuels.
    pub fn is_weighed(&self) -> bool {
        let shown = self.shown_heatmap().zip(self.weighing.as_ref());
        shown.is_some_and(|(map, weighing)| weighing.answers(map, self.facts()))
    }

    /// Prend ces comptes s'ils sont encore d'actualité.
    pub fn weighed_by(&mut self, weighing: &Arc<Weighing>) {
        let map = self.shown_heatmap();
        if map.is_some_and(|map| weighing.answers(map, self.facts())) {
            self.weighing = Some(weighing.clone());
        }
    }

    /// Calcule sa densité. `None` : elle n'en montre pas, ou son champ manque.
    pub fn melt(
        &self,
        kept: &Option<Arc<Kept>>,
        map: Projection,
    ) -> Option<Result<Arc<Melted>, &'static str>> {
        let weighing = self.weighing.as_ref().filter(|_| self.is_weighed())?;
        let metric = self.shown_heatmap()?.spreading.metric;
        (weighing.lost().is_none()).then(|| Melted::new(weighing, &self.data, metric, kept, map))
    }

    /// Cette densité est la sienne, si elle garde ces entités dans cette projection.
    pub fn melts_into(&self, melted: &Melted, kept: &Option<Arc<Kept>>, map: Projection) -> bool {
        let same = |weighing| Arc::ptr_eq(&melted.weighing, weighing);
        let metric = |shown: &Heatmap| shown.spreading.metric == melted.density.metric;
        self.shown_heatmap().is_some_and(metric)
            && self.weighing.as_ref().is_some_and(same)
            && same_features(&melted.kept, kept)
            && melted.density.projection == map
    }

    /// Prend cette densité si elle est encore d'actualité.
    pub fn melted_by(&mut self, melted: &Arc<Melted>) {
        if self.melts_into(melted, &self.shown, self.index.projection) {
            self.melted = Some(melted.clone());
        }
    }

    /// Sa densité attend de suivre ses attributs, ses filtres ou la projection.
    pub fn is_unmelted(&self) -> bool {
        let ready = self.state == LayerState::Ready && self.is_drawn() && self.is_weighed();
        let known =
            |melted: &Arc<Melted>| self.melts_into(melted, &self.shown, self.index.projection);
        ready
            && (self.weighing.as_ref()).is_some_and(|weighing| weighing.lost().is_none())
            && !self.melted.as_ref().is_some_and(known)
    }

    /// Ce que la carte doit en savoir. Ses filtres peuvent avoir changé : elle montre alors la
    /// densité d'avant.
    pub fn heated(&self, map: &Heatmap) -> Paint {
        let Some(weighing) = self.weighing.as_ref().filter(|_| self.is_weighed()) else {
            return Paint::Awaited;
        };
        if weighing.lost().is_some() {
            return Paint::Plain;
        }
        let spreading = map.spreading;
        // Un rayon en mètres ne se lit pas dans une densité comptée en pixels.
        let melted = self.melted.as_ref().filter(|melted| {
            Arc::ptr_eq(&melted.weighing, weighing) && melted.density.metric == spreading.metric
        });
        let Some(melted) = melted else {
            return Paint::Awaited;
        };
        Paint::Heat(Heat {
            density: melted.density.clone(),
            radius: spreading.radius,
            intensity: spreading.intensity,
            ramp: Arc::new(heat(&map.legend.palette).colors(map.legend.reversed)),
            dots: spreading.dots,
        })
    }
}

impl LayerList {
    /// `field` : ce que compte chaque point d'une couche. `None` : un.
    pub fn set_heat_field(&mut self, id: u32, field: Option<String>) {
        let rank = self.rank(id);
        if let Some(map) = rank.and_then(|rank| self.layers[rank].heatmap.as_mut()) {
            // Un titre écrit ne dirait plus vrai.
            (map.field, map.legend.title) = (field, None);
        }
    }

    pub fn set_spreading(&mut self, id: u32, spreading: Spreading) {
        let rank = self.rank(id);
        if let Some(map) = rank.and_then(|rank| self.layers[rank].heatmap.as_mut()) {
            map.spreading = spreading.settled();
        }
    }
}

impl Columns {
    /// Ce que compte chaque entité d'une couche. `facts` : voir [`Self::shadings`].
    pub fn weighing(&self, map: &Heatmap, facts: Facts) -> Result<Weighing, &'static str> {
        let numbers = map.measure().map(|measure| self.numbers(facts, &measure));
        Ok(Weighing {
            attributes: Arc::downgrade(facts.attributes),
            data: Arc::downgrade(facts.data),
            crs: facts.crs,
            field: map.field.clone(),
            numbers: numbers.transpose()?.transpose(),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use gisele_io::{Rule, Value};

    use super::*;
    use crate::filters::tests::holding;
    use crate::history::History;
    use crate::joins::tests::settle;
    use crate::project::Project;

    const LAYER: u32 = 0;

    /// Des points éloignés les uns des autres, avec ces valeurs, écrites en JSON.
    fn points(values: &[&str]) -> LayerList {
        let written = values.iter().enumerate().map(|(rank, value)| {
            format!(
                r#"{{"type":"Feature","properties":{{"pop":{value}}},"geometry":{{"type":"Point","coordinates":[{rank},47]}}}}"#
            )
        });
        placed(holding(&written.collect::<Vec<_>>()))
    }

    fn placed(mut list: LayerList) -> LayerList {
        let layer = &mut list.layers[0];
        (layer.crs, layer.kind) = (4326, layer.data.kind());
        list
    }

    fn follow(columns: &Columns, list: &mut LayerList) -> usize {
        settle(columns, list, &mut Vec::new())
    }

    fn painted(list: &LayerList) -> Heat {
        match list.layers[0].paint() {
            Paint::Heat(heat) => heat,
            paint => panic!("une densité : {paint:?}"),
        }
    }

    /// Ce que compte chaque point, d'ouest en est. Le plus grand compte pour un.
    fn weights(list: &LayerList) -> Vec<f32> {
        let heat = painted(list);
        let mut spots = heat.density.levels[0].spots.clone();
        spots.sort_by_key(|spot| spot.at[0]);
        spots.iter().map(|spot| spot.weight).collect()
    }

    fn spreading(list: &LayerList) -> Spreading {
        list.layers[0].heatmap.as_ref().unwrap().spreading
    }

    #[test]
    fn each_point_counts_for_one_or_for_its_value() {
        let columns = Columns::default();
        let mut list = points(&["10", "40", "null", "-5", "0", "20"]);
        list.set_look(LAYER, Look::Heatmap);
        assert_eq!(list.layers[0].paint(), Paint::Awaited);
        follow(&columns, &mut list);
        assert_eq!(weights(&list), [1.0; 6]);

        // Sans valeur, négatifs ou nuls : ils ne comptent pas.
        list.set_heat_field(LAYER, Some("pop".into()));
        assert_eq!(list.layers[0].paint(), Paint::Awaited);
        follow(&columns, &mut list);
        assert_eq!(weights(&list), [0.25, 1.0, 0.5]);

        // Il ne reste que ce que garde un filtre.
        let rule = Rule::Values {
            values: vec![Value::Number(40.0)],
            exclude: true,
        };
        list.set_filter(LAYER, "pop", Some(rule));
        follow(&columns, &mut list);
        assert_eq!(weights(&list), [0.5, 1.0]);
        list.clear_filters(LAYER);
        list.set_heat_field(LAYER, None);
        follow(&columns, &mut list);
        assert_eq!(weights(&list), [1.0; 6]);
    }

    #[test]
    fn a_feature_shares_its_value_between_its_points() {
        let feature = |pop: u32, places: &str| {
            format!(
                r#"{{"type":"Feature","properties":{{"pop":{pop}}},"geometry":{{"type":"MultiPoint","coordinates":[{places}]}}}}"#
            )
        };
        let written = [feature(30, "[0,47],[1,47],[2,47]"), feature(20, "[3,47]")];
        let (columns, mut list) = (Columns::default(), placed(holding(&written)));
        list.set_look(LAYER, Look::Heatmap);
        follow(&columns, &mut list);
        assert_eq!(weights(&list), [1.0; 4], "chaque point compte pour un");
        list.set_heat_field(LAYER, Some("pop".into()));
        follow(&columns, &mut list);
        assert_eq!(weights(&list), [0.5, 0.5, 0.5, 1.0]);
    }

    #[test]
    fn sliders_and_palettes_recompute_nothing() {
        let (columns, mut list) = (Columns::default(), points(&["1", "2", "3"]));
        list.set_look(LAYER, Look::Heatmap);
        follow(&columns, &mut list);
        let before = painted(&list);
        assert_eq!(
            (before.radius, before.intensity, before.dots),
            (25.0, 1.0, false)
        );
        let start = Spreading {
            radius: 1e9,
            intensity: f32::NAN,
            dots: true,
            ..spreading(&list)
        };
        list.set_spreading(LAYER, start);
        list.set_palette(LAYER, Look::Heatmap, "crepuscule".into(), true);
        assert_eq!(follow(&columns, &mut list), 0);
        let after = painted(&list);
        assert!(Arc::ptr_eq(&before.density, &after.density));
        // Hors des bornes, un réglage revient dedans.
        assert_eq!(
            (after.radius, after.intensity, after.dots),
            (150.0, 1.0, true)
        );
        assert_eq!(after.ramp.len(), before.ramp.len());
        let last = after.ramp.last();
        assert_eq!(last, heat("crepuscule").colors(false).first());
        // Une palette de choroplèthe sert aussi, sauf si elle a deux teintes.
        assert_eq!(heat("lagune").id, "lagune");
        assert_eq!(
            [heat("terre-et-ardoise"), heat("?")].map(|ramp| &ramp.id),
            ["spectre"; 2]
        );

        // Des mètres : les taches changent de taille avec la latitude.
        let metric = Spreading {
            radius: 500.0,
            metric: true,
            ..spreading(&list)
        };
        list.set_spreading(LAYER, metric);
        assert_eq!(list.layers[0].paint(), Paint::Awaited);
        assert_eq!(follow(&columns, &mut list), 1);
        let after = painted(&list);
        assert!(after.density.metric && after.radius == 500.0);
    }

    #[test]
    fn a_lost_field_shows_plain_points() {
        let (columns, mut list) = (Columns::default(), points(&["1"]));
        list.set_look(LAYER, Look::Heatmap);
        list.set_heat_field(LAYER, Some("absent".into()));
        follow(&columns, &mut list);
        let layer = &mut list.layers[0];
        assert_eq!(layer.paint(), Paint::Plain);
        assert_eq!(layer.weighing.as_ref().unwrap().lost(), Some("absent"));
        // Une colonne retirée avec son tableau emporte la représentation qui s'en sert.
        layer.forget_fields(|field| field != "absent");
        assert!(layer.heatmap.is_none() && layer.look == Look::Simple);
        // Compter les points ne dépend d'aucune colonne.
        list.set_look(LAYER, Look::Heatmap);
        list.layers[0].forget_fields(|_| false);
        assert_eq!(list.layers[0].look, Look::Heatmap);
    }

    #[test]
    fn a_project_and_undo_keep_the_settings() {
        let (columns, mut list) = (Columns::default(), points(&["1", "2"]));
        let mut history = History::default();
        let now = Instant::now();
        history.record(&mut list, None, now, |list| {
            list.set_look(LAYER, Look::Heatmap);
        });
        history.record(&mut list, None, now, |list| {
            list.set_heat_field(LAYER, Some("pop".into()));
            let metric = Spreading {
                metric: true,
                radius: 800.0,
                intensity: 3.0,
                ..spreading(list)
            };
            list.set_spreading(LAYER, metric);
        });
        follow(&columns, &mut list);
        let chosen = list.layers[0].heatmap.clone();
        let text = serde_json::to_string(&Project::content(&list)).unwrap();
        let project: Project = serde_json::from_str(&text).unwrap();
        assert_eq!(Project::content(&list), project);

        let then = history.step(true, &list).unwrap();
        list.restore(then);
        follow(&columns, &mut list);
        assert_eq!(list.layers[0].look, Look::Heatmap);
        assert_eq!(weights(&list), [1.0; 2]);
        let then = history.step(false, &list).unwrap();
        list.restore(then);
        follow(&columns, &mut list);
        assert_eq!(list.layers[0].heatmap, chosen);
        assert_eq!(
            (painted(&list).radius, painted(&list).intensity),
            (800.0, 3.0)
        );
        assert_eq!(weights(&list), [0.5, 1.0]);
    }
}
