//! Entités regroupées dans des hexagones H3 : chacun prend la couleur de leur nombre, ou de ce que
//! donnent leurs valeurs. Une entité compte une fois, à son point ou au centre de son polygone.
//!
//! Un filtre ne laisse que ce qu'il garde : les hexagones se recomptent, et leurs classes aussi, sauf
//! des limites écrites à la main.

use std::sync::{Arc, Weak};

use gisele_core::classes::Spread;
use gisele_core::crs::Crs;
use gisele_core::hexagons::{self, Hexagon, SIZES, Statistic};
use gisele_core::layer::{GeometryKind, Position, VectorData};
use gisele_core::projection::Projection;
use gisele_core::style::LayerStyle;
use gisele_io::Attributes;
use gisele_render::{Classes, LayerMesh};
use serde::ser::SerializeStruct;
use serde::{Deserialize, Serialize, Serializer};

use crate::choropleth::{BINS, GradingBrief, Method, Plan, Shades, ShadesBrief};
use crate::filters::{Columns, Facts, Kept, features, same_features};
use crate::heat::{Values, Weight};
use crate::layers::{LayerInfo, LayerList, LayerState, guard, prepare};
use crate::legend::{Colors, Legend, Look, Paint, first_ramp};

/// Contour le plus épais, en pixels. Le même que dans `ui/src/style.ts`.
const THICKEST: f32 = 10.0;
/// Sous cette surface moyenne, en kilomètres carrés, des mètres carrés se lisent mieux.
const SMALL: f64 = 0.01;

/// Réglages des hexagones eux-mêmes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Grid {
    /// Taille H3, de 0 à 15. `None` : Gisèle va en proposer une.
    size: Option<u8>,
    /// Leur largeur voulue à l'écran, en pixels, s'ils suivent le zoom.
    pixels: Option<f64>,
    /// Taille H3 qui la donne en ce moment : voir [`LayerList::zoomed`].
    #[serde(skip)]
    now: Option<u8>,
    /// Opacité de leur intérieur, en pour cent.
    opacity: u8,
    outline_width: f32,
    /// Leurs entités restent visibles, par-dessus.
    shown: bool,
}

impl Default for Grid {
    fn default() -> Self {
        Self {
            size: None,
            pixels: None,
            now: None,
            opacity: 85,
            outline_width: 0.5,
            shown: false,
        }
    }
}

impl Grid {
    fn settled(self) -> Self {
        Self {
            size: self.size.map(|size| size.min(*SIZES.end())),
            pixels: self
                .pixels
                .filter(|pixels| *pixels > 0.0 && pixels.is_finite()),
            opacity: self.opacity.min(100),
            outline_width: self.outline_width.clamp(0.0, THICKEST),
            now: None,
            ..self
        }
    }

    /// Taille H3 à montrer. `None` : Gisèle va en proposer une.
    fn size(self) -> Option<u8> {
        self.now.or(self.size)
    }

    /// `scale` : celle de la carte, en mètres par pixel. Zéro : pas encore connue.
    fn follow(&mut self, scale: f64) {
        let pixels = self.pixels.filter(|_| scale > 0.0);
        self.now = pixels.map(|pixels| hexagons::nearest(pixels * scale));
    }

    fn style(self) -> LayerStyle {
        LayerStyle {
            fill_opacity: self.opacity,
            outline_width: self.outline_width,
            ..LayerStyle::new([0; 3])
        }
    }
}

/// Réglages gardés par la couche, même quand elle est représentée autrement.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hexagons {
    grid: Grid,
    /// `None` : le nombre d'entités.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    value: Option<Weight>,
    #[serde(default)]
    statistic: Statistic,
    #[serde(flatten)]
    pub shades: Shades,
}

/// Ce que l'interface en sait.
pub fn brief<S: Serializer>(hexagons: &Option<Hexagons>, serializer: S) -> Result<S::Ok, S::Error> {
    #[derive(Serialize)]
    struct Brief<'a> {
        grid: Grid,
        value: Option<&'a Weight>,
        statistic: Statistic,
        #[serde(flatten)]
        shades: ShadesBrief<'a>,
    }
    let brief = hexagons.as_ref().map(|hexagons| Brief {
        grid: hexagons.grid,
        value: hexagons.value.as_ref(),
        statistic: hexagons.statistic,
        shades: hexagons.shades.brief(),
    });
    brief.serialize(serializer)
}

impl Hexagons {
    pub fn new(layer: &LayerInfo) -> Self {
        let plan = Plan {
            method: Method::Jenks,
            ..Plan::default()
        };
        let legend = Legend::new(first_ramp(), Some(GeometryKind::Polygons), &layer.style);
        Self {
            grid: Grid::default(),
            value: None,
            statistic: Statistic::default(),
            shades: Shades::new(plan, legend),
        }
    }

    /// Écarte ce qui n'a pas de sens, dans un projet retouché.
    pub fn settled(self) -> Self {
        Self {
            grid: self.grid.settled(),
            shades: self.shades.settled(),
            ..self
        }
    }

    /// Ce qui en a été choisi. S'ils suivent le zoom, leurs classes changent avec lui.
    pub fn chosen(mut self) -> Self {
        self.grid.now = None;
        if self.grid.pixels.is_some() {
            self.shades = self.shades.chosen();
        }
        self
    }

