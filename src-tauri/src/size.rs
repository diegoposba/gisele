//! Taille d'après un nombre : un cercle par point ou par polygone, et des lignes plus ou moins
//! épaisses. C'est la surface d'un cercle qui suit le nombre, ou l'épaisseur d'un trait.
//!
//! La plus grande taille est celle du plus grand nombre de la couche, sans son signe : un filtre n'y
//! change rien, et deux cartes filtrées restent comparables. Les cercles se rangent du plus grand au
//! plus petit à l'écart du fil principal.

use std::iter::once;
use std::ops::RangeInclusive;
use std::sync::{Arc, Mutex, Weak};

use gisele_core::center::centers;
use gisele_core::circles::{Circles, Share};
use gisele_core::classes::Spread;
use gisele_core::crs::{Crs, Placer};
use gisele_core::layer::{Position, VectorData};
use gisele_core::projection::Projection;
use gisele_core::style::LayerStyle;
use gisele_io::Attributes;
use gisele_render::{Classes, MARKED, Sizes, Span};
use serde::{Deserialize, Serialize, Serializer};

use crate::choropleth::{Measure, Numbers};
use crate::filters::{Columns, Facts, Kept, features, same_features};
use crate::layers::{LayerInfo, LayerList, LayerState, guard};
use crate::legend::{Colors, Entry, Legend, Look, Paint};

/// Bornes des réglages, en pixels. Les mêmes que dans `ui/src/size.ts`.
const LARGEST: RangeInclusive<f32> = 10.0..=150.0;
const WIDEST: RangeInclusive<f32> = 1.0..=40.0;
const RING_WIDTH: RangeInclusive<f32> = 0.0..=5.0;
const OUTLINE_WIDTH: RangeInclusive<f32> = 0.0..=10.0;

/// Diamètre d'un cercle et épaisseur d'une ligne sans valeur, en pixels : ils ne disent rien.
const EMPTY: [f32; 2] = [6.0, 1.0];
/// Rang d'une entité sans valeur, après les nombres positifs et les négatifs.
const WITHOUT: usize = 2;

/// Couleurs de départ des nombres positifs et négatifs : bleu et rouge.
const SIGNS: [[u8; 3]; 2] = [[0x35, 0x76, 0x85], [0x94, 0x42, 0x2d]];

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
    /// Type dont viennent les couleurs : celles de ses catégories ou de sa choroplèthe, avec les
    /// mêmes réglages. `Simple` : celles d'`items`.
    #[serde(default, skip_serializing_if = "Look::is_simple")]
    pub color: Look,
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
        color: Look,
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
        color: size.color,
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
        Self {
            measure,
            color: Look::Simple,
            scale: Scale::default(),
            ground: Ground::default(),
            items: [layer.style.color, SIGNS[1]].map(Entry::new),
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

    /// Couleurs de départ : celle de la couche, `own`, ou bleu et rouge si des nombres sont négatifs.
    /// Celles qu'on a choisies restent.
    fn dyed(mut self, own: [u8; 3], goes_below: bool) -> Self {
        let starts = [[own, SIGNS[1]], SIGNS];
        if starts.contains(&self.items.each_ref().map(|entry| entry.color)) {
            for (entry, color) in self.items.iter_mut().zip(starts[usize::from(goes_below)]) {
                entry.color = color;
            }
        }
        self
    }

    /// `look` : type dont viennent les couleurs. `ring` : contour de départ.
    ///
    /// Clair en couleur unie, il est assorti quand la couleur suit un champ : il détache alors les
    /// cercles les plus pâles, et les hachures des nombres négatifs s'y voient.
    pub fn colored_by(&mut self, look: Look, ring: [u8; 3]) {
        let before = self.color.is_simple();
        self.color = hue(look);
        match (before, self.color.is_simple()) {
            // Une autre couleur a été choisie : elle reste.
            (true, false) if self.legend.outline == ring => self.legend.same_outline = false,
            (false, true) => self.legend.same_outline = true,
            _ => {}
        }
    }

    /// Écarte ce qui n'a pas de sens, dans un projet retouché.
    pub fn settled(self) -> Self {
        Self {
            color: hue(self.color),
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
            ring: self.legend.outline,
            ring_width: self.scale.ring_width,
            ..*own
        }
    }
}

