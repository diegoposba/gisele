//! Filtres et requêtes des couches. Ils se posent tout de suite ; la table puis la carte les suivent, à l'écart
//! du fil principal. Les données de la couche ne changent pas : on retient seulement quelles
//! entités restent.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, Weak};

use gisele_core::layer::VectorData;
use gisele_io::{
    Attributes, ColumnSummary, ColumnValues, Filter, Query, QueryError, Rule, Value, keep,
    same_values,
};
use serde::ser::SerializeStruct;
use serde::{Serialize, Serializer};

use crate::bivariate::HiddenCells;
use crate::choropleth::{HiddenClasses, Numbers};
use crate::labels::Words;
use crate::layers::{LayerInfo, LayerList, LayerState, guard};

/// Colonnes gardées en mémoire, au plus.
const COLUMNS: usize = 8;
/// Valeurs proposées à la fois pour un filtre, au plus.
pub const VALUES: usize = 200;

/// Ce qui choisit les entités d'une couche. Une entité reste si elle passe tout.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Sieve {
    pub filters: Vec<Filter>,
    /// Requête, telle qu'elle est écrite.
    pub query: Option<String>,
}

static EMPTY: Sieve = Sieve {
    filters: Vec::new(),
    query: None,
};

impl Sieve {
    pub fn is_empty(&self) -> bool {
        *self == EMPTY
    }
}

/// Ce dont on tire les valeurs des entités d'une couche.
#[derive(Clone, Copy)]
pub struct Facts<'a> {
    pub attributes: &'a Arc<Attributes>,
    pub data: &'a Arc<VectorData>,
    /// Code EPSG de ses coordonnées.
    pub crs: u16,
}

/// Lignes de sa légende qu'une couche ne montre pas sur la carte.
#[derive(Debug, Clone)]
pub enum Hidden {
    /// Catégories, écrites comme un filtre.
    Values(Filter),
    Classes(HiddenClasses),
    /// Cases d'une choroplèthe bivariée.
    Cells(HiddenCells),
}

impl PartialEq for Hidden {
    /// Les mêmes catégories sont cachées, dans un ordre ou un autre.
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Values(a), Self::Values(b)) => {
                a.column == b.column
                    && match (&a.rule, &b.rule) {
                        (
                            Rule::Values { values, exclude },
                            Rule::Values {
                                values: others,
                                exclude: other,
                            },
                        ) => exclude == other && same_values(values, others),
                        (a, b) => a == b,
                    }
            }
            (Self::Classes(a), Self::Classes(b)) => a == b,
            (Self::Cells(a), Self::Cells(b)) => a == b,
            _ => false,
        }
    }
}

/// Condition laissée de côté, parce que le fichier a changé : ce qu'elle dit, et le code d'erreur.
pub type Lost = (String, &'static str);

/// Entités gardées par un tamis.
#[derive(Debug)]
pub struct Kept {
    /// Différent à chaque choix : l'interface sait que la table est à relire.
    turn: u32,
    sieve: Sieve,
    /// Lignes cachées de la légende, qui en ont retiré d'autres : voir [`LayerInfo::hidden`].
    hidden: Option<Hidden>,
    /// Attributs qui ont permis ce choix.
    attributes: Weak<Attributes>,
    /// Leurs rangs dans la couche, par ordre croissant.
    pub features: Vec<u32>,
}

impl Kept {
    fn new(sieve: Sieve, attributes: &Arc<Attributes>, features: Vec<u32>) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        Self {
            turn: NEXT.fetch_add(1, Ordering::Relaxed),
            sieve,
            hidden: None,
            attributes: Arc::downgrade(attributes),
            features,
        }
    }

    /// Le même choix, à garder tel quel avec d'autres attributs ou d'autres lignes cachées.
    pub fn moved(&self, attributes: &Arc<Attributes>, hidden: Option<Hidden>) -> Self {
        Self {
            hidden,
            ..Self::new(self.sieve.clone(), attributes, self.features.clone())
        }
    }
}