    /// Champ dont ils dépendent.
    pub fn field(&self) -> Option<&str> {
        match &self.value {
            Some(Weight::Field(field)) => Some(field),
            _ => None,
        }
    }
}

/// Où compter chaque entité, et la valeur qu'elle apporte.
#[derive(Debug)]
pub struct Locating {
    /// D'où cela vient. Sans champ, les attributs peuvent changer.
    attributes: Weak<Attributes>,
    data: Weak<VectorData>,
    crs: u16,
    value: Option<Weight>,
    /// Ou le champ qui n'existe pas, ou plus.
    values: Result<Values, String>,
    /// En longitude et latitude. Partagées quand seule la valeur change.
    places: Arc<Vec<Position>>,
    proposed: u8,
    /// Les surfaces se lisent en mètres carrés, et non en kilomètres carrés.
    small: bool,
}

impl Serialize for Locating {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut locating = serializer.serialize_struct("Locating", 2)?;
        locating.serialize_field("found", &self.values.is_ok())?;
        locating.serialize_field("small", &self.small)?;
        locating.end()
    }
}

impl Locating {
    /// Champ qui n'existe pas, ou plus.
    pub fn lost(&self) -> Option<&str> {
        self.values.as_ref().err().map(String::as_str)
    }

    fn is_of(&self, facts: Facts) -> bool {
        self.data.as_ptr() == Arc::as_ptr(facts.data) && self.crs == facts.crs
    }

    fn answers(&self, hexagons: &Hexagons, facts: Facts) -> bool {
        let same = self.attributes.as_ptr() == Arc::as_ptr(facts.attributes);
        (same || hexagons.field().is_none()) && self.is_of(facts) && self.value == hexagons.value
    }
}

/// Entités gardées, comptées par hexagone.
#[derive(Debug)]
struct Hive {
    locating: Arc<Locating>,
    kept: Option<Arc<Kept>>,
    size: u8,
    cells: Vec<Hexagon>,
}

/// Hexagones d'une couche, prêts à être dessinés.
#[derive(Debug)]
pub struct Gathered {
    hive: Arc<Hive>,
    statistic: Statistic,
    /// Nombre de chaque hexagone. `NaN` : aucune de ses entités n'a de valeur.
    values: Arc<Vec<f64>>,
    spread: Arc<Spread>,
    /// Ce qu'on demandait, puis la même chose avec les limites trouvées.
    asked: Shades,
    shades: Shades,
    /// Classe de chaque hexagone.
    of: Arc<Vec<u32>>,
    /// Rangs de ceux qui se voient, si une classe est cachée.
    left: Option<Vec<u32>>,
    mesh: Arc<LayerMesh>,
    projection: Projection,
}

/// De quoi dessiner l'histogramme et écrire la légende.
impl Serialize for Gathered {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Brief<'a> {
            #[serde(flatten)]
            grading: GradingBrief<'a>,
            /// Taille H3 de ceux que la carte montre.
            size: u8,
        }
        let grading = GradingBrief {
            found: true,
            empty: self.spread.count() < self.values.len(),
            range: self.spread.range(),
            mean: Some(self.spread.mean()),
            histogram: Some(&self.spread.histogram(BINS)),
        };
        let size = self.hive.size;
        Brief { grading, size }.serialize(serializer)
    }
}

impl Gathered {
    /// `before` : ce qui était prêt, pour ne refaire que ce qui change.
    fn new(
        hexagons: &Hexagons,
        locating: &Arc<Locating>,
        kept: &Option<Arc<Kept>>,
        projection: Projection,
        before: Option<&Self>,
    ) -> Result<Self, &'static str> {
        let size = hexagons.grid.size().unwrap_or(locating.proposed);
        let counted = before.filter(|before| before.hive.counts(locating, kept, size));
        let hive = match counted {
            Some(before) => before.hive.clone(),
            None => Arc::new(guard(|| Ok(Hive::new(locating, kept, size)))?),
        };
        let same = counted.filter(|before| before.statistic == hexagons.statistic);
        let (values, spread) = match same {
            Some(before) => (before.values.clone(), before.spread.clone()),
            None => {
                let values = hive.values(hexagons.statistic);
                let spread = Spread::new(values.iter().copied());
                (Arc::new(values), Arc::new(spread))
            }
        };
        let mut shades = hexagons.shades.clone();
        shades.follow(shades.limits_for(&spread), &spread);
        let left = shades.hidden().map(|hidden| hidden.left(&values));
        let drawn = counted.filter(|before| before.left == left && before.projection == projection);
        let mesh = match drawn {
            Some(before) => before.mesh.clone(),
            None => {
                let shape = guard(|| Ok(hexagons::shape(&hive.cells)))?;
                Arc::new(prepare(&shape, left.as_deref(), Crs::WGS_84, projection)?)
            }
        };
        Ok(Self {
            statistic: hexagons.statistic,
            asked: hexagons.shades.clone(),
            of: Arc::new(shades.ranks(&values)),
            hive,
            values,
            spread,
            shades,
            left,
            mesh,
            projection,
        })
    }

    /// Ils comptent ce que demandent ces réglages.
    fn is_of(&self, hexagons: &Hexagons, locating: &Arc<Locating>) -> bool {
        Arc::ptr_eq(&self.hive.locating, locating)
            && (hexagons.grid.size()).is_none_or(|size| self.hive.size == size)
            && self.statistic == hexagons.statistic
    }

    /// Et ils sont à leur place.
    fn is_at(&self, kept: &Option<Arc<Kept>>, map: Projection) -> bool {
        same_features(&self.hive.kept, kept) && self.projection == map
    }

    /// Leurs limites sont celles que demandent ces réglages, si elles se calculent.
    fn answers(&self, hexagons: &Hexagons, locating: &Arc<Locating>) -> bool {
        let shades = &hexagons.shades;
        self.is_of(hexagons, locating)
            && self.asked.asks_like(shades)
            && self.asked.hides_like(shades)
    }

    /// La carte peut les montrer tels quels.
    fn suits(&self, hexagons: &Hexagons, locating: &Arc<Locating>) -> bool {
        let shades = &hexagons.shades;
        self.is_of(hexagons, locating)
            && self.shades.suits(shades)
            && self.shades.hides_like(shades)
    }
}

