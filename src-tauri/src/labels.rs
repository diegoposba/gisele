//! Étiquettes : le texte d'un champ, à côté des points ou au milieu des polygones.
//!
//! Elles vont avec toutes les représentations. Lire le champ et placer les entités se fait à l'écart
//! du fil principal ; choisir celles qui se montrent suit la carte, voir `gisele_render::Namer`.

use std::sync::{Arc, Weak};

use gisele_core::center::{Seat, seats};
use gisele_core::crs::{Crs, Placer};
use gisele_core::labels::{Anchors, Choice, Face, LabelStyle};
use gisele_core::layer::VectorData;
use gisele_io::{Attributes, ColumnValues, Value};
use gisele_render::{LayerLabels, Shapes, Span, Symbols, Wording, families};
use serde::{Deserialize, Serialize, Serializer};

use crate::filters::{Columns, Facts, Kept, features, same_features};
use crate::layers::{LayerInfo, LayerList, LayerState, guard};
use crate::legend::Paint;
use crate::size::Veil;

/// Réglages gardés par la couche, même quand ses étiquettes sont cachées.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Labels {
    shown: bool,
    /// Champ dont vient le texte.
    pub field: String,
    /// Ce qui fait passer une étiquette avant une autre. `None` : la taille de l'entité.
    #[serde(default)]
    pub priority: Option<Priority>,
    #[serde(flatten)]
    pub style: LabelStyle,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Priority {
    pub field: String,
    /// Les plus petites valeurs d'abord.
    ascending: bool,
}

impl Labels {
    /// Ramène ses réglages dans leurs bornes.
    pub fn settled(self) -> Self {
        Self {
            style: self.style.settled(),
            ..self
        }
    }
}

/// Police que l'interface propose.
#[derive(Debug, Clone, Serialize)]
pub struct Font {
    name: &'static str,
    /// Livrée avec Gisèle.
    own: bool,
    /// Faite de symboles : son nom ne s'écrit pas avec elle.
    symbols: bool,
    /// Autre nom, pour que l'interface la retrouve : voir `FontFamily::usual`.
    usual: &'static str,
    faces: &'static [Face],
}

/// Les chercher prend un moment, la première fois.
pub fn fonts() -> Vec<Font> {
    let families = families().iter().map(|family| Font {
        name: &family.name,
        own: family.own,
        symbols: family.symbols,
        usual: &family.usual,
        faces: &family.faces,
    });
    families.collect()
}

/// Façon d'écrire ce qui n'est pas du texte, dans la langue de l'interface, qui la donne.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Words {
    /// Entre les unités et les décimales.
    decimal: String,
    yes: String,
    no: String,
}

impl Default for Words {
    fn default() -> Self {
        Self {
            decimal: ".".into(),
            yes: "true".into(),
            no: "false".into(),
        }
    }
}

impl Words {
    /// Comme dans la table : sans espace entre les milliers.
    fn write(&self, value: &Value) -> String {
        match value {
            Value::Text(text) => text.clone(),
            Value::Number(number) => number.to_string().replace('.', &self.decimal),
            Value::Boolean(true) => self.yes.clone(),
            Value::Boolean(false) => self.no.clone(),
            Value::Empty | Value::Binary { .. } => String::new(),
        }
    }
}

fn says(value: &Value) -> bool {
    match value {
        Value::Text(text) => !text.trim().is_empty(),
        Value::Number(_) | Value::Boolean(_) => true,
        Value::Empty | Value::Binary { .. } => false,
    }
}

/// Texte de chaque entité, et place de chacune dans le système de sa couche.
#[derive(Debug)]
pub struct Lettering {
    attributes: Weak<Attributes>,
    data: Weak<VectorData>,
    crs: u16,
    field: String,
    /// `None` : le champ n'existe pas, ou plus.
    texts: Option<(Arc<ColumnValues>, Wording)>,
    priority: Option<Priority>,
    /// Place de chaque entité d'après ce champ. `None` : il n'y en a pas, ou il n'existe plus.
    order: Option<Vec<u32>>,
    seats: Arc<Vec<Option<Seat>>>,
}

impl Serialize for Lettering {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Brief {
            found: bool,
            ordered: bool,
        }
        let brief = Brief {
            found: self.texts.is_some(),
            ordered: self.lost_priority().is_none(),
        };
        brief.serialize(serializer)
    }
}

impl Lettering {
    /// Champ qui n'existe pas, ou plus.
    pub fn lost(&self) -> Option<&str> {
        self.texts.is_none().then_some(&self.field)
    }