/// L'interface n'a besoin que de leur nombre.
impl Serialize for Kept {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut kept = serializer.serialize_struct("Kept", 2)?;
        kept.serialize_field("turn", &self.turn)?;
        kept.serialize_field("count", &self.features.len())?;
        kept.end()
    }
}

/// Écrit ce que l'interface en sait, ou rien.
pub fn write<T: Serialize, S: Serializer>(
    part: &Option<Arc<T>>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    part.as_deref().serialize(serializer)
}

/// Tamis dont vient un choix d'entités. Vide : toute la couche.
pub fn behind(kept: &Option<Arc<Kept>>) -> &Sieve {
    kept.as_ref().map_or(&EMPTY, |kept| &kept.sieve)
}

pub fn features(kept: &Option<Arc<Kept>>) -> Option<&[u32]> {
    kept.as_ref().map(|kept| kept.features.as_slice())
}

/// Les mêmes entités, même si leurs filtres diffèrent.
pub fn same_features(a: &Option<Arc<Kept>>, b: &Option<Arc<Kept>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a.features == b.features,
        (a, b) => a.is_none() && b.is_none(),
    }
}

struct Known {
    attributes: Weak<Attributes>,
    name: String,
    values: Arc<ColumnValues>,
}

/// Dernières colonnes lues : trier, filtrer et compter ne relisent pas le fichier à chaque clic.
/// « Rafraîchir » donne de nouveaux attributs à la couche, et donc de nouvelles colonnes.
#[derive(Default)]
pub struct Columns {
    known: Mutex<Vec<Known>>,
    /// Façon d'écrire les étiquettes dans la langue de l'interface.
    pub words: Mutex<Arc<Words>>,
    /// Derniers nombres calculés pour une choroplèthe.
    pub numbers: Mutex<Vec<Arc<Numbers>>>,
}