/// Couleurs que des tailles peuvent prendre.
fn hue(look: Look) -> Look {
    match look {
        Look::Categories | Look::Choropleth => look,
        _ => Look::Simple,
    }
}

/// Des rangs, et ceux dont ils viennent.
type Mixed = (Weak<Vec<u32>>, Arc<Vec<u32>>);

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
    circles: Arc<Vec<Share>>,
    widths: Arc<Vec<Share>>,
    /// Rang de sa ligne dans la légende.
    of: Arc<Vec<u32>>,
    /// Dernière réponse de [`Self::mixed`].
    mixed: Mutex<Option<Mixed>>,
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
                Arc::new(shares([EMPTY[0], 0.5]))
            } else {
                Arc::default()
            },
            widths: if data.lines.is_empty() {
                Arc::default()
            } else {
                Arc::new(shares([EMPTY[1], 1.0]))
            },
            of: Arc::new(values.iter().map(|value| rank(value) as u32).collect()),
            mixed: Mutex::default(),
            numbers,
        })
    }

    /// Rang de chaque entité quand sa couleur vient d'ailleurs : 0 sans taille, sinon celui de sa
    /// couleur, plus un. Les nombres négatifs sont marqués.
    fn mixed(&self, colors: &Arc<Vec<u32>>) -> Arc<Vec<u32>> {
        let mut known = self.mixed.lock().unwrap();
        if let Some((from, of)) = &*known
            && from.as_ptr() == Arc::as_ptr(colors)
        {
            return of.clone();
        }
        let ranks = self.of.iter().zip(&**colors);
        let ranks = ranks.map(|(sign, color)| match sign {
            0 => color + 1,
            1 => (color + 1) | MARKED,
            _ => 0,
        });
        let of = Arc::new(ranks.collect());
        *known = Some((Arc::downgrade(colors), Arc::clone(&of)));
        of
    }

    /// Des nombres sont négatifs.
    fn goes_below(&self) -> bool {
        let range = self.numbers.as_ref().ok().and_then(|n| n.spread.range());
        range.is_some_and(|[min, _]| min < 0.0)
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

/// Lignes cachées de la légende des couleurs. Leurs entités perdent leur cercle ou leur trait ; la
/// table et les polygones du fond les gardent.
#[derive(Debug, Clone)]
pub struct Veil {
    /// Rang de chaque entité dans cette légende.
    of: Arc<Vec<u32>>,
    hidden: Vec<bool>,
}

impl PartialEq for Veil {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.of, &other.of) && self.hidden == other.hidden
    }
}

impl Veil {
    /// Le cercle de cette entité est caché.
    pub fn covers(&self, feature: usize) -> bool {
        let rank = self.of.get(feature).copied().unwrap_or_default();
        let hidden = self.hidden.get(rank as usize);
        hidden.copied().unwrap_or_default()
    }

    fn cover(&self, shares: &[Share]) -> Vec<Share> {
        let hidden = |rank: &u32| self.hidden.get(*rank as usize).copied().unwrap_or_default();
        let shares = shares.iter().zip(&*self.of);
        (shares.map(|(share, rank)| if hidden(rank) { 0.0 } else { *share })).collect()
    }
}

/// Cercles d'une couche, placés sur la carte.
#[derive(Debug)]
pub struct Arranged {
    sizing: Arc<Sizing>,
    veil: Option<Veil>,
    /// Entités que gardaient ses filtres.
    kept: Option<Arc<Kept>>,
    circles: Arc<Circles>,
    /// Tailles des entités, sans celles que cache la légende des couleurs.
    shares: Arc<Vec<Share>>,
    widths: Arc<Vec<Share>>,
}