    /// Champ de priorité qui n'existe pas, ou plus.
    pub fn lost_priority(&self) -> Option<&str> {
        let priority = self.priority.as_ref().filter(|_| self.order.is_none());
        priority.map(|priority| &*priority.field)
    }

    /// Ses textes sont ceux de ce champ.
    fn reads(&self, labels: &Labels, facts: Facts) -> bool {
        self.attributes.as_ptr() == Arc::as_ptr(facts.attributes) && self.field == labels.field
    }

    fn places(&self, facts: Facts) -> bool {
        self.data.as_ptr() == Arc::as_ptr(facts.data) && self.crs == facts.crs
    }

    fn answers(&self, labels: &Labels, facts: Facts) -> bool {
        self.reads(labels, facts) && self.places(facts) && self.priority == labels.priority
    }
}

/// Lieux à nommer, une fois placés sur la carte.
#[derive(Debug)]
pub struct Anchored {
    lettering: Arc<Lettering>,
    /// Entités que gardaient ses filtres.
    kept: Option<Arc<Kept>>,
    /// Celles dont le cercle est caché.
    veil: Option<Veil>,
    anchors: Arc<Anchors>,
}

/// Ce que la carte doit savoir des étiquettes d'une couche.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Caption {
    #[default]
    None,
    Shown(LayerLabels),
    /// On les prépare : elle garde celles qu'elle a.
    Awaited,
}

impl LayerInfo {
    /// Étiquettes qu'elle montre.
    pub fn shown_labels(&self) -> Option<&Labels> {
        self.labels.as_ref().filter(|labels| labels.shown)
    }

    fn lettered(&self) -> Option<&Arc<Lettering>> {
        let (labels, lettering) = self.shown_labels().zip(self.lettering.as_ref())?;
        lettering.answers(labels, self.facts()).then_some(lettering)
    }

    /// Ses étiquettes attendent leur texte.
    pub fn is_unlettered(&self) -> bool {
        let ready = self.state == LayerState::Ready && self.is_drawn();
        ready && self.shown_labels().is_some() && self.lettered().is_none()
    }

    /// Prend ces textes s'ils sont encore d'actualité.
    pub fn lettered_by(&mut self, lettering: &Arc<Lettering>) {
        let labels = self.shown_labels();
        if labels.is_some_and(|labels| lettering.answers(labels, self.facts())) {
            self.lettering = Some(lettering.clone());
        }
    }

    fn is_anchored_by(&self, anchored: &Anchored) -> bool {
        self.lettered()
            .is_some_and(|own| Arc::ptr_eq(own, &anchored.lettering))
            && same_features(&anchored.kept, &self.shown)
            && anchored.veil == self.veil()
            && anchored.anchors.projection == self.index.projection
    }

    /// Ses étiquettes attendent de suivre leur champ, ses filtres ou la projection.
    pub fn is_unanchored(&self) -> bool {
        let ready = self.state == LayerState::Ready && self.is_drawn();
        let lettering = self.lettered().filter(|own| ready && own.lost().is_none());
        let anchored = self.anchored.as_ref();
        lettering.is_some() && !anchored.is_some_and(|own| self.is_anchored_by(own))
    }

