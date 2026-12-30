//! Taille d'après un nombre : un cercle par point ou par polygone, et des lignes plus ou moins
//! épaisses. C'est la surface d'un cercle qui suit le nombre, ou l'épaisseur d'un trait.
//!
//! La plus grande taille est celle du plus grand nombre de la couche, sans son signe : un filtre n'y
//! change rien, et deux cartes filtrées restent comparables. Les cercles se rangent du plus grand au
//! plus petit à l'écart du fil principal.

use std::ops::RangeInclusive;
use std::sync::{Arc, Weak};

use gisele_core::center::centers;
use gisele_core::circles::{Circles, Share};
use gisele_core::classes::Spread;
use gisele_core::crs::{Crs, Placer};
use gisele_core::layer::{Position, VectorData};
use gisele_core::projection::Projection;
use gisele_core::style::LayerStyle;
use gisele_io::Attributes;
use gisele_render::{Classes, Sizes};
use serde::{Deserialize, Serialize, Serializer};

use crate::choropleth::{Measure, Numbers};
use crate::filters::{Columns, Facts, Kept, features};
use crate::layers::{LayerInfo, LayerList, LayerState, guard};
use crate::legend::{Entry, Legend, Look, Paint};

/// Bornes des réglages, en pixels. Les mêmes que dans `ui/src/size.ts`.
const LARGEST: RangeInclusive<f32> = 10.0..=150.0;
const WIDEST: RangeInclusive<f32> = 1.0..=40.0;
const RING_WIDTH: RangeInclusive<f32> = 0.0..=5.0;
const OUTLINE_WIDTH: RangeInclusive<f32> = 0.0..=10.0;

/// Diamètre d'un cercle et épaisseur d'une ligne sans valeur, en pixels : ils ne disent rien.
const EMPTY: [f32; 2] = [6.0, 1.0];
/// Rang d'une entité sans valeur, après les nombres positifs et les négatifs.
const WITHOUT: usize = 2;

/// Couleurs des nombres négatifs : la première qui se distingue de celle de la couche.
const BELOW: [[u8; 3]; 2] = [[0x35, 0x76, 0x85], [0x94, 0x42, 0x2d]];

/// Réglages communs à toute la couche.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scale {
    /// Diamètre du plus grand cercle, contour compris.
    largest: f32,
    /// Épaisseur du trait le plus large.
    widest: f32,
    /// Opacité des cercles, en pour cent.
    opacity: u8,
    /// Épaisseur de leur contour.
    ring_width: f32,
}

/// Polygones sous les cercles. Ils se cachent au départ.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ground {
    shown: bool,
    color: [u8; 3],
    /// En pour cent.
    opacity: u8,
    outline: [u8; 3],
    outline_width: f32,
}

impl Default for Scale {
    fn default() -> Self {
        Self {
            largest: 60.0,
            widest: 12.0,
            opacity: 75,
            ring_width: 1.0,
        }
    }
}

impl Default for Ground {
    fn default() -> Self {
        Self {
            shown: false,
            color: [0xf4, 0xef, 0xe4],
            opacity: 85,
            outline: [0xb9, 0xb0, 0xa0],
            outline_width: 0.5,
        }
    }
}

fn within(value: f32, range: RangeInclusive<f32>) -> f32 {
    value.clamp(*range.start(), *range.end())
}

impl Scale {
    fn settled(self) -> Self {
        Self {
            largest: within(self.largest, LARGEST),
            widest: within(self.widest, WIDEST),
            opacity: self.opacity.min(100),
            ring_width: within(self.ring_width, RING_WIDTH),
        }
    }
}

impl Ground {
    fn settled(self) -> Self {
        Self {
            opacity: self.opacity.min(100),
            outline_width: within(self.outline_width, OUTLINE_WIDTH),
            ..self
        }
    }
}

/// Réglages gardés par la couche, même quand elle est représentée autrement.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Size {
    #[serde(flatten)]
    pub measure: Measure,
    scale: Scale,
    ground: Ground,
    /// Aspect des nombres positifs, puis des négatifs.
    items: [Entry; 2],
    #[serde(flatten)]
    pub legend: Legend,
}