impl Columns {
    /// Une colonne entière. `None` : elle n'existe pas, ou plus.
    pub fn get(
        &self,
        attributes: &Arc<Attributes>,
        features: usize,
        name: &str,
    ) -> Result<Option<Arc<ColumnValues>>, &'static str> {
        // Une colonne de la couche ne change pas avec les tableaux qui lui sont reliés.
        let attributes = attributes.owner(name).unwrap_or(attributes);
        let place = |known: &Vec<Known>| {
            let mut known = known.iter();
            known.position(|known| {
                known.name == name && known.attributes.as_ptr() == Arc::as_ptr(attributes)
            })
        };
        let mut known = self.known.lock().unwrap();
        if let Some(rank) = place(&known) {
            let found = known.remove(rank);
            let values = found.values.clone();
            known.push(found);
            return Ok(Some(values));
        }
        // Lire peut être long : les autres colonnes restent disponibles.
        drop(known);
        let Some(values) = guard(|| attributes.column(name, features))? else {
            return Ok(None);
        };
        let values = Arc::new(values);
        let mut known = self.known.lock().unwrap();
        known.retain(|known| known.attributes.strong_count() > 0);
        if place(&known).is_none() {
            if known.len() == COLUMNS {
                known.remove(0);
            }
            known.push(Known {
                attributes: Arc::downgrade(attributes),
                name: name.to_owned(),
                values: values.clone(),
            });
        }
        Ok(Some(values))
    }

    /// Entités qui passent un tamis. `None` : il est vide, elles restent toutes. Un filtre dont la
    /// colonne n'existe plus, ou une requête qui ne se lit plus, est laissé de côté : voir `lost`.
    pub fn sift(
        &self,
        attributes: &Arc<Attributes>,
        features: usize,
        sieve: &Sieve,
        lost: &mut Vec<Lost>,
    ) -> Result<Option<Arc<Kept>>, &'static str> {
        if sieve.is_empty() {
            return Ok(None);
        }
        let mut columns = Vec::new();
        for filter in &sieve.filters {
            match self.get(attributes, features, &filter.column)? {
                Some(column) => columns.push((&filter.rule, column)),
                None => lost.push((filter.column.clone(), "filter_column")),
            }
        }
        let conditions = columns.iter().map(|(rule, column)| (*rule, &**column));
        let mut kept = keep(conditions, features);
        if let Some(text) = &sieve.query {
            match self.query(attributes, features, text) {
                Ok((query, values)) => {
                    let values: Vec<_> = values.iter().map(|values| &**values).collect();
                    query.sift(&values, &mut kept);
                }
                Err(Refusal::Query(_)) => lost.push((text.clone(), "query_lost")),
                Err(Refusal::File(code)) => return Err(code),
            }
        }
        Ok(Some(Arc::new(Kept::new(sieve.clone(), attributes, kept))))
    }

    /// Entités à dessiner : celles que gardent les filtres, sans celles que cache la légende.
    /// `None` : toutes. Un champ qui n'existe plus ne cache rien.
    pub fn hide(
        &self,
        facts: Facts,
        kept: &Option<Arc<Kept>>,
        hidden: Option<Hidden>,
    ) -> Result<Option<Arc<Kept>>, &'static str> {
        let count = facts.data.features;
        let mut left = match &hidden {
            None => return Ok(kept.clone()),
            Some(Hidden::Values(Filter { column, rule })) => {
                let column = self.get(facts.attributes, count, column)?;
                keep(column.iter().map(|column| (rule, &**column)), count)
            }
            Some(Hidden::Classes(classes)) => match self.numbers(facts, &classes.measure)? {
                Ok(numbers) => classes.left(&numbers.values),
                Err(_) => (0..count as u32).collect(),
            },
            Some(Hidden::Cells(cells)) => match self.both(facts, cells.measures.each_ref())? {
                Ok(numbers) => cells.left(&numbers),
                Err(_) => (0..count as u32).collect(),
            },
        };
        if let Some(kept) = kept {
            let mut among = vec![false; count];
            (kept.features.iter()).for_each(|feature| among[*feature as usize] = true);
            left.retain(|feature| among[*feature as usize]);
        }
        Ok(Some(Arc::new(Kept {
            hidden,
            ..Kept::new(behind(kept).clone(), facts.attributes, left)
        })))
    }

    /// Requête prête à être calculée, et les colonnes dont elle dépend.
    pub fn query(
        &self,
        attributes: &Arc<Attributes>,
        features: usize,
        text: &str,
    ) -> Result<(Query, Vec<Arc<ColumnValues>>), Refusal> {
        let known = guard(|| attributes.columns()).map_err(Refusal::File)?;
        let query = Query::read(text, &known).map_err(Refusal::Query)?;
        let mut values = Vec::new();
        for name in query.columns() {
            let column = self.get(attributes, features, name);
            values.push(
                column
                    .and_then(|c| c.ok_or("content"))
                    .map_err(Refusal::File)?,
            );
        }
        // Une colonne de textes ne répond ni oui ni non : il manque une comparaison.
        let answers = |name: &str| {
            let rank = query.columns().iter().position(|column| column == name)?;
            let mut distinct = values[rank].distinct().iter();
            Some(values[rank].numeric || !distinct.any(|value| matches!(value, Value::Text(_))))
        };
        match query.doubt(answers) {
            Some(error) => Err(Refusal::Query(error.clone())),
            None => Ok((query, values)),
        }
    }

    /// Ce qu'une colonne propose de filtrer, parmi les entités que garde le reste du tamis, ou
    /// parmi toutes (`whole`). `skip` : nombre de valeurs que l'interface a déjà.
    pub fn summary(
        &self,
        layer: &LayerInfo,
        column: &str,
        search: &str,
        skip: usize,
        whole: bool,
    ) -> Result<ColumnSummary, &'static str> {
        let (attributes, features) = (&layer.attributes, layer.data.features);
        let values = self.get(attributes, features, column)?.ok_or("content")?;
        let mut others = Sieve::default();
        if !whole {
            others.clone_from(&layer.sieve);
            others.filters.retain(|filter| filter.column != column);
        }
        let kept = self.sift(attributes, features, &others, &mut Vec::new())?;
        let kept = kept.as_ref().map(|kept| kept.features.as_slice());
        let page = skip..skip.saturating_add(VALUES);
        Ok(values.summary(kept, search, page))
    }
}