    /// Place les entités à nommer. `None` : elle n'a pas d'étiquettes, ou leur champ manque.
    pub fn anchor(&self) -> Result<Option<Arc<Anchored>>, &'static str> {
        let Some(lettering) = self.lettered() else {
            return Ok(None);
        };
        let Some((values, _)) = &lettering.texts else {
            return Ok(None);
        };
        let crs = Crs::from_code(lettering.crs).ok_or("content")?;
        let placer = Placer::new(crs, self.index.projection);
        let veil = self.veil();
        let choice = Choice {
            kept: features(&self.shown),
            text: &|owner| {
                let owner = owner as usize;
                let hidden = veil.as_ref().is_some_and(|veil| veil.covers(owner));
                let named = !hidden && says(values.value(owner));
                named.then(|| values.code(owner) as u32)
            },
            order: &|owner| {
                let order = lettering.order.as_ref();
                order.map_or(0, |order| order[owner as usize])
            },
        };
        let (data, seats) = (&self.data, &lettering.seats);
        let anchors = guard(|| Ok(Anchors::new(data, seats, &choice, &placer)))?;
        Ok(Some(Arc::new(Anchored {
            lettering: lettering.clone(),
            kept: self.shown.clone(),
            veil,
            anchors: Arc::new(anchors),
        })))
    }

    /// Prend ces lieux s'ils sont encore d'actualité.
    pub fn anchored_by(&mut self, anchored: &Arc<Anchored>) {
        if self.is_anchored_by(anchored) {
            self.anchored = Some(anchored.clone());
        }
    }

    /// Ce que la carte doit en savoir. Ses filtres peuvent avoir changé : elle montre alors les
    /// étiquettes d'avant. `paint` : voir [`Self::paint`].
    pub fn caption(&self, paint: &Paint) -> Caption {
        let Some(labels) = self.shown_labels() else {
            return Caption::None;
        };
        let Some(lettering) = self.lettered() else {
            return Caption::Awaited;
        };
        let Some((_, wording)) = &lettering.texts else {
            return Caption::None;
        };
        let anchored = self.anchored.as_ref();
        let anchored = anchored.filter(|own| Arc::ptr_eq(&own.lettering, lettering));
        let Some((anchored, crs)) = anchored.zip(Crs::from_code(self.crs)) else {
            return Caption::Awaited;
        };
        let style = self.plain_style(paint);
        // Une densité ou des hexagones remplacent les points, sauf s'ils restent par-dessus.
        let replaced = match paint {
            Paint::Heat(heat) => !heat.shown,
            Paint::Hexagons(cells) => !cells.shown,
            _ => false,
        };
        let diameter = if replaced {
            0.0
        } else {
            style.point_size + 2.0 * style.ring_width
        };
        let (points, lines) = match self.symbol_shares(paint) {
            Some(shares) => shares,
            None => (Span::All(diameter), Span::All(style.line_width)),
        };
        Caption::Shown(LayerLabels {
            layer: self.id,
            style: labels.style.clone(),
            anchors: anchored.anchors.clone(),
            wording: wording.clone(),
            symbols: Symbols { points, lines },
            shapes: Shapes {
                data: self.data.clone(),
                crs,
            },
        })
    }
}

impl LayerList {
    pub fn set_labels(&mut self, id: u32, labels: Labels) {
        if let Some(rank) = self.rank(id) {
            self.layers[rank].labels = Some(labels.settled());
        }
    }

    /// Cache les étiquettes que l'on n'arrive pas à lire.
    pub fn hide_labels(&mut self) {
        for layer in self.layers.iter_mut().filter(|l| l.is_unlettered()) {
            if let Some(labels) = &mut layer.labels {
                labels.shown = false;
            }
        }
    }

    /// Les textes sont à écrire autrement.
    pub fn forget_lettering(&mut self) {
        for layer in &mut self.layers {
            (layer.lettering, layer.anchored) = (None, None);
        }
    }
}

impl Columns {
    /// Textes des étiquettes d'une couche. `None` : elle n'en montre pas.
    pub fn lettering(&self, layer: &LayerInfo) -> Result<Option<Lettering>, &'static str> {
        let Some(labels) = layer.shown_labels() else {
            return Ok(None);
        };
        let facts = layer.facts();
        // Changer la priorité ne change pas les textes.
        let before = layer
            .lettering
            .as_ref()
            .filter(|own| own.reads(labels, facts));
        let texts = match before {
            Some(before) => before.texts.clone(),
            None => {
                let values = self.get(facts.attributes, facts.data.features, &labels.field)?;
                let words = self.words.lock().unwrap().clone();
                values.map(|values| {
                    let own = values.clone();
                    let write = move |owner: u32| words.write(own.value(owner as usize));
                    (values, Wording(Arc::new(write)))
                })
            }
        };
        let order = match &labels.priority {
            Some(Priority { field, ascending }) => {
                let values = self.get(facts.attributes, facts.data.features, field)?;
                values.map(|values| values.places(!ascending))
            }
            None => None,
        };
        // Un autre champ ne déplace rien.
        let before = layer.lettering.as_ref().filter(|own| own.places(facts));
        let seats = match before {
            Some(before) => before.seats.clone(),
            None => {
                let crs = Crs::from_code(facts.crs).ok_or("content")?;
                Arc::new(guard(|| Ok(seats(facts.data, crs)))?)
            }
        };
        Ok(Some(Lettering {
            attributes: Arc::downgrade(facts.attributes),
            data: Arc::downgrade(facts.data),
            crs: facts.crs,
            field: labels.field.clone(),
            texts,
            priority: labels.priority.clone(),
            order,
            seats,
        }))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use gisele_core::labels::Side;
    use gisele_io::{Rule, Value};