/// Ce que l'interface en sait.
pub fn brief<S: Serializer>(size: &Option<Size>, serializer: S) -> Result<S::Ok, S::Error> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Brief<'a> {
        #[serde(flatten)]
        measure: &'a Measure,
        title: Option<&'a str>,
        scale: Scale,
        ground: Ground,
        items: &'a [Entry],
        palette: &'a str,
        reversed: bool,
        empty: &'a Entry,
        same_outline: bool,
        outline: [u8; 3],
    }
    let brief = size.as_ref().map(|size| Brief {
        measure: &size.measure,
        title: size.legend.title.as_deref(),
        scale: size.scale,
        ground: size.ground,
        items: &size.items,
        palette: &size.legend.palette,
        reversed: size.legend.reversed,
        empty: &size.legend.empty,
        same_outline: size.legend.same_outline,
        outline: size.legend.outline,
    });
    brief.serialize(serializer)
}

impl Size {
    /// Première taille d'une couche. Un contour clair sépare les cercles qui se chevauchent.
    fn new(measure: Measure, layer: &LayerInfo) -> Self {
        let own = layer.style.color;
        let apart = |color: &&[u8; 3]| {
            let gaps = color.iter().zip(own).map(|(a, b)| a.abs_diff(b));
            gaps.max() > Some(40)
        };
        let below = BELOW.iter().find(apart).unwrap_or(&BELOW[1]);
        Self {
            measure,
            scale: Scale::default(),
            ground: Ground::default(),
            items: [own, *below].map(Entry::new),
            legend: Legend {
                same_outline: true,
                outline: layer.style.ring,
                ..Legend::new("", layer.kind, &layer.style)
            },
        }
    }

    /// Celle d'un autre nombre : les noms écrits ne diraient plus vrai.
    fn renewed(&self, measure: Measure) -> Self {
        let mut items = self.items.clone();
        for entry in &mut items {
            (entry.name, entry.hidden) = (None, false);
        }
        Self {
            measure,
            items,
            legend: self.legend.renewed(),
            ..self.clone()
        }
    }

    /// Écarte ce qui n'a pas de sens, dans un projet retouché.
    pub fn settled(self) -> Self {
        Self {
            scale: self.scale.settled(),
            ground: self.ground.settled(),
            items: self.items.map(Entry::settled),
            legend: self.legend.settled(),
            ..self
        }
    }

    /// Ligne de la légende. `rank` : 0 pour les nombres positifs, 1 pour les négatifs. `None` :
    /// « Sans valeur ».
    pub fn entry(&mut self, rank: Option<u32>) -> Option<&mut Entry> {
        match rank {
            Some(rank) => self.items.get_mut(rank as usize),
            None => Some(&mut self.legend.empty),
        }
    }

    fn entries(&self) -> [&Entry; 3] {
        let [above, below] = &self.items;
        [above, below, &self.legend.empty]
    }

    fn hidden(&self) -> [bool; 3] {
        self.entries().map(|entry| entry.hidden)
    }

    /// Aspect de ce qui n'est pas un cercle ou une ligne.
    fn style(&self, own: &LayerStyle) -> LayerStyle {
        let ground = self.ground;
        LayerStyle {
            color: ground.color,
            fill_opacity: if ground.shown { ground.opacity } else { 0 },
            outline: ground.outline,
            outline_matched: false,
            outline_width: if ground.shown {
                ground.outline_width
            } else {
                0.0
            },
            ring_width: self.scale.ring_width,
            ..*own
        }
    }
}