impl Hive {
    fn new(locating: &Arc<Locating>, kept: &Option<Arc<Kept>>, size: u8) -> Self {
        let values = locating.values.as_ref().ok().and_then(Values::list);
        Self {
            locating: locating.clone(),
            kept: kept.clone(),
            size,
            cells: hexagons::gather(&locating.places, values, features(kept), size),
        }
    }

    fn counts(&self, locating: &Arc<Locating>, kept: &Option<Arc<Kept>>, size: u8) -> bool {
        Arc::ptr_eq(&self.locating, locating)
            && self.size == size
            && same_features(&self.kept, kept)
    }

    /// Nombre de chaque hexagone.
    fn values(&self, statistic: Statistic) -> Vec<f64> {
        let locating = &self.locating;
        let scale = match locating.value {
            Some(Weight::Area) if locating.small => 1e6,
            _ => 1.0,
        };
        let one = |cell: &Hexagon| match locating.value {
            None => f64::from(cell.count),
            Some(_) => {
                let value = cell.summary(statistic) * scale;
                if value.is_finite() { value } else { f64::NAN }
            }
        };
        self.cells.iter().map(one).collect()
    }
}

/// Hexagones, tels que la carte les dessine.
#[derive(Debug, Clone)]
pub struct Cells {
    pub mesh: Arc<LayerMesh>,
    pub values: Arc<Vec<f64>>,
    pub classes: Classes,
    pub style: LayerStyle,
    /// Leurs entités se voient, par-dessus.
    pub shown: bool,
    pub projection: Projection,
}

impl Cells {
    /// Ce sont les mêmes hexagones, avec les mêmes nombres : seul leur aspect peut changer.
    pub fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.mesh, &other.mesh) && Arc::ptr_eq(&self.values, &other.values)
    }
}

impl PartialEq for Cells {
    fn eq(&self, other: &Self) -> bool {
        self.same(other)
            && (self.style, self.shown) == (other.style, other.shown)
            && self.projection == other.projection
            && self.classes == other.classes
    }
}

/// Hexagone choisi, pour sa fiche.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Cell {
    /// Entités comptées.
    count: u32,
    /// `None` : aucune n'a de valeur.
    value: Option<f64>,
    /// Identifiant H3.
    code: String,
}

impl LayerInfo {
    /// Hexagones qu'elle montre, si elle est représentée ainsi.
    pub fn shown_hexagons(&self) -> Option<&Hexagons> {
        let shown = self.hexagons.as_ref();
        shown.filter(|_| self.look == Look::H3)
    }

    fn located(&self) -> Option<(&Hexagons, &Arc<Locating>)> {
        let shown = self.shown_hexagons().zip(self.locating.as_ref());
        shown.filter(|(hexagons, locating)| locating.answers(hexagons, self.facts()))
    }

    /// On sait où compter chacune de ses entités, et ce qu'elle vaut.
    pub fn is_located(&self) -> bool {
        self.located().is_some()
    }

    /// Prend ces places si elles sont encore d'actualité, et la taille proposée s'il en manque une.
    pub fn located_by(&mut self, locating: &Arc<Locating>) {
        let shown = self.shown_hexagons();
        if shown.is_some_and(|hexagons| locating.answers(hexagons, self.facts()))
            && let Some(hexagons) = &mut self.hexagons
        {
            hexagons.grid.size.get_or_insert(locating.proposed);
            self.locating = Some(locating.clone());
        }
    }