impl Arranged {
    /// `veil` : voir [`LayerInfo::veil`].
    pub fn new(
        sizing: &Arc<Sizing>,
        veil: Option<Veil>,
        kept: &Option<Arc<Kept>>,
        map: Projection,
    ) -> Result<Arc<Self>, &'static str> {
        let crs = Crs::from_code(sizing.crs).ok_or("content")?;
        let left = |shares: &Arc<Vec<Share>>| match &veil {
            Some(veil) => Arc::new(veil.cover(shares)),
            None => shares.clone(),
        };
        let (shares, widths) = (left(&sizing.circles), left(&sizing.widths));
        let circles = guard(|| {
            Ok(Circles::new(
                &sizing.centers,
                &shares,
                features(kept),
                &Placer::new(crs, map),
            ))
        })?;
        Ok(Arc::new(Self {
            sizing: sizing.clone(),
            veil,
            kept: kept.clone(),
            circles: Arc::new(circles),
            shares,
            widths,
        }))
    }

    /// Ce sont ceux de ces tailles, de ces entités et de cette projection.
    pub fn answers(
        &self,
        sizing: &Arc<Sizing>,
        veil: &Option<Veil>,
        kept: &Option<Arc<Kept>>,
        map: Projection,
    ) -> bool {
        same_features(&self.kept, kept)
            && Arc::ptr_eq(&self.sizing, sizing)
            && self.veil == *veil
            && self.circles.projection == map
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

    /// Ce que la légende des couleurs retire à ses tailles. `None` : rien.
    pub fn veil(&self) -> Option<Veil> {
        let colors = self.shown_size().and_then(|_| self.colors())?;
        let (of, hidden) = (colors.classes.of, colors.hidden);
        let hides = hidden.contains(&true);
        hides.then_some(Veil { of, hidden })
    }

    fn is_arranged_by(&self, arranged: &Arranged) -> bool {
        let sizing = self.sizing.as_ref();
        let map = self.index.projection;
        sizing.is_some_and(|sizing| arranged.answers(sizing, &self.veil(), &self.shown, map))
    }

    /// Prend ces cercles s'ils sont encore d'actualité.
    pub fn circled_by(&mut self, arranged: &Arc<Arranged>) {
        if self.is_arranged_by(arranged) {
            self.arranged = Some(arranged.clone());
        }
    }

    /// Ses cercles attendent de suivre ses tailles, ses couleurs, ses filtres ou la projection.
    pub fn is_uncircled(&self) -> bool {
        let ready = self.state == LayerState::Ready && self.is_drawn();
        let known = ready && self.is_colored() && self.is_sized();
        let sizing = self.sizing.as_ref().filter(|s| known && s.lost().is_none());
        let arranged = self.arranged.as_ref();
        sizing.is_some() && !arranged.is_some_and(|arranged| self.is_arranged_by(arranged))
    }

    /// Ce que la carte doit en savoir. Ses filtres peuvent avoir changé : elle montre alors les
    /// cercles d'avant. `colors` : celles qui viennent d'ailleurs.
    pub fn sized(&self, size: &Size, colors: Option<Colors>) -> Paint {
        let Some(sizing) = self.sizing.as_ref().filter(|_| self.is_sized()) else {
            return Paint::Awaited;
        };
        if sizing.lost().is_some() {
            return Paint::Plain;
        }
        let arranged = self.arranged.as_ref();
        let Some(arranged) = arranged.filter(|d| Arc::ptr_eq(&d.sizing, sizing)) else {
            return Paint::Awaited;
        };
        let classes = match &colors {
            Some(Colors { classes, .. }) => {
                let empty = size.legend.tint(&size.legend.empty);
                Classes {
                    of: sizing.mixed(&classes.of),
                    tints: Arc::new(once(empty).chain(classes.tints.iter().copied()).collect()),
                }
            }
            None => Classes {
                of: sizing.of.clone(),
                tints: Arc::new(size.entries().map(|entry| size.legend.tint(entry)).to_vec()),
            },
        };
        let sizes = Sizes {
            circles: arranged.circles.clone(),
            widths: arranged.widths.clone(),
            largest: size.scale.largest,
            widest: size.scale.widest,
            opacity: size.scale.opacity,
            marked: colors.is_some() && sizing.goes_below(),
        };
        Paint::Sized(classes, sizes)
    }

    /// Diamètre de ses cercles, puis épaisseur de ses lignes, si elles suivent une valeur.
    pub fn symbol_shares(&self, paint: &Paint) -> Option<(Span, Span)> {
        let Paint::Sized(_, sizes) = paint else {
            return None;
        };
        let arranged = self.arranged.as_ref()?;
        Some((
            Span::Each(arranged.shares.clone(), sizes.largest),
            Span::Each(arranged.widths.clone(), sizes.widest),
        ))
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
        let arranged = self.arranged.as_ref()?;
        let share = |list: &[Share]| list.get(feature).copied().unwrap_or_default();
        let own = Own {
            circle: share(&arranged.shares),
            line: share(&arranged.widths),
        };
        let center = arranged.sizing.centers.get(feature);
        Some((own, center.copied().flatten()))
    }
}