/// Taille de chaque entité.
#[derive(Debug)]
pub struct Sizing {
    /// D'où elle vient.
    attributes: Weak<Attributes>,
    data: Weak<VectorData>,
    crs: u16,
    /// Ce qu'on lui demandait.
    measure: Measure,
    hidden: [bool; 3],
    /// Ou le champ qui n'existe pas, ou plus.
    numbers: Result<Arc<Numbers>, String>,
    /// Tous sont entiers.
    whole: bool,
    centers: Arc<Vec<Option<Position>>>,
    circles: Vec<Share>,
    widths: Arc<Vec<Share>>,
    /// Rang de sa ligne dans la légende.
    of: Arc<Vec<u32>>,
}

/// De quoi régler les tailles et dessiner la légende.
impl Serialize for Sizing {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Brief {
            found: bool,
            empty: bool,
            whole: bool,
            range: Option<[f64; 2]>,
        }
        let numbers = self.numbers.as_ref().ok();
        Brief {
            found: numbers.is_some(),
            empty: numbers.is_some_and(|n| n.spread.count() < n.values.len()),
            whole: self.whole,
            range: numbers.and_then(|numbers| numbers.spread.range()),
        }
        .serialize(serializer)
    }
}

/// Plus grand nombre, sans son signe.
fn most(spread: &Spread) -> f64 {
    let range = spread.range();
    range.map_or(0.0, |[min, max]| min.abs().max(max.abs()))
}

impl Sizing {
    /// `before` : un calcul précédent, dont les centres peuvent resservir.
    fn new(
        size: &Size,
        facts: Facts,
        numbers: Result<Arc<Numbers>, String>,
        before: Option<&Self>,
    ) -> Result<Self, &'static str> {
        let (data, hidden) = (facts.data, size.hidden());
        let values = numbers.as_ref().map_or(&[][..], |n| &n.values[..]);
        let most = numbers.as_ref().map_or(0.0, |n| most(&n.spread));
        let rank = |value: &f64| match value {
            value if value.is_nan() => WITHOUT,
            value => usize::from(*value < 0.0),
        };
        // Part de la plus grande taille, ou des pixels si l'entité n'a pas de valeur.
        let shares = |[empty, power]: [f32; 2]| {
            let share = move |value: &f64| match rank(value) {
                rank if hidden[rank] => 0.0,
                WITHOUT => -empty,
                _ if most > 0.0 => (value.abs() / most).powf(f64::from(power)) as f32,
                _ => 0.0,
            };
            values.iter().map(share).collect()
        };
        let round = !(data.points.is_empty() && data.polygons.is_empty());
        let known = before.filter(|known| {
            known.data.as_ptr() == Arc::as_ptr(data) && known.crs == facts.crs && round
        });
        Ok(Self {
            attributes: Arc::downgrade(facts.attributes),
            data: Arc::downgrade(data),
            crs: facts.crs,
            measure: size.measure.clone(),
            hidden,
            whole: values.iter().all(|v| v.is_nan() || v.fract() == 0.0),
            centers: match known {
                Some(known) => known.centers.clone(),
                None if round && !values.is_empty() => {
                    let crs = Crs::from_code(facts.crs).ok_or("content")?;
                    Arc::new(guard(|| Ok(centers(data, crs)))?)
                }
                None => Arc::default(),
            },
            circles: if round {
                shares([EMPTY[0], 0.5])
            } else {
                Vec::new()
            },
            widths: if data.lines.is_empty() {
                Arc::default()
            } else {
                Arc::new(shares([EMPTY[1], 1.0]))
            },
            of: Arc::new(values.iter().map(|value| rank(value) as u32).collect()),
            numbers,
        })
    }

    /// Champ qui n'existe pas, ou plus.
    pub fn lost(&self) -> Option<&str> {
        self.numbers.as_ref().err().map(String::as_str)
    }

    fn answers(&self, size: &Size, facts: Facts) -> bool {
        self.attributes.as_ptr() == Arc::as_ptr(facts.attributes)
            && self.data.as_ptr() == Arc::as_ptr(facts.data)
            && self.crs == facts.crs
            && self.measure == size.measure
            && self.hidden == size.hidden()
    }
}

/// Cercles d'une couche, placés sur la carte.
#[derive(Debug)]
pub struct Arranged {
    sizing: Arc<Sizing>,
    /// Entités que gardaient ses filtres.
    kept: Option<Arc<Kept>>,
    circles: Arc<Circles>,
}