/// Pourquoi une requête ne se calcule pas.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Refusal {
    /// Elle est mal écrite.
    Query(QueryError),
    /// Le fichier ne se lit pas : code d'erreur.
    File(&'static str),
}

impl LayerInfo {
    pub fn facts(&self) -> Facts<'_> {
        Facts {
            attributes: &self.attributes,
            data: &self.data,
            crs: self.crs,
        }
    }

    /// La table et la carte montrent bien ce que garde son tamis.
    pub fn is_sifted(&self) -> bool {
        self.agrees(&self.kept) && self.is_drawn_right()
    }

    /// La carte montre ce que garde son tamis, sans ce que cache sa légende.
    fn is_drawn_right(&self) -> bool {
        let hidden = self.shown.as_ref().and_then(|shown| shown.hidden.clone());
        self.agrees(&self.shown) && hidden == self.hidden()
    }

    /// Ce que la carte peut montrer sans attendre : le choix le plus récent qu'elle connaisse.
    pub fn drawable(&self) -> Option<Arc<Kept>> {
        match self.hidden() {
            Some(_) => self.shown.clone(),
            None => self.kept.clone(),
        }
    }

    /// Ce choix est bien celui de ses filtres, d'après ses attributs actuels.
    pub fn agrees(&self, kept: &Option<Arc<Kept>>) -> bool {
        let current = |kept: &Arc<Kept>| kept.attributes.as_ptr() == Arc::as_ptr(&self.attributes);
        *behind(kept) == self.sieve && kept.as_ref().is_none_or(current)
    }

    /// Ses filtres attendent d'être suivis. Une couche à lire les suivra à ce moment-là.
    pub fn is_behind(&self) -> bool {
        self.state == LayerState::Ready && self.is_drawn() && !self.is_sifted()
    }
}

impl LayerList {
    /// Pose, change ou retire le filtre d'une colonne.
    pub fn set_filter(&mut self, id: u32, column: &str, rule: Option<Rule>) {
        let Some(rank) = self.rank(id) else {
            return;
        };
        let filters = &mut self.layers[rank].sieve.filters;
        let place = filters.iter().position(|filter| filter.column == column);
        match (place, rule.filter(|rule| !rule.is_idle())) {
            (Some(place), Some(rule)) => filters[place].rule = rule,
            (Some(place), None) => {
                filters.remove(place);
            }
            (None, Some(rule)) => filters.push(Filter {
                column: column.to_owned(),
                rule,
            }),
            (None, None) => {}
        }
    }

    /// Pose, change ou retire la requête d'une couche.
    pub fn set_query(&mut self, id: u32, query: Option<String>) {
        if let Some(rank) = self.rank(id) {
            self.layers[rank].sieve.query = query;
        }
    }

    /// Retire tous les filtres, et la requête.
    pub fn clear_filters(&mut self, id: u32) {
        if let Some(rank) = self.rank(id) {
            self.layers[rank].sieve = Sieve::default();
        }
    }
}

#[cfg(test)]
pub mod tests {
    use std::fs;

    use gisele_io::{Contents, Value, read_file};

    use super::*;
    use crate::layers::tests::list;

    fn town(name: &str) -> Rule {
        Rule::Values {
            values: vec![Value::Text(name.into())],
            exclude: false,
        }
    }