impl LayerList {
    /// `look` : type dont les tailles d'une couche prennent les couleurs. `Simple` : les leurs.
    pub fn set_size_color(&mut self, id: u32, look: Look) {
        let Some(rank) = self.rank(id) else { return };
        let layer = &mut self.layers[rank];
        if let Some(size) = &mut layer.size {
            size.colored_by(look, layer.style.ring);
        }
    }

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
            None => Ok((size.dyed(layer.style.color, sizing.goes_below()), sizing)),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use gisele_core::layer::GeometryKind;
    use gisele_core::style::shaded;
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
        assert_eq!(fills[..2], SIGNS);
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
            list.set_entry(LAYER, Look::Size, rank, Entry { hidden, ..entry });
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
        list.set_entry(LAYER, Look::Size, Some(0), Entry::new([1, 2, 3]));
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

    /// Des points qui ont un solde et un type, écrits en JSON.
    fn typed(rows: &[(&str, &str)]) -> LayerList {
        let written = rows.iter().map(|(solde, kind)| {
            format!(
                r#"{{"type":"Feature","properties":{{"solde":{solde},"type":{kind}}},"geometry":{{"type":"Point","coordinates":[2.0,47.0]}}}}"#
            )
        });
        placed(holding(&written.collect::<Vec<_>>()))
    }

    /// Colore ses tailles d'après les catégories d'un champ, comme le fait l'interface.
    fn color(columns: &Columns, list: &mut LayerList, field: &str) {
        list.set_size_color(LAYER, Look::Categories);
        let (categories, sorting) = columns.categories(&list.layers[0], field).unwrap();
        let layer = &mut list.layers[0];
        layer.turn_to(Look::Categories);
        layer.categories = Some(categories);
        layer.sorted_by(&Arc::new(sorting));
        follow(columns, list);
    }

    /// Cache ou montre une catégorie.
    fn hide_type(columns: &Columns, list: &mut LayerList, rank: Option<u32>, hidden: bool) {
        let categories = list.layers[0].categories.as_mut().unwrap();
        let entry = categories.entry(rank).unwrap().clone();
        list.set_entry(LAYER, Look::Categories, rank, Entry { hidden, ..entry });
        follow(columns, list);
    }