    use super::*;
    use crate::filters::tests::holding;
    use crate::heat::Spreading;
    use crate::history::History;
    use crate::joins::tests::settle;
    use crate::legend::Look;
    use crate::project::Project;

    const LAYER: u32 = 0;

    /// Des points d'ouest en est, avec ce nom et ce nombre, écrits en JSON.
    fn points(values: &[(&str, &str)]) -> LayerList {
        let written = values.iter().enumerate().map(|(rank, (name, pop))| {
            format!(
                r#"{{"type":"Feature","properties":{{"nom":{name},"pop":{pop}}},"geometry":{{"type":"Point","coordinates":[{rank},47]}}}}"#
            )
        });
        let mut list = holding(&written.collect::<Vec<_>>());
        let layer = &mut list.layers[0];
        (layer.crs, layer.kind) = (4326, layer.data.kind());
        list
    }

    /// Tels que l'interface les envoie.
    fn labels(field: &str) -> Labels {
        let text = format!(
            r#"{{"shown":true,"field":"{field}","font":"Bricolage Grotesque","weight":500,"italic":false,"width":5,"size":13,"color":[51,32,26],"halo":[255,250,242],"haloWidth":1.5,"side":"free","fits":false}}"#
        );
        serde_json::from_str(&text).unwrap()
    }

    fn follow(columns: &Columns, list: &mut LayerList) -> usize {
        settle(columns, list, &mut Vec::new())
    }

    fn caption(list: &LayerList) -> Caption {
        let layer = &list.layers[0];
        layer.caption(&layer.paint())
    }

    fn shown(list: &LayerList) -> LayerLabels {
        match caption(list) {
            Caption::Shown(labels) => labels,
            other => panic!("des étiquettes : {other:?}"),
        }
    }

    /// Textes sur la carte, dans l'ordre où ils passent.
    fn texts(list: &LayerList) -> Vec<String> {
        let labels = shown(list);
        let owners = labels.anchors.list.iter().map(|anchor| anchor.owner);
        owners.map(|owner| (labels.wording.0)(owner)).collect()
    }

    #[test]
    fn a_field_gives_the_texts() {
        let columns = Columns::default();
        let values = [
            ("\"Apt\"", "1.5"),
            ("null", "2"),
            ("\" \"", "null"),
            ("\"Eu\"", "-4"),
        ];
        let mut list = points(&values);
        assert_eq!(caption(&list), Caption::None);
        list.set_labels(LAYER, labels("nom"));
        assert_eq!(caption(&list), Caption::Awaited);
        follow(&columns, &mut list);
        assert_eq!(texts(&list), ["Apt", "Eu"]);
        let seats = list.layers[0].lettering.as_ref().unwrap().seats.clone();

        // Les nombres s'écrivent dans la langue de l'interface.
        list.set_labels(LAYER, labels("pop"));
        *columns.words.lock().unwrap() = Arc::new(Words {
            decimal: ",".into(),
            ..Words::default()
        });
        follow(&columns, &mut list);
        assert_eq!(texts(&list), ["1,5", "2", "-4"]);
        let after = list.layers[0].lettering.as_ref().unwrap().seats.clone();
        assert!(Arc::ptr_eq(&seats, &after), "les places n'ont pas changé");

        // Changer l'aspect ne recalcule rien ; les cacher non plus.
        let mut hidden = labels("pop");
        hidden.style.size = 400.0;
        list.set_labels(LAYER, hidden.clone());
        assert_eq!(follow(&columns, &mut list), 0);
        assert_eq!(shown(&list).style.size, 72.0);
        hidden.shown = false;
        list.set_labels(LAYER, hidden);
        assert_eq!(caption(&list), Caption::None);
        list.set_labels(LAYER, labels("pop"));
        assert_eq!(follow(&columns, &mut list), 0);
    }

    #[test]
    fn what_the_map_hides_has_no_label() {
        let columns = Columns::default();
        let mut list = points(&[("\"A\"", "10"), ("\"B\"", "20"), ("\"C\"", "30")]);
        list.set_labels(LAYER, labels("nom"));
        follow(&columns, &mut list);
        let before = shown(&list);
        let rule = Rule::Values {
            values: vec![Value::Number(20.0)],
            exclude: true,
        };
        list.set_filter(LAYER, "pop", Some(rule));
        assert_eq!(shown(&list), before, "les anciennes, en attendant");
        follow(&columns, &mut list);
        assert_eq!(texts(&list), ["A", "C"]);
        list.clear_filters(LAYER);
        follow(&columns, &mut list);
        assert_eq!(texts(&list), ["A", "B", "C"]);

        // À côté du point, contour compris ; contre son lieu quand il ne se voit plus.
        assert_eq!(shown(&list).symbols.points, Span::All(12.0));
        list.set_look(LAYER, Look::Heatmap);
        follow(&columns, &mut list);
        assert_eq!(shown(&list).symbols.points, Span::All(0.0));
        let mut spreading = Spreading::default();
        spreading.show();
        list.set_spreading(LAYER, spreading);
        assert_eq!(shown(&list).symbols.points, Span::All(12.0));
    }