    /// Une liste dont la première couche a cinq entités et deux colonnes.
    pub fn towns() -> LayerList {
        let rows = [
            ("Bourges", "500"),
            ("Apt", "20"),
            ("Bourges", "null"),
            ("Eu", "7"),
            ("Bourges", "90"),
        ];
        let features = rows.map(|(town, area)| {
            format!(
                r#"{{"type":"Feature","properties":{{"commune":"{town}","surface":{area}}},"geometry":{{"type":"Point","coordinates":[2.0,47.0]}}}}"#
            )
        });
        holding(&features)
    }

    /// Une liste dont la première couche a ces entités, écrites en GeoJSON.
    pub fn holding(features: &[String]) -> LayerList {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.geojson");
        let features = features.join(",");
        let text = format!(r#"{{"type":"FeatureCollection","features":[{features}]}}"#);
        fs::write(&path, text).unwrap();
        let Contents::Layer(dataset) = read_file(&path).unwrap() else {
            panic!("une seule couche");
        };
        let mut list = list(&["a", "b"]);
        let layer = &mut list.layers[0];
        layer.features = dataset.data.features;
        layer.data = Arc::new(dataset.data);
        layer.own = dataset.attributes;
        layer.attributes = layer.own.clone();
        list
    }

    #[test]
    fn filters_of_a_layer_add_up() {
        let mut list = towns();
        let columns = Columns::default();
        let range = |min| Rule::Range {
            min: Some(min),
            max: None,
            empty: false,
        };
        let kept = |list: &LayerList| {
            let layer = &list.layers[0];
            let mut lost = Vec::new();
            let kept = columns
                .sift(&layer.attributes, layer.features, &layer.sieve, &mut lost)
                .unwrap();
            assert_eq!(*behind(&kept), layer.sieve);
            (features(&kept).map(<[u32]>::to_vec), lost)
        };
        assert_eq!(kept(&list), (None, vec![]));
        list.set_filter(0, "commune", Some(town("Bourges")));
        list.set_filter(0, "surface", Some(range(80.0)));
        assert_eq!(kept(&list).0, Some(vec![0, 4]));
        list.set_filter(0, "surface", Some(range(100.0)));
        assert_eq!(kept(&list).0, Some(vec![0]));
        assert_eq!(list.layers[0].sieve.filters.len(), 2);

        // Le choix proposé pour une colonne tient compte des autres filtres, pas du sien.
        let summary = |list: &LayerList, column| {
            let summary = columns
                .summary(&list.layers[0], column, "", 0, false)
                .unwrap();
            (summary.range, summary.empty, summary.values.len())
        };
        assert_eq!(summary(&list, "surface"), (Some([90.0, 500.0]), 1, 0));
        assert_eq!(summary(&list, "commune"), (None, 0, 1));

        // Une colonne disparue n'empêche pas les autres de compter.
        list.set_filter(0, "ancienne", Some(town("Apt")));
        assert_eq!(
            kept(&list),
            (Some(vec![0]), vec![("ancienne".into(), "filter_column")])
        );

        // Une condition qui garde tout revient à ne plus en avoir.
        let nothing = Rule::Values {
            values: Vec::new(),
            exclude: true,
        };
        list.set_filter(0, "commune", Some(nothing));
        list.set_filter(0, "ancienne", None);
        assert_eq!(kept(&list).0, Some(vec![0]));
        list.clear_filters(0);
        assert_eq!(kept(&list), (None, vec![]));
        list.set_filter(9, "commune", Some(town("Apt")));
    }

    #[test]
    fn a_query_adds_up_with_the_filters() {
        let mut list = towns();
        let columns = Columns::default();
        let kept = |list: &LayerList| {
            let layer = &list.layers[0];
            let mut lost = Vec::new();
            let kept = columns
                .sift(&layer.attributes, layer.features, &layer.sieve, &mut lost)
                .unwrap();
            assert_eq!(*behind(&kept), layer.sieve);
            (features(&kept).map(<[u32]>::to_vec), lost)
        };
        let query = |text: &str| Some(text.to_owned());
        list.set_query(0, query("commune = 'bourges' and surface > 80"));
        assert_eq!(kept(&list), (Some(vec![0, 4]), vec![]));
        let range = Rule::Range {
            min: None,
            max: Some(100.0),
            empty: false,
        };
        list.set_filter(0, "surface", Some(range));
        assert_eq!(kept(&list), (Some(vec![4]), vec![]));
        // Un filtre ne propose que ce que la requête garde ; la requête, tout ce qui existe.
        let found = |whole| {
            let summary = columns.summary(&list.layers[0], "commune", "", 0, whole);
            summary.unwrap().values.len()
        };
        assert_eq!((found(false), found(true)), (1, 3));
        // Le fichier a changé : la requête attend, le filtre compte encore.
        list.set_query(0, query("ancienne > 5"));
        let lost = vec![("ancienne > 5".into(), "query_lost")];
        assert_eq!(kept(&list), (Some(vec![1, 3, 4]), lost));
        list.clear_filters(0);
        assert_eq!(kept(&list), (None, vec![]));
        list.set_query(9, query("commune = 'Apt'"));
    }

    #[test]
    fn a_column_of_texts_is_not_an_answer() {
        let list = towns();
        let layer = &list.layers[0];
        let columns = Columns::default();
        let read = |text| columns.query(&layer.attributes, layer.features, text);
        let Err(Refusal::Query(error)) = read("surface > 5 and commune") else {
            panic!("il manque une comparaison");
        };
        assert_eq!((error.code, &*error.word), ("condition", "commune"));
        assert!(read("surface and commune = 'Apt'").is_ok());
    }

    /// L'interface lit ces champs par leur nom : ce test fige le contrat.
    #[test]
    fn a_refusal_matches_what_the_interface_reads() {
        let write = |refusal: &Refusal| serde_json::to_string(refusal).unwrap();
        let error = Query::read("surfce", &[]).unwrap_err();
        let expected = r#"{"code":"unknown_column","word":"surfce","start":0,"end":6}"#;
        assert_eq!(write(&Refusal::Query(error)), expected);
        assert_eq!(write(&Refusal::File("changed")), r#""changed""#);
    }

    /// L'interface lit ces champs par leur nom : ce test fige le contrat.
    #[test]
    fn what_is_kept_matches_what_the_interface_reads() {
        let [first, second] =
            [1, 2].map(|features| Kept::new(Sieve::default(), &Arc::default(), vec![0; features]));
        assert_ne!(first.turn, second.turn);
        let expected = format!(r#"{{"turn":{},"count":2}}"#, second.turn);
        assert_eq!(serde_json::to_string(&second).unwrap(), expected);
    }

    #[test]
    fn columns_are_read_once_and_only_a_few_are_kept() {
        let list = towns();
        let columns = Columns::default();
        let get = |layer: &LayerInfo, name| {
            columns
                .get(&layer.attributes, layer.features, name)
                .unwrap()
        };
        let first = get(&list.layers[0], "commune").unwrap();
        let again = get(&list.layers[0], "commune").unwrap();
        assert!(Arc::ptr_eq(&first, &again));
        assert!(get(&list.layers[0], "absente").is_none());
        // Un fichier relu a de nouveaux attributs.
        let others: Vec<_> = (0..COLUMNS).map(|_| towns()).collect();
        for other in &others {
            let other = get(&other.layers[0], "commune").unwrap();
            assert!(!Arc::ptr_eq(&first, &other));
        }
        assert_eq!(columns.known.lock().unwrap().len(), COLUMNS);
        drop(others);
        get(&list.layers[0], "surface");
        assert_eq!(columns.known.lock().unwrap().len(), 1, "couches retirées");
    }
}