    const ROWS: [(&str, &str); 5] = [
        ("25", r#""a""#),
        ("-100", r#""b""#),
        ("4", r#""a""#),
        ("null", r#""b""#),
        ("-1", "null"),
    ];

    #[test]
    fn negative_numbers_start_in_red_and_others_in_blue() {
        let (columns, mut list) = (Columns::default(), placed(towns()));
        let own = list.layers[0].style.color;
        let colors = |list: &LayerList| known(list).items.each_ref().map(|entry| entry.color);
        size(&columns, &mut list, "surface");
        assert_eq!(colors(&list), [own, SIGNS[1]], "rien n'est négatif");

        let mut list = typed(&ROWS);
        size(&columns, &mut list, "solde");
        assert_eq!(colors(&list), SIGNS);
        let known = known(&list).clone();
        let again = known.clone().dyed(own, false);
        assert_eq!(again.items[0].color, own, "un autre champ, sans négatif");
        // Une couleur choisie reste.
        list.set_entry(LAYER, Look::Size, Some(0), Entry::new([9; 3]));
        size(&columns, &mut list, "solde");
        assert_eq!(colors(&list), [[9; 3], SIGNS[1]]);
    }

    #[test]
    fn the_outline_matches_the_colors_of_a_field() {
        let (columns, mut list) = (Columns::default(), typed(&ROWS));
        size(&columns, &mut list, "solde");
        let ring = list.layers[0].style.ring;
        let outline = |list: &LayerList| {
            let legend = &known(list).legend;
            legend.same_outline.then_some(legend.outline)
        };
        assert_eq!(outline(&list), Some(ring), "clair, en couleur unie");
        list.set_size_color(LAYER, Look::Categories);
        assert_eq!(outline(&list), None);
        // Remis à la main, il reste d'un champ à l'autre.
        list.set_outline(LAYER, Look::Size, true, ring);
        list.set_size_color(LAYER, Look::Choropleth);
        assert_eq!(outline(&list), Some(ring));
        list.set_outline(LAYER, Look::Size, false, ring);
        list.set_size_color(LAYER, Look::Simple);
        assert_eq!(outline(&list), Some(ring));
        // Une autre couleur a été choisie : elle reste aussi.
        list.set_outline(LAYER, Look::Size, true, [9; 3]);
        list.set_size_color(LAYER, Look::Categories);
        assert_eq!(outline(&list), Some([9; 3]));
    }

    #[test]
    fn sizes_take_the_colors_of_another_field() {
        let (columns, mut list) = (Columns::default(), typed(&ROWS));
        size(&columns, &mut list, "solde");
        let plain = painted(&list);
        assert!(!plain.1.marked, "une seconde couleur dit déjà le signe");
        list.set_size_color(LAYER, Look::Categories);
        let awaiting = painted(&list);
        assert!(awaiting.0.of == plain.0.of && awaiting.1 == plain.1);
        color(&columns, &mut list, "type");
        assert_eq!(list.layers[0].look, Look::Size);

        // Une teinte pour les entités sans taille, puis « a », « b » et « Sans valeur ».
        let (classes, sizes) = painted(&list);
        assert_eq!(*classes.of, [1, 2 | MARKED, 1, 0, 3 | MARKED]);
        let categories = list.layers[0].categories.clone().unwrap();
        let entries = [Some(0), Some(1), None].map(|rank| {
            let mut categories = categories.clone();
            categories.entry(rank).unwrap().color
        });
        let fills: Vec<_> = classes.tints.iter().map(|tint| tint.fill).collect();
        assert_eq!(fills[0], known(&list).legend.empty.color);
        assert_eq!(fills[1..], entries);
        assert!(classes.tints.iter().all(|t| t.outline == shaded(t.fill)));
        // Rien n'est à ranger de nouveau : les cercles sont les mêmes.
        assert!(sizes.marked && Arc::ptr_eq(&sizes.circles, &plain.1.circles));

        // Changer de palette, ou de couleur, ne touche ni aux rangs ni aux cercles.
        list.set_palette(LAYER, Look::Categories, "vitrail".into(), false);
        assert_eq!(follow(&columns, &mut list), 0);
        let vivid = painted(&list);
        assert_ne!(vivid.0.tints, classes.tints);
        assert!(Arc::ptr_eq(&vivid.0.of, &classes.of) && vivid.1 == sizes);

        // Ce sont les réglages du type « Catégories », sauf le contour.
        let ring = list.layers[0].style.ring;
        list.set_outline(LAYER, Look::Size, true, ring);
        list.set_look(LAYER, Look::Categories);
        follow(&columns, &mut list);
        let Paint::Classes(alone) = list.layers[0].paint() else {
            panic!("une couleur par entité");
        };
        assert_eq!(alone.tints[0].fill, vivid.0.tints[1].fill);
        assert_ne!(alone.tints[0].outline, ring);
        list.set_look(LAYER, Look::Size);
        follow(&columns, &mut list);
        list.set_size_color(LAYER, Look::Simple);
        assert_eq!(follow(&columns, &mut list), 0);
        assert_eq!(painted(&list), plain);
    }

    #[test]
    fn a_hidden_color_loses_its_circles() {
        let (columns, mut list) = (Columns::default(), typed(&ROWS));
        size(&columns, &mut list, "solde");
        color(&columns, &mut list, "type");
        let all = circles(&list);
        assert_eq!(all.len(), 5);
        hide_type(&columns, &mut list, Some(0), true);
        close(&circles(&list), &[(1, 1.0), (4, 0.1), (3, -6.0)]);
        // La table et les polygones du fond gardent ces entités.
        assert!(list.layers[0].kept.is_none() && list.layers[0].shown.is_none());
        assert_eq!(list.layers[0].own_size(0).unwrap().0.circle, 0.0);
        hide_type(&columns, &mut list, None, true);
        close(&circles(&list), &[(1, 1.0), (3, -6.0)]);

        // Sous son propre type, la même ligne cachée retire l'entité de la carte.
        list.set_look(LAYER, Look::Categories);
        follow(&columns, &mut list);
        assert_eq!(features(&list.layers[0].shown), Some(&[1, 3][..]));
        list.set_look(LAYER, Look::Size);
        follow(&columns, &mut list);
        assert!(list.layers[0].shown.is_none());
        close(&circles(&list), &[(1, 1.0), (3, -6.0)]);

        // Une couleur unie n'en cache aucun.
        list.set_size_color(LAYER, Look::Simple);
        follow(&columns, &mut list);
        assert_eq!(circles(&list), all);
        list.set_size_color(LAYER, Look::Categories);
        hide_type(&columns, &mut list, Some(0), false);
        hide_type(&columns, &mut list, None, false);
        assert_eq!(circles(&list), all);
    }

    #[test]
    fn a_choropleth_colors_the_sizes() {
        let (columns, mut list) = (Columns::default(), placed(towns()));
        size(&columns, &mut list, "surface");
        list.set_size_color(LAYER, Look::Choropleth);
        let (choropleth, grading) = columns.measured(&list.layers[0], by("surface")).unwrap();
        let layer = &mut list.layers[0];
        layer.turn_to(Look::Choropleth);
        layer.choropleth = Some(choropleth);
        layer.graded_by(&Arc::new(grading));
        follow(&columns, &mut list);
        assert_eq!(list.layers[0].look, Look::Size);
        let (classes, sizes) = painted(&list);
        // Du plus clair au plus foncé, et rien pour l'entité sans valeur.
        let of = &classes.of;
        assert!(of[3] < of[1] && of[1] < of[4] && of[4] < of[0] && of[2] == 0);
        assert!(!sizes.marked);
        assert_eq!(classes.tints.len() as u32, of[0] + 2);

        // Un projet s'en souvient, et une couleur qui n'existe pas redevient unie.
        let text = serde_json::to_string(&Project::content(&list)).unwrap();
        assert!(text.contains(r#""color":"choropleth""#), "{text}");
        let mut size = known(&list).clone();
        assert_eq!(size.clone().settled(), size);
        size.color = Look::Bivariate;
        assert_eq!(size.settled().color, Look::Simple);
    }

    /// Le champ des couleurs a disparu : les cercles restent, d'une seule couleur.
    #[test]
    fn a_missing_color_leaves_the_sizes() {
        let (columns, mut list) = (Columns::default(), typed(&ROWS));
        size(&columns, &mut list, "solde");
        let plain = painted(&list);
        color(&columns, &mut list, "type");
        list.layers[0].categories.as_mut().unwrap().field = "absent".into();
        follow(&columns, &mut list);
        let (classes, sizes) = painted(&list);
        assert!(classes.of == plain.0.of && sizes == plain.1);
        assert_eq!(known(&list).color, Look::Categories);
        list.layers[0].forget_fields(|field| field == "solde");
        assert_eq!(known(&list).color, Look::Simple);
        assert_eq!(painted(&list), plain);
        assert_eq!(list.layers[0].look, Look::Size);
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
        list.set_legend_title(LAYER, Look::Size, Some("Habitants".into()));
        let named = Entry {
            name: Some("Hausses".into()),
            ..Entry::new([9; 3])
        };
        list.set_entry(LAYER, Look::Size, Some(0), named);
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
        let expected = r#""size":{"field":"solde","color":"simple","title":null,"scale":{"largest":60.0,"widest":12.0,"opacity":75,"ringWidth":1.0},"ground":{"shown":false,"color":[244,239,228],"opacity":85,"outline":[185,176,160],"outlineWidth":0.5},"items":[{"color":[53,118,133]},{"color":[148,66,45]}],"palette":"","reversed":false,"empty":{"color":EMPTY},"sameOutline":true,"outline":[252,249,240]},"sizing":{"found":true,"empty":true,"whole":true,"range":[-100.0,25.0]}"#;
        let empty = serde_json::to_string(&known(&list).legend.empty.color).unwrap();
        assert!(text.contains(&expected.replace("EMPTY", &empty)), "{text}");
    }
}