    #[test]
    fn a_field_decides_who_goes_first() {
        let columns = Columns::default();
        let values = [
            ("\"A\"", "2"),
            ("\"B\"", "null"),
            ("\"C\"", "10"),
            ("\"D\"", "2"),
        ];
        let mut list = points(&values);
        list.set_labels(LAYER, labels("nom"));
        follow(&columns, &mut list);
        // Des points : l'ordre du fichier.
        assert_eq!(texts(&list), ["A", "B", "C", "D"]);
        let wording = shown(&list).wording;
        let mut first = |field: &str, ascending: bool| {
            let mut labels = labels("nom");
            labels.priority = Some(Priority {
                field: field.into(),
                ascending,
            });
            list.set_labels(LAYER, labels);
            assert!(follow(&columns, &mut list) > 0);
            (texts(&list), shown(&list).wording == wording)
        };
        // Sans valeur, on passe toujours en dernier. Les textes restent les mêmes.
        let order = |names: [&str; 4]| (names.map(String::from).to_vec(), true);
        assert_eq!(first("pop", false), order(["C", "A", "D", "B"]));
        assert_eq!(first("pop", true), order(["A", "D", "C", "B"]));
        assert_eq!(first("nom", false), order(["D", "C", "B", "A"]));
        // Un champ perdu : l'ordre habituel.
        assert_eq!(first("absent", false), order(["A", "B", "C", "D"]));
        let lettering = list.layers[0].lettering.as_ref().unwrap();
        assert_eq!(
            (lettering.lost(), lettering.lost_priority()),
            (None, Some("absent"))
        );
        let brief = serde_json::to_string(&lettering).unwrap();
        assert_eq!(brief, r#"{"found":true,"ordered":false}"#);
        list.layers[0].forget_fields(|field| field != "absent");
        let labels = list.layers[0].labels.as_ref().unwrap();
        assert_eq!((&*labels.field, &labels.priority), ("nom", &None));
    }

    #[test]
    fn a_project_from_the_first_version_still_opens() {
        // Sans les réglages des lignes, la priorité ni les zooms.
        let labels = labels("nom");
        assert_eq!(labels.priority, None);
        let style = &labels.style;
        assert!(style.curved && !style.repeated);
        assert_eq!((style.line_side, style.zooms), (Side::Over, [0.0, 20.0]));
    }

    #[test]
    fn a_lost_field_has_no_label() {
        let (columns, mut list) = (Columns::default(), points(&[("\"A\"", "1")]));
        list.set_labels(LAYER, labels("absent"));
        follow(&columns, &mut list);
        assert_eq!(caption(&list), Caption::None);
        let lettering = list.layers[0].lettering.as_ref().unwrap();
        assert_eq!(lettering.lost(), Some("absent"));
        // Une colonne retirée avec son tableau emporte les étiquettes qui s'en servent.
        list.layers[0].forget_fields(|field| field != "absent");
        assert_eq!(list.layers[0].labels, None);
    }

    #[test]
    fn a_project_and_undo_keep_the_labels() {
        let (columns, mut list) = (Columns::default(), points(&[("\"A\"", "1")]));
        let mut history = History::default();
        let now = Instant::now();
        for field in ["nom", "pop"] {
            history.record(&mut list, None, now, |list| {
                list.set_labels(LAYER, labels(field));
            });
        }
        follow(&columns, &mut list);
        let text = serde_json::to_string(&Project::content(&list)).unwrap();
        let project: Project = serde_json::from_str(&text).unwrap();
        assert_eq!(Project::content(&list), project);

        let then = history.step(true, &list).unwrap();
        list.restore(then);
        follow(&columns, &mut list);
        assert_eq!(texts(&list), ["A"]);
        let then = history.step(false, &list).unwrap();
        list.restore(then);
        follow(&columns, &mut list);
        assert_eq!(texts(&list), ["1"]);
    }
}