    /// Regroupe ses entités. `None` : elle ne montre pas d'hexagones, ou son champ manque.
    pub fn gather(
        &self,
        kept: &Option<Arc<Kept>>,
        map: Projection,
    ) -> Option<Result<Arc<Gathered>, &'static str>> {
        let (hexagons, locating) = self.located()?;
        let before = self.gathered.as_deref();
        let gather = || Gathered::new(hexagons, locating, kept, map, before).map(Arc::new);
        locating.lost().is_none().then(gather)
    }

    /// Ces hexagones sont les siens, si elle garde ces entités dans cette projection.
    pub fn gathers_into(
        &self,
        gathered: &Gathered,
        kept: &Option<Arc<Kept>>,
        map: Projection,
    ) -> bool {
        let answered = |(hexagons, locating)| gathered.answers(hexagons, locating);
        self.located().is_some_and(answered) && gathered.is_at(kept, map)
    }

    /// Prend ces hexagones s'ils sont encore d'actualité, avec les limites qu'ils ont données.
    pub fn gathered_by(&mut self, gathered: &Arc<Gathered>) {
        if self.gathers_into(gathered, &self.shown, self.index.projection)
            && let Some(hexagons) = &mut self.hexagons
        {
            let limits = gathered.shades.limits.clone();
            hexagons.shades.follow(limits, &gathered.spread);
            self.gathered = Some(gathered.clone());
        }
    }

    /// Ses hexagones attendent de suivre ses attributs, ses filtres, ses réglages ou la projection.
    pub fn is_ungathered(&self) -> bool {
        let ready = self.state == LayerState::Ready && self.is_drawn();
        let Some((hexagons, locating)) = self.located().filter(|_| ready) else {
            return false;
        };
        let known = |gathered: &Arc<Gathered>| {
            gathered.suits(hexagons, locating) && gathered.is_at(&self.shown, self.index.projection)
        };
        locating.lost().is_none() && !self.gathered.as_ref().is_some_and(known)
    }

    /// Ce que la carte doit en savoir. Ses filtres peuvent avoir changé : elle montre alors les
    /// hexagones d'avant.
    pub fn hexed(&self) -> Paint {
        let Some((hexagons, locating)) = self.located() else {
            return Paint::Awaited;
        };
        if locating.lost().is_some() {
            return Paint::Plain;
        }
        let gathered = self.gathered.as_ref();
        let Some(gathered) = gathered.filter(|own| own.suits(hexagons, locating)) else {
            return Paint::Awaited;
        };
        let shades = &hexagons.shades;
        let colors = Colors::new(&gathered.of, &shades.aspects(), &shades.legend);
        Paint::Hexagons(Cells {
            mesh: gathered.mesh.clone(),
            values: gathered.values.clone(),
            classes: colors.classes,
            style: hexagons.grid.style(),
            shown: hexagons.grid.shown,
            projection: gathered.projection,
        })
    }

    /// Rang de son hexagone à cet endroit, en longitude et latitude, s'il se voit.
    pub fn hexagon_at(&self, place: Position) -> Option<usize> {
        let gathered = self.gathered.as_ref().filter(|_| self.look == Look::H3)?;
        let rank = hexagons::find(&gathered.hive.cells, place)?;
        let seen = |left: &Vec<u32>| left.binary_search(&(rank as u32)).is_ok();
        gathered.left.as_ref().is_none_or(seen).then_some(rank)
    }

    /// Un de ses hexagones : son contour, et ce que dit sa fiche.
    pub fn hexagon(&self, rank: usize) -> Option<(VectorData, Cell)> {
        let gathered = self.gathered.as_ref()?;
        let cell = gathered.hive.cells.get(rank)?;
        let value = gathered.values.get(rank).copied();
        let card = Cell {
            count: cell.count,
            value: value.filter(|value| !value.is_nan()),
            code: cell.code(),
        };
        Some((hexagons::shape(std::slice::from_ref(cell)), card))
    }

    /// Les mêmes hexagones, avec d'autres classes. `None` : ils ne sont pas encore prêts.
    fn replanned(&self, plan: Plan) -> Option<Shades> {
        let mut shades = self.hexagons.as_ref()?.shades.clone();
        shades.replan(plan, &self.gathered.as_ref()?.spread);
        Some(shades)
    }
}

impl LayerList {
    /// Donne leur taille du moment aux hexagones qui suivent le zoom. `scale` : celle de la carte, en
    /// mètres par pixel. Vrai si l'un d'eux en change.
    pub fn zoomed(&mut self, scale: f64) -> bool {
        self.scale = scale;
        let mut changed = false;
        for hexagons in self.layers.iter_mut().filter_map(|l| l.hexagons.as_mut()) {
            let before = hexagons.grid.now;
            hexagons.grid.follow(scale);
            changed |= hexagons.grid.now != before;
        }
        changed
    }

    pub fn set_grid(&mut self, id: u32, grid: Grid) {
        let rank = self.rank(id);
        if let Some(hexagons) = rank.and_then(|rank| self.layers[rank].hexagons.as_mut()) {
            // La taille proposée ne se perd pas.
            let size = grid.size.or(hexagons.grid.size);
            hexagons.grid = Grid { size, ..grid }.settled();
        }
    }

    /// `value` : ce que donne chaque hexagone, au lieu de son nombre d'entités.
    pub fn count_hexagons(&mut self, id: u32, value: Option<Weight>, statistic: Statistic) {
        let rank = self.rank(id);
        if let Some(hexagons) = rank.and_then(|rank| self.layers[rank].hexagons.as_mut()) {
            (hexagons.value, hexagons.statistic) = (value, statistic);
            hexagons.shades = hexagons.shades.renewed();
        }
    }