impl Arranged {
    pub fn new(
        sizing: &Arc<Sizing>,
        kept: &Option<Arc<Kept>>,
        map: Projection,
    ) -> Result<Arc<Self>, &'static str> {
        let crs = Crs::from_code(sizing.crs).ok_or("content")?;
        let circles = guard(|| {
            Ok(Circles::new(
                &sizing.centers,
                &sizing.circles,
                features(kept),
                &Placer::new(crs, map),
            ))
        })?;
        Ok(Arc::new(Self {
            sizing: sizing.clone(),
            kept: kept.clone(),
            circles: Arc::new(circles),
        }))
    }

    /// Ce sont ceux de ces tailles, de ces entités et de cette projection.
    pub fn answers(&self, sizing: &Arc<Sizing>, kept: &Option<Arc<Kept>>, map: Projection) -> bool {
        let same = match (&self.kept, kept) {
            (Some(own), Some(kept)) => Arc::ptr_eq(own, kept) || own.features == kept.features,
            (own, kept) => own.is_none() && kept.is_none(),
        };
        same && Arc::ptr_eq(&self.sizing, sizing) && self.circles.projection == map
    }
}

/// Diamètre du cercle et épaisseur des lignes d'une entité.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Own {
    pub circle: Share,
    pub line: Share,
}

impl LayerInfo {
    /// Taille qu'elle montre, si elle est représentée ainsi.
    pub fn shown_size(&self) -> Option<&Size> {
        let shown = self.size.as_ref();
        shown.filter(|_| self.look == Look::Size)
    }

    /// Ses tailles sont celles de ses réglages, d'après ses attributs actuels.
    pub fn is_sized(&self) -> bool {
        let shown = self.shown_size().zip(self.sizing.as_ref());
        shown.is_some_and(|(size, sizing)| sizing.answers(size, self.facts()))
    }

    /// Prend ces tailles si elles sont encore d'actualité.
    pub fn sized_by(&mut self, sizing: &Arc<Sizing>) {
        let size = self.shown_size();
        if size.is_some_and(|size| sizing.answers(size, self.facts())) {
            self.sizing = Some(sizing.clone());
        }
    }

    /// Prend ces cercles s'ils sont encore d'actualité.
    pub fn arranged_by(&mut self, arranged: &Arc<Arranged>) {
        let own = self.sizing.as_ref();
        if own.is_some_and(|own| arranged.answers(own, &self.shown, self.index.projection)) {
            self.arranged = Some(arranged.clone());
        }
    }

    /// Ses cercles attendent de suivre ses tailles, ses filtres ou la projection.
    pub fn is_unarranged(&self) -> bool {
        let right = |sizing: &Arc<Sizing>| {
            let arranged = self.arranged.as_ref();
            arranged.is_some_and(|d| d.answers(sizing, &self.shown, self.index.projection))
        };
        let ready = self.state == LayerState::Ready && self.is_drawn() && self.is_sized();
        let sizing = self.sizing.as_ref().filter(|s| s.lost().is_none());
        ready && sizing.is_some_and(|sizing| !right(sizing))
    }

    /// Ce que la carte doit en savoir. Ses filtres peuvent avoir changé : elle montre alors les
    /// cercles d'avant.
    pub fn sized(&self) -> Paint {
        let Some((size, sizing)) = (self.shown_size())
            .zip(self.sizing.as_ref())
            .filter(|_| self.is_sized())
        else {
            return Paint::Awaited;
        };
        if sizing.lost().is_some() {
            return Paint::Plain;
        }
        let arranged = self.arranged.as_ref();
        let Some(arranged) = arranged.filter(|d| Arc::ptr_eq(&d.sizing, sizing)) else {
            return Paint::Awaited;
        };
        let tints = size.entries().map(|entry| size.legend.tint(entry));
        Paint::Sized(
            Classes {
                of: sizing.of.clone(),
                tints: Arc::new(tints.to_vec()),
            },
            Sizes {
                circles: arranged.circles.clone(),
                widths: sizing.widths.clone(),
                largest: size.scale.largest,
                widest: size.scale.widest,
                opacity: size.scale.opacity,
            },
        )
    }