    /// Déplace les limites de leurs classes, ou les bouts de leur dégradé.
    pub fn limit_hexagons(&mut self, id: u32, limits: Vec<f64>) {
        let rank = self.rank(id);
        if let Some(hexagons) = rank.and_then(|rank| self.layers[rank].hexagons.as_mut()) {
            hexagons.shades.set_limits(limits);
        }
    }

    /// Change la méthode de leurs classes, ou ses réglages.
    pub fn plan_hexagons(&mut self, id: u32, plan: Plan) {
        if let Some(rank) = self.rank(id) {
            let layer = &mut self.layers[rank];
            if let Some((shades, hexagons)) = layer.replanned(plan).zip(layer.hexagons.as_mut()) {
                hexagons.shades = shades;
            }
        }
    }
}

impl Columns {
    /// Où compter chaque entité d'une couche. `facts` : voir [`Self::shadings`].
    pub fn locating(
        &self,
        layer: &LayerInfo,
        hexagons: &Hexagons,
        facts: Facts,
    ) -> Result<Locating, &'static str> {
        let (data, crs) = (facts.data, Crs::from_code(facts.crs).ok_or("content")?);
        let known = layer.locating.as_ref().filter(|known| known.is_of(facts));
        let (places, proposed) = match known {
            Some(known) => (known.places.clone(), known.proposed),
            None => guard(|| {
                let places = hexagons::places(data, crs);
                let proposed = hexagons::proposed(&places);
                Ok((Arc::new(places), proposed))
            })?,
        };
        let values = self.values(hexagons.value.as_ref(), facts)?;
        let small = match &values {
            Ok(Values::Areas(areas)) => {
                let known = areas.iter().filter(|area| **area > 0.0);
                known.clone().sum::<f64>() < SMALL * known.count() as f64
            }
            _ => false,
        };
        Ok(Locating {
            attributes: Arc::downgrade(facts.attributes),
            data: Arc::downgrade(data),
            crs: facts.crs,
            value: hexagons.value.clone(),
            values,
            places,
            proposed,
            small,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use gisele_core::camera::{Camera, Viewport};
    use gisele_io::Rule;

    use super::*;
    use crate::filters::tests::holding;
    use crate::history::History;
    use crate::joins::tests::settle;
    use crate::legend::Entry;
    use crate::project::Project;

    const LAYER: u32 = 0;
    /// Assez loin les unes des autres pour ne jamais partager un hexagone de taille 5.
    const TOWNS: [Position; 3] = [[2.35, 48.85], [4.83, 45.76], [-0.58, 44.84]];

    fn field(name: &str) -> Option<Weight> {
        Some(Weight::Field(name.into()))
    }

    /// Des points dans ces villes, avec leur valeur écrite en JSON.
    fn points(rows: &[(usize, &str)]) -> LayerList {
        let written = rows.iter().enumerate().map(|(rank, (town, value))| {
            let [lon, lat] = TOWNS[*town];
            let lon = lon + rank as f64 * 1e-5;
            format!(
                r#"{{"type":"Feature","properties":{{"pop":{value}}},"geometry":{{"type":"Point","coordinates":[{lon},{lat}]}}}}"#
            )
        });
        placed(holding(&written.collect::<Vec<_>>()))
    }

    /// Un carré d'un dixième de degré, puis un autre de `side` degrés.
    fn squares(side: f64) -> LayerList {
        let square = |[west, south]: Position, side: f64| {
            let (east, north) = (west + side, south + side);
            format!(
                r#"{{"type":"Feature","properties":{{"pop":1}},"geometry":{{"type":"Polygon","coordinates":[[[{west},{south}],[{east},{south}],[{east},{north}],[{west},{north}],[{west},{south}]]]}}}}"#
            )
        };
        placed(holding(&[square(TOWNS[0], side), square(TOWNS[1], side)]))
    }

    fn placed(mut list: LayerList) -> LayerList {
        let layer = &mut list.layers[0];
        (layer.crs, layer.kind) = (4326, layer.data.kind());
        list
    }

    fn follow(columns: &Columns, list: &mut LayerList) -> usize {
        settle(columns, list, &mut Vec::new())
    }

    /// Montre des hexagones de taille 5.
    fn hexed(columns: &Columns, list: &mut LayerList) {
        list.set_look(LAYER, Look::H3);
        follow(columns, list);
        let size = Some(5);
        list.set_grid(LAYER, Grid { size, ..grid(list) });
        follow(columns, list);
    }

    fn known(list: &LayerList) -> &Hexagons {
        list.layers[0].hexagons.as_ref().unwrap()
    }

    fn grid(list: &LayerList) -> Grid {
        known(list).grid
    }

    fn cells(list: &LayerList) -> Cells {
        let Paint::Hexagons(cells) = list.layers[0].paint() else {
            panic!("la couche montre des hexagones");
        };
        cells
    }

    /// Nombre de l'hexagone de chaque ville. `None` : il n'y en a pas, ou il est caché.
    fn read(list: &LayerList) -> [Option<f64>; 3] {
        TOWNS.map(|town| {
            let rank = list.layers[0].hexagon_at(town)?;
            Some(cells(list).values[rank])
        })
    }

    fn above(min: f64) -> Option<Rule> {
        Some(Rule::Range {
            min: Some(min),
            max: None,
            empty: false,
        })
    }

    #[test]
    fn features_are_counted_right_away() {
        let columns = Columns::default();
        let mut list = points(&[(0, "1"), (0, "2"), (0, "3"), (1, "4"), (1, "5"), (2, "6")]);
        list.set_look(LAYER, Look::H3);
        assert_eq!(list.layers[0].paint(), Paint::Awaited);
        follow(&columns, &mut list);
        let proposed = grid(&list).size;
        assert!(proposed.is_some(), "une taille est proposée");
        assert_eq!(read(&list), [Some(3.0), Some(2.0), Some(1.0)]);
        let plan = known(&list).shades.plan;
        assert_eq!((plan.method, plan.classes), (Method::Jenks, 5));
        assert_eq!(
            known(&list).shades.limits.len(),
            2,
            "trois nombres différents"
        );
        assert_eq!(follow(&columns, &mut list), 0, "rien n'attend");

        // Ses points ne se voient que si on les demande.
        assert!(!cells(&list).shown);
        let more = Grid {
            shown: true,
            opacity: 180,
            size: None,
            ..grid(&list)
        };
        list.set_grid(LAYER, more);
        assert!(cells(&list).shown);
        assert_eq!((grid(&list).opacity, grid(&list).size), (100, proposed));

        // Au plus grand, tout tient dans quelques hexagones, et rien ne se perd.
        list.set_grid(
            LAYER,
            Grid {
                size: Some(0),
                ..grid(&list)
            },
        );
        assert_eq!(list.layers[0].paint(), Paint::Awaited);
        assert_eq!(follow(&columns, &mut list), 1);
        assert_eq!(cells(&list).values.iter().sum::<f64>(), 6.0);
    }

    #[test]
    fn a_hexagon_can_sum_up_a_field() {
        let columns = Columns::default();
        let mut list = points(&[(0, "10"), (0, "-4"), (0, "null"), (1, "null"), (2, "6")]);
        hexed(&columns, &mut list);
        let mut by = |statistic| {
            list.count_hexagons(LAYER, field("pop"), statistic);
            follow(&columns, &mut list);
            let read = read(&list);
            assert!(read[1].unwrap().is_nan(), "ses entités n'ont pas de valeur");
            [read[0].unwrap(), read[2].unwrap()]
        };
        assert_eq!(by(Statistic::Sum), [6.0, 6.0]);
        assert_eq!(by(Statistic::Mean), [3.0, 6.0]);
        assert_eq!(by(Statistic::Min), [-4.0, 6.0]);
        assert_eq!(by(Statistic::Max), [10.0, 6.0]);

        // L'hexagone sans valeur a sa ligne, après les classes.
        let rank = list.layers[0].hexagon_at(TOWNS[1]).unwrap();
        let classes = cells(&list).classes;
        assert_eq!(classes.of[rank] as usize, known(&list).shades.items.len());
        let (shape, card) = list.layers[0].hexagon(rank).unwrap();
        assert_eq!((card.count, card.value, card.code.len()), (1, None, 15));
        assert_eq!((shape.features, shape.polygons.len()), (1, 1));
        let gathered = serde_json::to_value(list.layers[0].gathered.as_deref()).unwrap();
        assert_eq!(gathered["empty"], true);

        // Un champ qui s'en va emporte la représentation.
        list.layers[0].forget_fields(|field| field != "pop");
        assert_eq!(list.layers[0].look, Look::Simple);
        assert!(list.layers[0].hexagons.is_none());
    }

    #[test]
    fn polygons_count_at_their_center_or_by_their_area() {
        let columns = Columns::default();
        for (side, unit) in [(1e-1, 1.0), (1e-4, 1e6)] {
            let mut list = squares(side);
            hexed(&columns, &mut list);
            assert_eq!(cells(&list).values[..], [1.0, 1.0]);
            let places = list.layers[0].locating.as_ref().unwrap().places.clone();
            list.count_hexagons(LAYER, Some(Weight::Area), Statistic::Sum);
            follow(&columns, &mut list);
            let locating = list.layers[0].locating.as_ref().unwrap();
            assert_eq!(locating.small, unit > 1.0);
            assert!(
                Arc::ptr_eq(&locating.places, &places),
                "elles ont déjà la leur"
            );
            let paris = (side * 111.2).powi(2) * TOWNS[0][1].to_radians().cos() * unit;
            let center = TOWNS[0].map(|x| x + side / 2.0);
            let rank = list.layers[0].hexagon_at(center).unwrap();
            let found = cells(&list).values[rank];
            assert!((found / paris - 1.0).abs() < 0.01, "{found} et {paris}");
        }
    }

    #[test]
    fn a_filter_counts_again_and_moves_the_classes() {
        let columns = Columns::default();
        let rows = [
            (0, "1"),
            (0, "2"),
            (0, "3"),
            (0, "4"),
            (1, "4"),
            (1, "1"),
            (2, "3"),
        ];
        let mut list = points(&rows);
        hexed(&columns, &mut list);
        assert_eq!(read(&list), [Some(4.0), Some(2.0), Some(1.0)]);
        let whole = known(&list).shades.limits.clone();
        list.set_filter(LAYER, "pop", above(3.0));
        // En attendant, la carte garde les hexagones d'avant.
        assert_eq!(read(&list), [Some(4.0), Some(2.0), Some(1.0)]);
        follow(&columns, &mut list);
        assert_eq!(read(&list), [Some(2.0), Some(1.0), Some(1.0)]);
        assert_ne!(known(&list).shades.limits, whole);

        // Des limites écrites à la main ne bougent plus.
        list.limit_hexagons(LAYER, vec![1.5, 3.0]);
        follow(&columns, &mut list);
        list.set_filter(LAYER, "pop", above(4.0));
        follow(&columns, &mut list);
        assert_eq!(
            read(&list),
            [Some(1.0), Some(1.0), None],
            "vide, il disparaît"
        );
        assert_eq!(known(&list).shades.limits, [1.5, 3.0]);

        // Rien ne reste, puis tout revient, avec cinq classes au plus.
        let jenks = Plan {
            method: Method::Jenks,
            ..Plan::default()
        };
        list.plan_hexagons(LAYER, jenks);
        list.set_filter(LAYER, "pop", above(100.0));
        follow(&columns, &mut list);
        assert_eq!(read(&list), [None; 3]);
        list.set_filter(LAYER, "pop", None);
        follow(&columns, &mut list);
        assert_eq!(read(&list), [Some(4.0), Some(2.0), Some(1.0)]);
        assert_eq!(known(&list).shades.limits, whole);
        assert_eq!(known(&list).shades.items.len(), whole.len() + 1);
    }

    #[test]
    fn a_hidden_class_takes_its_hexagons_away() {
        let columns = Columns::default();
        let mut list = points(&[(0, "1"), (0, "2"), (0, "3"), (1, "4"), (1, "5"), (2, "6")]);
        hexed(&columns, &mut list);
        let before = cells(&list);
        // Une autre palette ne refait rien, d'autres classes ne redessinent rien.
        list.set_palette(LAYER, Look::H3, "sauge".into(), true);
        assert!(cells(&list).same(&before) && cells(&list) != before);
        let equal = Plan {
            method: Method::Equal,
            classes: 3,
            half: false,
        };
        list.plan_hexagons(LAYER, equal);
        assert_eq!(follow(&columns, &mut list), 1);
        assert!(cells(&list).same(&before));

        let hide = |list: &mut LayerList, place: usize, rank: u32| {
            let color = known(list).shades.items[rank as usize].color;
            let entry = Entry {
                hidden: true,
                ..Entry::new(color)
            };
            let id = list.layers[place].id;
            list.set_entry(id, Look::H3, Some(rank), entry);
        };
        // Sa copie cache une autre classe : chacune garde la sienne, sans s'attendre l'une l'autre.
        let copy = LayerInfo {
            id: 9,
            ..list.layers[0].clone()
        };
        list.layers.insert(1, copy);
        hide(&mut list, 0, 0);
        hide(&mut list, 1, 2);
        follow(&columns, &mut list);
        assert_eq!(read(&list), [Some(3.0), Some(2.0), None]);
        assert!(!cells(&list).same(&before));
        let there = |town: Position| list.layers[1].hexagon_at(town).is_some();
        assert_eq!(TOWNS.map(there), [false, true, true]);

        list.layers[0].show_all();
        follow(&columns, &mut list);
        assert_eq!(read(&list)[2], Some(1.0));
    }

    #[test]
    fn hexagons_follow_the_zoom_without_changing_the_project() {
        let columns = Columns::default();
        let mut list = points(&[(0, "1"), (0, "2"), (0, "3"), (1, "4"), (1, "5"), (2, "6")]);
        hexed(&columns, &mut list);
        // À cette échelle, un hexagone de taille 5 fait 100 pixels.
        let scale = hexagons::width(5) / 100.0;
        assert!(!list.zoomed(scale), "il faut le demander");
        let pixels = Some(100.0);
        list.set_grid(
            LAYER,
            Grid {
                pixels,
                ..grid(&list)
            },
        );
        assert!(list.zoomed(scale) && follow(&columns, &mut list) == 0);
        let size = |list: &LayerList| list.layers[0].gathered.as_ref().unwrap().hive.size;
        assert_eq!((size(&list), read(&list)[0]), (5, Some(3.0)));

        // Une classe cachée et nommée, avant de s'éloigner.
        let entry = Entry {
            hidden: true,
            name: Some("Dense".into()),
            ..known(&list).shades.items[2].clone()
        };
        list.set_entry(LAYER, Look::H3, Some(2), entry.clone());
        follow(&columns, &mut list);
        assert_eq!(read(&list), [None, Some(2.0), Some(1.0)]);
        let chosen = Project::content(&list);

        assert!(!list.zoomed(scale * 1.5), "la plus proche reste la même");
        assert!(list.zoomed(scale * 7f64.sqrt()));
        // En attendant, la carte garde ceux d'avant.
        assert!(matches!(list.layers[0].hexed(), Paint::Awaited));
        follow(&columns, &mut list);
        assert_eq!(size(&list), 4);
        // Moins d'hexagones que de classes : il en manque.
        assert!(list.zoomed(scale * 1e6));
        follow(&columns, &mut list);
        assert_eq!((size(&list), known(&list).shades.items.len()), (0, 2));
        assert!(
            Project::content(&list) == chosen,
            "zoomer n'est pas modifier"
        );
        let saved = serde_json::to_string(&Project::content(&list)).unwrap();
        assert!(saved.contains("Dense"));

        list.zoomed(scale);
        follow(&columns, &mut list);
        assert_eq!(read(&list), [None, Some(2.0), Some(1.0)]);
        assert_eq!(known(&list).shades.items[2], entry);
        assert!(Project::content(&list) == chosen);

        // Une taille fixe, de nouveau.
        list.set_grid(
            LAYER,
            Grid {
                pixels: None,
                ..grid(&list)
            },
        );
        assert!(!list.zoomed(scale * 1e6));
        assert_eq!(follow(&columns, &mut list), 0);
        assert_eq!(size(&list), 5);
    }

    #[test]
    fn a_click_finds_the_hexagon_under_the_features() {
        let columns = Columns::default();
        let mut list = points(&[(0, "1"), (0, "2"), (1, "5")]);
        list.layers[0].state = LayerState::Ready;
        hexed(&columns, &mut list);
        let (map, crs) = (Projection::WebMercator, Crs::WGS_84);
        let mesh = prepare(&list.layers[0].data, None, crs, map).unwrap();
        list.layers[0].index = mesh.index.clone();
        let view = Viewport {
            width: 800.0,
            height: 600.0,
            scale: 1.0,
        };
        let camera = Camera {
            center: map.to_world(TOWNS[0][0], TOWNS[0][1]),
            zoom: 9.0,
            ..Camera::default()
        };
        let pick = |list: &LayerList, position| {
            let hits = list.pick(&camera, view, position).hits;
            hits.iter().map(|hit| hit.hexagon).collect::<Vec<_>>()
        };
        let (on, beside, far) = ([400.0, 300.0], [412.0, 300.0], [790.0, 10.0]);
        assert_eq!(pick(&list, on), [true], "ses points ne se voient pas");
        assert_eq!(pick(&list, beside), [true]);
        assert!(pick(&list, far).is_empty());
        let shown = true;
        list.set_grid(
            LAYER,
            Grid {
                shown,
                ..grid(&list)
            },
        );
        assert_eq!(pick(&list, on), [false, false, true]);
        assert_eq!(pick(&list, beside), [true]);
    }

    #[test]
    fn a_project_and_undo_keep_the_settings() {
        let (columns, mut list) = (Columns::default(), points(&[(0, "1"), (0, "2"), (1, "5")]));
        let mut history = History::default();
        let now = Instant::now();
        history.record(&mut list, None, now, |list| {
            list.set_look(LAYER, Look::H3);
        });
        follow(&columns, &mut list);
        history.record(&mut list, None, now, |list| {
            list.count_hexagons(LAYER, field("pop"), Statistic::Max);
            let size = Some(4);
            list.set_grid(LAYER, Grid { size, ..grid(list) });
        });
        follow(&columns, &mut list);
        let chosen = list.layers[0].hexagons.clone();
        let text = serde_json::to_string(&Project::content(&list)).unwrap();
        let project: Project = serde_json::from_str(&text).unwrap();
        assert_eq!(Project::content(&list), project);

        let then = history.step(true, &list).unwrap();
        list.restore(then);
        follow(&columns, &mut list);
        assert_eq!(read(&list)[..2], [Some(2.0), Some(1.0)]);
        let then = history.step(false, &list).unwrap();
        list.restore(then);
        follow(&columns, &mut list);
        assert_eq!(list.layers[0].hexagons, chosen);
        assert_eq!(read(&list)[..2], [Some(2.0), Some(5.0)]);

        // Un projet retouché à la main s'ouvre quand même.
        let text = r#"{"grid":{"size":40,"outlineWidth":-3},"method":"jenks","classes":900,"limits":[3,1],"items":[],"palette":"?","empty":{"color":[1,2,3]}}"#;
        let retouched: Hexagons = serde_json::from_str(text).unwrap();
        let grid = retouched.settled().grid;
        assert_eq!((grid.size, grid.outline_width), (Some(15), 0.0));
    }

    /// Deux teintes se séparent à la moyenne, même quand un filtre la déplace.
    #[test]
    fn colors_follow_the_mean() {
        let columns = Columns::default();
        let rows: Vec<_> = (0..12).map(|rank| (rank % 3, "1")).collect();
        let mut list = points(&[&rows[..], &[(0, "9"), (0, "9"), (1, "9")]].concat());
        hexed(&columns, &mut list);
        list.set_palette(LAYER, Look::H3, "grenat-et-lagon".into(), false);
        let plan = Plan {
            method: Method::Deviation,
            ..Plan::default()
        };
        list.plan_hexagons(LAYER, plan);
        follow(&columns, &mut list);
        let mut fresh = known(&list).shades.clone();
        fresh.paint();
        assert_eq!(known(&list).shades.items, fresh.items);
        list.set_filter(LAYER, "pop", above(5.0));
        follow(&columns, &mut list);
        let mut fresh = known(&list).shades.clone();
        fresh.paint();
        assert_eq!(known(&list).shades.items, fresh.items);
    }
}