    /// Aspect de ce qui n'a pas sa propre taille ou sa propre couleur.
    pub fn plain_style(&self, paint: &Paint) -> LayerStyle {
        match (paint, self.shown_size()) {
            (Paint::Sized(..), Some(size)) => size.style(&self.style),
            _ => self.style,
        }
    }

    /// Ses polygones se voient.
    pub fn shows_ground(&self) -> bool {
        self.shown_size().is_none_or(|size| size.ground.shown)
    }

    /// Taille d'une entité, et où est son cercle. `None` : elles n'ont pas chacune la leur.
    pub fn own_size(&self, feature: usize) -> Option<(Own, Option<Position>)> {
        let Paint::Sized(..) = self.paint() else {
            return None;
        };
        let sizing = self.sizing.as_ref()?;
        let share = |list: &[Share]| list.get(feature).copied().unwrap_or_default();
        let own = Own {
            circle: share(&sizing.circles),
            line: share(&sizing.widths),
        };
        Some((own, sizing.centers.get(feature).copied().flatten()))
    }
}

impl LayerList {
    pub fn set_scale(&mut self, id: u32, scale: Scale, ground: Ground) {
        let rank = self.rank(id);
        if let Some(size) = rank.and_then(|rank| self.layers[rank].size.as_mut()) {
            (size.scale, size.ground) = (scale.settled(), ground.settled());
        }
    }
}

impl Columns {
    /// Taille des entités d'une couche. `facts` : voir [`Self::shading`].
    pub fn sizing(
        &self,
        layer: &LayerInfo,
        size: &Size,
        facts: Facts,
    ) -> Result<Sizing, &'static str> {
        let numbers = self.numbers(facts, &size.measure)?;
        Sizing::new(size, facts, numbers, layer.sizing.as_deref())
    }

    /// Taille d'après un autre nombre. Le reste ne change pas.
    pub fn sized(
        &self,
        layer: &LayerInfo,
        measure: Measure,
    ) -> Result<(Size, Sizing), &'static str> {
        let size = match &layer.size {
            Some(before) => before.renewed(measure),
            None => Size::new(measure, layer),
        };
        let sizing = self.sizing(layer, &size, layer.facts())?;
        match sizing.lost() {
            Some(_) => Err("content"),
            None => Ok((size, sizing)),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use gisele_core::layer::GeometryKind;
    use gisele_io::{Rule, Value};

    use super::*;
    use crate::filters::tests::{holding, towns};
    use crate::history::History;
    use crate::joins::tests::settle;
    use crate::project::Project;

    const LAYER: u32 = 0;

    fn by(field: &str) -> Measure {
        Measure {
            field: field.into(),
            divisor: None,
        }
    }

    /// Des points qui ont ces valeurs, écrites en JSON.
    fn points(values: &[&str]) -> LayerList {
        let written = values.iter().map(|value| {
            format!(
                r#"{{"type":"Feature","properties":{{"solde":{value}}},"geometry":{{"type":"Point","coordinates":[2.0,47.0]}}}}"#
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

    /// Représente la première couche d'après un nombre, comme le fait l'interface.
    fn size(columns: &Columns, list: &mut LayerList, field: &str) {
        let layer = &mut list.layers[0];
        let (size, sizing) = columns.sized(layer, by(field)).unwrap();
        (layer.look, layer.size) = (Look::Size, Some(size));
        layer.sized_by(&Arc::new(sizing));
        assert!(layer.is_sized());
        follow(columns, list);
    }

    fn known(list: &LayerList) -> &Size {
        list.layers[0].size.as_ref().unwrap()
    }

    fn painted(list: &LayerList) -> (Classes, Sizes) {
        match list.layers[0].paint() {
            Paint::Sized(classes, sizes) => (classes, sizes),
            paint => panic!("chaque entité a sa taille : {paint:?}"),
        }
    }

    /// Rang et taille des cercles, du premier dessiné au dernier.
    fn circles(list: &LayerList) -> Vec<(u32, Share)> {
        let (_, sizes) = painted(list);
        let circles = sizes.circles.list.iter();
        circles.map(|circle| (circle.owner, circle.share)).collect()
    }

    fn close(a: &[(u32, Share)], b: &[(u32, f64)]) {
        assert_eq!(a.len(), b.len(), "{a:?}");
        for ((rank, share), (other, expected)) in a.iter().zip(b) {
            assert_eq!(rank, other, "{a:?}");
            assert!((f64::from(*share) - expected).abs() < 1e-6, "{a:?}");
        }
    }

    #[test]
    fn the_surface_of_a_circle_follows_its_value() {
        let (columns, mut list) = (Columns::default(), placed(towns()));
        size(&columns, &mut list, "surface");
        let part = |value: f64| (value / 500.0).sqrt();
        let expected = [
            (0, 1.0),
            (4, part(90.0)),
            (1, part(20.0)),
            (3, part(7.0)),
            // Sans valeur : quelques pixels, par-dessus les autres.
            (2, -6.0),
        ];
        close(&circles(&list), &expected);
        assert_eq!(*painted(&list).0.of, [0, 0, 2, 0, 0]);
        assert_eq!(follow(&columns, &mut list), 0, "rien n'attend");

        // Un filtre retire des cercles, sans agrandir les autres.
        let rule = Rule::Values {
            values: vec![Value::Text("Bourges".into())],
            exclude: true,
        };
        list.set_filter(LAYER, "commune", Some(rule));
        close(&circles(&list), &expected);
        follow(&columns, &mut list);
        close(&circles(&list), &[expected[2], expected[3]]);
        list.clear_filters(LAYER);
        follow(&columns, &mut list);

        // La carte montre les mêmes cercles, en plus grand.
        let before = painted(&list).1;
        let scale = Scale {
            largest: 1000.0,
            ..known(&list).scale
        };
        list.set_scale(LAYER, scale, Ground::default());
        assert_eq!(follow(&columns, &mut list), 0);
        let after = painted(&list).1;
        assert!(Arc::ptr_eq(&before.circles, &after.circles));
        assert_eq!((before.largest, after.largest), (60.0, 150.0));
    }

    #[test]
    fn negative_values_grow_the_other_way() {
        let (columns, mut list) = (
            Columns::default(),
            points(&["25", "-100", "0", "null", "-1"]),
        );
        size(&columns, &mut list, "solde");
        let expected = [(1, 1.0), (0, 0.5), (4, 0.1), (3, -6.0)];
        close(&circles(&list), &expected);
        let (classes, _) = painted(&list);
        assert_eq!(*classes.of, [0, 1, 0, 2, 1]);
        let fills: Vec<_> = classes.tints.iter().map(|tint| tint.fill).collect();
        assert_eq!(fills.len(), 3);
        assert!(fills[0] == list.layers[0].style.color && fills[0] != fills[1]);
        // Un contour clair pour tous, qui sépare les cercles.
        let ring = list.layers[0].style.ring;
        assert!(classes.tints.iter().all(|tint| tint.outline == ring));
    }

    /// Une ligne cachée de la légende ne montre plus ses cercles. La table garde ses entités.
    #[test]
    fn a_hidden_line_loses_its_circles() {
        let (columns, mut list) = (Columns::default(), points(&["25", "-100", "null"]));
        size(&columns, &mut list, "solde");
        let hide = |list: &mut LayerList, rank: Option<u32>| {
            let size = list.layers[0].size.as_mut().unwrap();
            let entry = size.entry(rank).unwrap().clone();
            let hidden = !entry.hidden;
            list.set_entry(LAYER, rank, Entry { hidden, ..entry });
        };
        hide(&mut list, Some(1));
        assert_eq!(list.layers[0].paint(), Paint::Awaited);
        follow(&columns, &mut list);
        close(&circles(&list), &[(0, 0.5), (2, -6.0)]);
        assert!(list.layers[0].kept.is_none() && list.layers[0].shown.is_none());
        hide(&mut list, None);
        follow(&columns, &mut list);
        close(&circles(&list), &[(0, 0.5)]);
        hide(&mut list, Some(1));
        follow(&columns, &mut list);
        close(&circles(&list), &[(1, 1.0), (0, 0.5)]);

        // Changer une couleur ne recalcule rien.
        let before = painted(&list);
        list.set_entry(LAYER, Some(0), Entry::new([1, 2, 3]));
        assert_eq!(follow(&columns, &mut list), 0);
        let after = painted(&list);
        assert_eq!(after.0.tints[0].fill, [1, 2, 3]);
        assert!(Arc::ptr_eq(&before.0.of, &after.0.of) && before.1 == after.1);
    }

    #[test]
    fn lines_grow_wider_with_their_value() {
        let (columns, mut list) = (Columns::default(), {
            let lines = ["8", "-2", "null", "0"].map(|value| {
                format!(
                    r#"{{"type":"Feature","properties":{{"trafic":{value}}},"geometry":{{"type":"LineString","coordinates":[[2.0,47.0],[3.0,47.0]]}}}}"#
                )
            });
            placed(holding(&lines))
        });
        size(&columns, &mut list, "trafic");
        let (_, sizes) = painted(&list);
        assert_eq!(*sizes.widths, [1.0, 0.25, -1.0, 0.0]);
        assert!(sizes.circles.list.is_empty());
        let own = |rank| list.layers[0].own_size(rank).unwrap();
        assert_eq!(
            own(1).0,
            Own {
                circle: 0.0,
                line: 0.25
            }
        );
        assert_eq!(own(1).1, None);
    }

    /// Les polygones ne se voient que si on les demande.
    #[test]
    fn polygons_stay_hidden_under_their_circles() {
        let square = r#"{"type":"Feature","properties":{"pop":4},"geometry":{"type":"Polygon","coordinates":[[[2,47],[3,47],[3,48],[2,48],[2,47]]]}}"#;
        let (columns, mut list) = (Columns::default(), placed(holding(&[square.to_owned()])));
        let own = list.layers[0].style;
        assert_eq!(list.placed()[0].style, own);
        size(&columns, &mut list, "pop");
        let center = list.layers[0].own_size(0).unwrap().1.unwrap();
        assert!((center[0] - 2.5).abs() < 1e-9 && (center[1] - 47.5).abs() < 1e-9);
        let style = list.placed()[0].style;
        assert_eq!((style.fill_opacity, style.outline_width), (0, 0.0));
        assert!(!list.layers[0].shows_ground());
        let ground = Ground {
            shown: true,
            ..Ground::default()
        };
        list.set_scale(LAYER, Scale::default(), ground);
        let style = list.placed()[0].style;
        assert_eq!((style.fill_opacity, style.color), (85, ground.color));
        assert!(list.layers[0].shows_ground());
        // Son aspect simple n'a pas changé.
        list.set_look(LAYER, Look::Simple);
        assert_eq!(list.placed()[0].style, own);
    }

    #[test]
    fn another_number_keeps_the_look_of_the_circles() {
        let written = (1..4).map(|i| {
            format!(
                r#"{{"type":"Feature","properties":{{"a":{i},"b":{}}},"geometry":{{"type":"Point","coordinates":[2.0,47.0]}}}}"#,
                10 - i
            )
        });
        let (columns, mut list) = (
            Columns::default(),
            placed(holding(&written.collect::<Vec<_>>())),
        );
        size(&columns, &mut list, "a");
        assert_eq!(circles(&list)[0], (2, 1.0));
        let scale = Scale {
            largest: 90.0,
            ..Scale::default()
        };
        list.set_scale(LAYER, scale, Ground::default());
        list.set_legend_title(LAYER, Some("Habitants".into()));
        let named = Entry {
            name: Some("Hausses".into()),
            ..Entry::new([9; 3])
        };
        list.set_entry(LAYER, Some(0), named);
        size(&columns, &mut list, "b");
        assert_eq!(circles(&list)[0], (0, 1.0));
        let size = known(&list);
        assert_eq!((size.scale, size.legend.title.as_ref()), (scale, None));
        assert_eq!(size.items[0], Entry::new([9; 3]));
        assert_eq!(
            columns.sized(&list.layers[0], by("absent")).unwrap_err(),
            "content"
        );
    }

    #[test]
    fn a_project_and_undo_keep_the_sizes() {
        let (columns, mut list) = (Columns::default(), placed(towns()));
        let mut history = History::default();
        let before = Project::content(&list);
        history.record(&mut list, None, Instant::now(), |list| {
            size(&columns, list, "surface");
        });
        let shown = circles(&list);
        let saved = Project::content(&list);
        let text = serde_json::to_string(&saved).unwrap();
        assert!(text.contains(r#""look":"size""#) && !text.contains("palette"));
        assert_eq!(serde_json::from_str::<Project>(&text).unwrap(), saved);

        let then = history.step(true, &list).unwrap();
        list.restore(then);
        assert_eq!(Project::content(&list), before);
        assert_eq!(list.layers[0].paint(), Paint::Plain);
        let then = history.step(false, &list).unwrap();
        list.restore(then);
        follow(&columns, &mut list);
        assert_eq!(Project::content(&list), saved);
        assert_eq!(circles(&list), shown);
    }

    /// Le champ a disparu du fichier : la couche reprend son aspect simple, sans perdre ses réglages.
    #[test]
    fn a_missing_field_leaves_the_plain_look() {
        let (columns, mut list) = (Columns::default(), placed(towns()));
        size(&columns, &mut list, "surface");
        list.layers[0].size.as_mut().unwrap().measure = by("absent");
        let mut lost = Vec::new();
        settle(&columns, &mut list, &mut lost);
        assert_eq!(list.layers[0].paint(), Paint::Plain);
        assert_eq!(list.placed()[0].style, list.layers[0].style);
        assert_eq!(known(&list).measure, by("absent"));
        assert_eq!(follow(&columns, &mut list), 0, "rien ne recommence");
    }

    #[test]
    fn a_layer_without_any_value_shows_no_size() {
        for values in [&["0", "0"][..], &["null", "null"]] {
            let (columns, mut list) = (Columns::default(), points(values));
            // Une colonne vide n'est pas proposée ; un projet peut la demander quand même.
            size(&columns, &mut list, "solde");
            assert!(circles(&list).iter().all(|(_, share)| *share == -6.0));
        }
    }

    /// L'interface lit ces champs par leur nom : ce test fige le contrat.
    #[test]
    fn sizes_match_what_the_interface_reads() {
        let (columns, mut list) = (Columns::default(), points(&["25", "-100", "null"]));
        assert_eq!(list.layers[0].kind, Some(GeometryKind::Points));
        list.layers[0].style = LayerStyle::new([1, 2, 3]);
        size(&columns, &mut list, "solde");
        let text = serde_json::to_string(&list.layers[0]).unwrap();
        let expected = r#""size":{"field":"solde","title":null,"scale":{"largest":60.0,"widest":12.0,"opacity":75,"ringWidth":1.0},"ground":{"shown":false,"color":[244,239,228],"opacity":85,"outline":[185,176,160],"outlineWidth":0.5},"items":[{"color":[1,2,3]},{"color":[53,118,133]}],"palette":"","reversed":false,"empty":{"color":EMPTY},"sameOutline":true,"outline":[252,249,240]},"sizing":{"found":true,"empty":true,"whole":true,"range":[-100.0,25.0]}"#;
        let empty = serde_json::to_string(&known(&list).legend.empty.color).unwrap();
        assert!(text.contains(&expected.replace("EMPTY", &empty)), "{text}");
    }
}
