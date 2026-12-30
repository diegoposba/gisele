//! Tableaux reliés à des couches. Une couche retient avec qui et comment ; ses attributs suivent, à
//! l'écart du fil principal, quand le tableau est relu, filtré ou lu autrement.

use std::sync::{Arc, Weak};

use gisele_io::{Added, Attributes, Column, Joined, Relation, Value, suggest};
use serde::{Deserialize, Serialize};

use crate::filters::{Columns, Kept, Lost, features};
use crate::layers::{LayerInfo, LayerList, LayerState, guard, text};
use crate::table::shorten;

/// Valeurs sans correspondance montrées, au plus.
const ALONE: usize = 500;

/// Ce qui relie un tableau à une couche.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Junction {
    /// Colonne de la couche.
    pub field: String,
    /// Colonne du tableau qui lui correspond.
    pub key: String,
    /// Colonnes du tableau à ajouter. `None` : toutes, sauf `key`.
    pub columns: Option<Vec<String>>,
}

/// Tableau relié à une couche.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Join {
    /// Sa couche dans la liste.
    pub table: u32,
    #[serde(flatten)]
    pub how: Junction,
}

/// D'où viennent les attributs d'une couche : de quoi savoir s'ils sont à refaire.
#[derive(Debug, Clone, Default)]
pub struct Basis {
    own: Weak<Attributes>,
    tables: Vec<(Join, Weak<Attributes>, Weak<Kept>)>,
    /// Colonnes ajoutées, et leur tableau.
    added: Vec<(u32, Added)>,
}

impl PartialEq for Basis {
    fn eq(&self, other: &Self) -> bool {
        let same = |((a, attributes, kept), (b, others, choice)): (&(_, _, _), &(_, _, _))| {
            a == b && Weak::ptr_eq(attributes, others) && Weak::ptr_eq(kept, choice)
        };
        Weak::ptr_eq(&self.own, &other.own)
            && self.tables.len() == other.tables.len()
            && self.tables.iter().zip(&other.tables).all(same)
    }
}

/// Ce qui attend dans la liste, à faire dans cet ordre.
#[derive(Debug)]
pub enum Late<'a> {
    /// Les attributs de cette couche ne suivent plus ses tableaux.
    Join(&'a LayerInfo),
    /// Ses entités ne sont pas rangées dans ses catégories ou ses classes.
    Shading(&'a LayerInfo),
    /// La table ou la carte ne suit plus ses filtres.
    Sieve(&'a LayerInfo),
    /// Ses cercles ou sa densité ne suivent plus ses attributs, ses filtres ou la projection.
    Arrangement(&'a LayerInfo),
    /// Le texte de ses étiquettes n'est pas lu.
    Lettering(&'a LayerInfo),
    /// Ses étiquettes ne sont pas placées sur la carte.
    Anchoring(&'a LayerInfo),
}

impl LayerList {
    fn layer(&self, id: u32) -> Option<&LayerInfo> {
        self.layers.iter().find(|layer| layer.id == id)
    }

    /// D'où devraient venir les attributs d'une couche, si `own` sont les siens.
    fn basis(&self, layer: &LayerInfo, own: &Arc<Attributes>) -> Basis {
        let tables = layer.joins.iter().map(|join| {
            let table = self.layer(join.table);
            let attributes = table.map(|table| Arc::downgrade(&table.attributes));
            let kept = table.and_then(|table| table.kept.as_ref().map(Arc::downgrade));
            (
                join.clone(),
                attributes.unwrap_or_default(),
                kept.unwrap_or_default(),
            )
        });
        Basis {
            own: Arc::downgrade(own),
            tables: tables.collect(),
            added: Vec::new(),
        }
    }

    fn is_joined(&self, layer: &LayerInfo) -> bool {
        if layer.joins.is_empty() {
            Arc::ptr_eq(&layer.attributes, &layer.own)
        } else {
            layer.basis == self.basis(layer, &layer.own)
        }
    }

    /// Première chose en retard. Un tableau en train d'être lu ou filtré fait attendre ses couches.
    pub fn late(&self) -> Option<Late<'_>> {
        let settled = |join: &Join| {
            self.layer(join.table)
                .is_none_or(|table| table.state != LayerState::Loading && !table.is_behind())
        };
        let ready = |layer: &&LayerInfo| layer.state == LayerState::Ready && layer.is_drawn();
        let (joined, apart): (Vec<_>, Vec<_>) =
            (self.layers.iter().filter(ready)).partition(|layer| self.is_joined(layer));
        let mut apart = apart.into_iter();
        let join = apart.find(|layer| layer.joins.iter().all(settled));
        join.map(Late::Join).or_else(|| {
            let unsorted = joined.iter().find(|layer| layer.is_unshaded());
            let behind = || joined.iter().find(|layer| layer.is_behind());
            (unsorted.map(|layer| Late::Shading(layer)))
                .or_else(|| behind().map(|layer| Late::Sieve(layer)))
                .or_else(|| {
                    let mut layers = joined.iter();
                    let layer = layers.find(|layer| layer.is_unarranged());
                    layer.map(|layer| Late::Arrangement(layer))
                })
                .or_else(|| {
                    let mut layers = joined.iter();
                    let layer = layers.find(|layer| layer.is_unlettered());
                    layer.map(|layer| Late::Lettering(layer))
                })
                .or_else(|| {
                    let mut layers = joined.iter();
                    let layer = layers.find(|layer| layer.is_unanchored());
                    layer.map(|layer| Late::Anchoring(layer))
                })
        })
    }

    /// Relie un tableau à une couche, change la façon dont il l'est, ou le délie. Relié, il se
    /// montre dans la rangée de sa couche : il quitte son groupe, qui ne l'emporte donc pas.
    pub fn set_join(&mut self, id: u32, table: u32, how: Option<Junction>) {
        if (self.layer(table)).is_none_or(|table| table.kind.is_some() || table.id == id) {
            return;
        }
        let Some(rank) = self.rank(id).filter(|r| self.layers[*r].kind.is_some()) else {
            return;
        };
        let layer = &mut self.layers[rank];
        let stays = |added: &Added| match &how {
            Some(how) => how
                .columns
                .as_ref()
                .map_or(added.source != how.key, |c| c.contains(&added.source)),
            None => false,
        };
        layer.forget_columns(|from, added| from == table && !stays(added));
        let place = layer.joins.iter().position(|join| join.table == table);
        match (place, how) {
            (Some(place), Some(how)) => layer.joins[place].how = how,
            (Some(place), None) => {
                layer.joins.remove(place);
                self.release(table, rank);
            }
            (None, Some(how)) => {
                layer.joins.push(Join { table, how });
                if self.layer(table).is_some_and(|table| table.group.is_some()) {
                    self.move_layer(table, None, usize::MAX);
                }
            }
            (None, None) => {}
        }
    }

    /// Ce tableau est relié à une couche.
    pub fn is_used(&self, table: u32) -> bool {
        let mut joins = self.layers.iter().flat_map(|layer| &layer.joins);
        joins.any(|join| join.table == table)
    }

    /// Un tableau qu'une couche n'emploie plus reprend une rangée à lui, au rang de cette couche,
    /// sauf si une autre l'emploie encore.
    pub fn release(&mut self, table: u32, place: usize) {
        if let Some(rank) = self.rank(table).filter(|_| !self.is_used(table)) {
            self.move_layer(table, None, place - usize::from(rank < place));
        }
    }

    /// Des tableaux ont quitté la liste : leurs couches s'en passent.
    pub fn forget_tables(&mut self, gone: &[u32]) {
        for layer in &mut self.layers {
            layer.forget_columns(|from, _| gone.contains(&from));
            layer.joins.retain(|join| !gone.contains(&join.table));
        }
    }
}

impl LayerInfo {
    /// Retire les filtres et les catégories des colonnes ajoutées qui vont disparaître.
    fn forget_columns(&mut self, gone: impl Fn(u32, &Added) -> bool) {
        let added = self.basis.added.iter();
        let gone: Vec<_> = added.filter(|(from, added)| gone(*from, added)).collect();
        let stays = |column: &str| gone.iter().all(|(_, added)| added.name != column);
        let filters = &mut self.sieve.filters;
        filters.retain(|filter| stays(&filter.column));
        let names: Vec<_> = gone.iter().map(|(_, added)| added.name.clone()).collect();
        self.forget_fields(|field| !names.iter().any(|name| name == field));
    }

    /// Elle partage les attributs de l'autre, qu'elles aient ou non suivi leurs tableaux.
    pub fn same_joins(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.own, &other.own) && self.joins == other.joins
    }
}

impl Columns {
    /// Attributs d'une couche avec les colonnes de ses tableaux. `own` : ceux de son fichier, qui
    /// peut venir d'être relu. Une jointure devenue impossible est laissée de côté : voir `lost`.
    pub fn join(
        &self,
        list: &LayerList,
        layer: &LayerInfo,
        own: &Arc<Attributes>,
        features: usize,
        lost: &mut Vec<Lost>,
    ) -> (Arc<Attributes>, Basis) {
        let mut basis = list.basis(layer, own);
        let mut joined = Joined::new(own.clone());
        for Join { table: id, how } in &layer.joins {
            // Un tableau introuvable est déjà signalé.
            let Some(table) = list.layer(*id).filter(|table| table.is_drawn()) else {
                continue;
            };
            let added = self
                .relation(own, features, table, &how.field, &how.key)
                .and_then(|relation| {
                    let prefix = text(table.source.path.file_stem());
                    let (count, chosen) = (table.features, how.columns.as_deref());
                    guard(|| {
                        joined.add(
                            &table.attributes,
                            count,
                            relation,
                            &how.key,
                            chosen,
                            &prefix,
                        )
                    })
                });
            match added {
                Ok(added) => basis.added.extend(added.into_iter().map(|a| (*id, a))),
                Err(code) => lost.push((table.name.clone(), code)),
            }
        }
        let attributes = if basis.added.is_empty() && layer.joins.is_empty() {
            own.clone()
        } else {
            Arc::new(Attributes::Joined(joined))
        };
        (attributes, basis)
    }

    fn relation(
        &self,
        own: &Arc<Attributes>,
        count: usize,
        table: &LayerInfo,
        field: &str,
        key: &str,
    ) -> Result<Relation, &'static str> {
        let field = self.get(own, count, field)?.ok_or("join_column")?;
        let key = (self.get(&table.attributes, table.features, key)?).ok_or("join_column")?;
        Ok(Relation::new(&field, &key, features(&table.kept)))
    }
}

/// Champs entre lesquels choisir pour relier un tableau à une couche.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Fields {
    /// De la couche, puis du tableau.
    fields: Vec<Column>,
    keys: Vec<Column>,
    /// Les deux qui se correspondent sans doute. `None` : rien ne se ressemble.
    likely: Option<(String, String)>,
}

/// Ce que donneraient deux champs.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Trial {
    /// Entités de la couche, puis celles qui ont une ligne, un champ vide, ou plusieurs lignes.
    count: usize,
    linked: usize,
    empty: usize,
    repeated: usize,
    /// Valeurs qui ne sont pas dans le tableau : leur nombre, et les premières.
    absent: usize,
    alone: Vec<Value>,
}

/// Les deux couches d'une jointure, prêtes à être lues.
fn pair(list: &LayerList, id: u32, table: u32) -> Result<(&LayerInfo, &LayerInfo), &'static str> {
    let find = |id| list.layer(id).filter(|layer| layer.is_drawn());
    find(id).zip(find(table)).ok_or("content")
}

pub fn fields(list: &LayerList, id: u32, table: u32) -> Result<Fields, &'static str> {
    let (layer, table) = pair(list, id, table)?;
    Ok(Fields {
        fields: guard(|| layer.own.columns())?,
        keys: guard(|| table.attributes.columns())?,
        likely: guard(|| {
            suggest(
                (&layer.own, layer.features),
                (&table.attributes, table.features),
            )
        })?,
    })
}

pub fn try_join(
    columns: &Columns,
    list: &LayerList,
    id: u32,
    table: u32,
    field: &str,
    key: &str,
) -> Result<Trial, &'static str> {
    let (layer, table) = pair(list, id, table)?;
    let relation = columns.relation(&layer.own, layer.features, table, field, key)?;
    Ok(Trial {
        count: layer.features,
        linked: relation.linked,
        empty: relation.empty,
        repeated: relation.repeated,
        absent: relation.alone.len(),
        alone: (relation.alone.into_iter().take(ALONE))
            .map(shorten)
            .collect(),
    })
}

#[cfg(test)]
pub mod tests {
    use std::fs;
    use std::path::Path;
    use std::time::Instant;

    use gisele_io::{Contents, Rule, read_file};
    use tempfile::TempDir;

    use super::*;
    use crate::filters::tests::towns;
    use crate::history::History;

    /// Cinq entités, de trois communes : voir `towns`.
    const TOWN: u32 = 0;
    const TABLE: u32 = 7;

    fn read_table(layer: &mut LayerInfo, path: &Path) {
        let Contents::Layer(dataset) = read_file(path).unwrap() else {
            panic!("une seule couche");
        };
        layer.source.path = path.to_owned();
        (layer.kind, layer.crs) = (None, 4326);
        layer.features = dataset.data.features;
        layer.data = Arc::new(dataset.data);
        layer.own = dataset.attributes;
        layer.attributes = layer.own.clone();
    }

    /// Les communes, et un tableau qui en connaît deux, l'une deux fois.
    pub fn desk() -> (TempDir, LayerList) {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("population.csv");
        fs::write(
            &path,
            "nom;an;pop\nBOURGES;2020;64\nbourges;2010;66\nEu;2020;6\n",
        )
        .unwrap();
        let mut list = towns();
        assert!(list.duplicate(TOWN, TABLE, "Population".into()));
        let rank = list.rank(TABLE).unwrap();
        read_table(&mut list.layers[rank], &path);
        (folder, list)
    }

    pub fn how(columns: Option<&[&str]>) -> Junction {
        let columns = columns.map(|names| names.iter().map(|&name| name.into()).collect());
        Junction {
            field: "commune".into(),
            key: "nom".into(),
            columns,
        }
    }

    /// Fait ce qui attend, comme le fil qui suit les tableaux et les filtres. Compte les étapes.
    pub fn settle(columns: &Columns, list: &mut LayerList, lost: &mut Vec<Lost>) -> usize {
        for step in 0.. {
            assert!(step < 9, "il n'en finit pas");
            let sieved = match list.late() {
                None => return step,
                Some(Late::Join(layer)) => {
                    let (attributes, basis) =
                        columns.join(list, layer, &layer.own, layer.features, lost);
                    let rank = list.rank(layer.id).unwrap();
                    list.layers[rank].attributes = attributes;
                    list.layers[rank].basis = basis;
                    None
                }
                Some(Late::Shading(layer)) => {
                    let shading = columns.missing(layer).unwrap().unwrap();
                    let rank = list.rank(layer.id).unwrap();
                    list.layers[rank].shaded_by(&shading);
                    None
                }
                Some(Late::Arrangement(layer)) => {
                    let arranged = layer.arrange(&layer.shown, layer.index.projection);
                    let arranged = arranged.unwrap().unwrap();
                    let rank = list.rank(layer.id).unwrap();
                    list.layers[rank].arranged_by(&arranged);
                    None
                }
                Some(Late::Lettering(layer)) => {
                    let lettering = columns.lettering(layer).unwrap().unwrap();
                    let rank = list.rank(layer.id).unwrap();
                    list.layers[rank].lettered_by(&Arc::new(lettering));
                    None
                }
                Some(Late::Anchoring(layer)) => {
                    let anchored = layer.anchor().unwrap().unwrap();
                    let rank = list.rank(layer.id).unwrap();
                    list.layers[rank].anchored_by(&anchored);
                    None
                }
                Some(Late::Sieve(layer)) => {
                    let (attributes, features) = (&layer.attributes, layer.features);
                    let kept = columns.sift(attributes, features, &layer.sieve, lost);
                    let kept = kept.unwrap();
                    let shown = columns.hide(layer.facts(), &kept, layer.hidden());
                    Some((list.rank(layer.id).unwrap(), kept, shown.unwrap()))
                }
            };
            if let Some((rank, kept, shown)) = sieved {
                list.layers[rank].kept = kept;
                list.layers[rank].shown = shown;
            }
        }
        unreachable!()
    }

    fn names(layer: &LayerInfo) -> Vec<String> {
        let columns = layer.attributes.columns().unwrap().into_iter();
        columns.map(|column| column.name).collect()
    }

    fn values(columns: &Columns, layer: &LayerInfo, name: &str) -> Vec<Value> {
        let values = columns.get(&layer.attributes, layer.features, name);
        let values = values.unwrap().unwrap();
        let all = 0..layer.features;
        all.map(|feature| values.value(feature).clone()).collect()
    }

    fn one(name: &str) -> Rule {
        Rule::Values {
            values: vec![Value::Text(name.into())],
            exclude: false,
        }
    }

    const NONE: Value = Value::Empty;

    #[test]
    fn a_layer_follows_its_table() {
        let (_folder, mut list) = desk();
        let (columns, mut lost) = (Columns::default(), Vec::new());
        assert_eq!(settle(&columns, &mut list, &mut lost), 0);
        list.set_join(TOWN, TABLE, Some(how(None)));
        assert_eq!(settle(&columns, &mut list, &mut lost), 1);
        assert_eq!(names(&list.layers[0]), ["commune", "surface", "an", "pop"]);
        let n = Value::Number;
        let pop = |list: &LayerList| values(&columns, &list.layers[0], "pop");
        assert_eq!(pop(&list), [n(64.0), NONE, n(64.0), n(6.0), n(64.0)]);

        // Un filtre sur une colonne ajoutée, puis un autre sur le tableau : la première ligne qui
        // reste compte.
        let from = |min| Rule::Range {
            min: Some(min),
            max: None,
            empty: false,
        };
        list.set_filter(TOWN, "pop", Some(from(50.0)));
        settle(&columns, &mut list, &mut lost);
        assert_eq!(list.layers[0].kept.as_ref().unwrap().features, [0, 2, 4]);
        list.set_filter(TABLE, "nom", Some(one("bourges")));
        settle(&columns, &mut list, &mut lost);
        assert_eq!(pop(&list), [n(66.0), NONE, n(66.0), NONE, n(66.0)]);
        assert!(lost.is_empty());

        // Le tableau change de façon d'être lu : il fait attendre la couche.
        let rank = list.rank(TABLE).unwrap();
        list.layers[rank].state = LayerState::Loading;
        list.layers[rank].own = Arc::default();
        list.layers[rank].attributes = Arc::default();
        assert!(list.late().is_none());
        list.layers[rank].state = LayerState::Ready;
        list.clear_filters(TABLE);
        settle(&columns, &mut list, &mut lost);
        assert_eq!(names(&list.layers[0]), ["commune", "surface"]);
        let lost: Vec<_> = lost.iter().map(|(what, code)| (&**what, *code)).collect();
        // Le filtre reste posé : la colonne reviendra peut-être.
        assert_eq!(
            lost,
            [("Population", "join_column"), ("pop", "filter_column")]
        );
        assert_eq!(list.layers[0].sieve.filters.len(), 1);
    }

    #[test]
    fn a_join_is_changed_then_removed() {
        let (_folder, mut list) = desk();
        let (columns, mut lost) = (Columns::default(), Vec::new());
        list.set_join(TOWN, TABLE, Some(how(None)));
        settle(&columns, &mut list, &mut lost);
        for name in ["commune", "an", "pop"] {
            list.set_filter(TOWN, name, Some(one("a")));
        }
        settle(&columns, &mut list, &mut lost);
        let filtered = |list: &LayerList| {
            let filters = list.layer(TOWN).unwrap().sieve.filters.iter();
            let names: Vec<_> = filters.map(|filter| filter.column.clone()).collect();
            names
        };
        // Une colonne que l'on ne veut plus part avec son filtre.
        list.set_join(TOWN, TABLE, Some(how(Some(&["pop"]))));
        assert_eq!(filtered(&list), ["commune", "pop"]);
        assert_eq!(settle(&columns, &mut list, &mut lost), 1 + 1);
        assert_eq!(names(&list.layers[0]), ["commune", "surface", "pop"]);
        list.set_join(TOWN, TABLE, None);
        settle(&columns, &mut list, &mut lost);
        assert_eq!(filtered(&list), ["commune"]);
        let town = list.layer(TOWN).unwrap();
        assert!(Arc::ptr_eq(&town.own, &town.attributes));

        // Rien à relier : un tableau à lui-même, à un autre tableau, ou une couche à une autre.
        list.set_join(TABLE, TABLE, Some(how(None)));
        list.set_join(TABLE, TOWN, Some(how(None)));
        list.set_join(TOWN, TOWN, Some(how(None)));
        list.set_join(9, TABLE, Some(how(None)));
        assert!(list.layers.iter().all(|layer| layer.joins.is_empty()));
        assert!(lost.is_empty());
    }

    #[test]
    fn a_joined_table_has_no_place_of_its_own() {
        // Du bas vers le haut : le tableau, une route, puis les communes dans un groupe.
        let (_folder, mut list) = desk();
        list.layers
            .retain(|layer| [TOWN, TABLE].contains(&layer.id));
        list.move_layer(TABLE, None, 0);
        assert!(list.duplicate(TOWN, 3, "route".into()));
        list.move_layer(3, None, 1);
        assert!(list.wrap(TOWN, 10, "limites".into()));
        assert!(list.wrap(TABLE, 11, "tableaux".into()));
        let order = |list: &LayerList| {
            let layers = list.layers.iter();
            layers
                .map(|layer| (layer.id, layer.group))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            order(&list),
            [(TABLE, Some(11)), (3, None), (TOWN, Some(10))]
        );

        // Retirer son ancien groupe ne l'emporte plus.
        list.set_join(TOWN, TABLE, Some(how(None)));
        list.set_join(3, TABLE, Some(how(None)));
        assert_eq!(order(&list), [(3, None), (TOWN, Some(10)), (TABLE, None)]);
        assert_eq!(list.groups.len(), 1);
        // Relié ailleurs, il ne bouge pas. Sinon, il reprend sa rangée sous la couche.
        list.set_join(TOWN, TABLE, None);
        assert_eq!(order(&list), [(3, None), (TOWN, Some(10)), (TABLE, None)]);
        list.set_join(3, TABLE, None);
        assert_eq!(order(&list), [(TABLE, None), (3, None), (TOWN, Some(10))]);
        // Sans couper un groupe en deux.
        list.set_join(TOWN, TABLE, Some(how(None)));
        list.set_join(TOWN, TABLE, None);
        assert_eq!(order(&list), [(3, None), (TABLE, None), (TOWN, Some(10))]);
        // Sa couche retirée, il prend sa place.
        list.set_join(3, TABLE, Some(how(None)));
        list.move_layer(TABLE, None, usize::MAX);
        list.remove(3);
        assert_eq!(order(&list), [(TABLE, None), (TOWN, Some(10))]);
    }

    #[test]
    fn removing_a_table_is_undone_with_its_join() {
        let (_folder, mut list) = desk();
        let (columns, mut lost) = (Columns::default(), Vec::new());
        let mut history = History::default();
        history.record(&mut list, None, Instant::now(), |list| {
            list.set_join(TOWN, TABLE, Some(how(None)));
        });
        settle(&columns, &mut list, &mut lost);
        let table = list.layers[1].clone();
        history.record(&mut list, None, Instant::now(), |list| {
            list.remove(TABLE);
        });
        settle(&columns, &mut list, &mut lost);
        assert_eq!(names(&list.layers[0]).len(), 2);

        let then = history.step(true, &list).unwrap();
        list.restore(then);
        // Le tableau est à relire : la couche l'attend.
        assert_eq!(list.layers[1].state, LayerState::Loading);
        assert!(list.late().is_none());
        list.layers[1] = table;
        settle(&columns, &mut list, &mut lost);
        assert_eq!(names(&list.layers[0]).len(), 4);
        let then = history.step(true, &list).unwrap();
        list.restore(then);
        settle(&columns, &mut list, &mut lost);
        assert_eq!(names(&list.layers[0]).len(), 2);
        assert!(lost.is_empty());
    }

    /// L'interface lit ces champs par leur nom : ce test fige le contrat.
    #[test]
    fn a_trial_matches_what_the_interface_reads() {
        let (_folder, list) = desk();
        let found = fields(&list, TOWN, TABLE).unwrap();
        let expected = r#"{"fields":[{"name":"commune","numeric":false},{"name":"surface","numeric":true}],"keys":[{"name":"nom","numeric":false},{"name":"an","numeric":true},{"name":"pop","numeric":true}],"likely":["commune","nom"]}"#;
        assert_eq!(serde_json::to_string(&found).unwrap(), expected);
        let columns = Columns::default();
        let trial = try_join(&columns, &list, TOWN, TABLE, "commune", "nom").unwrap();
        let expected =
            r#"{"count":5,"linked":4,"empty":0,"repeated":3,"absent":1,"alone":["Apt"]}"#;
        assert_eq!(serde_json::to_string(&trial).unwrap(), expected);
        let refused = try_join(&columns, &list, TOWN, TABLE, "absente", "nom");
        assert_eq!(refused, Err("join_column"));
        assert_eq!(
            try_join(&columns, &list, 9, TABLE, "a", "b"),
            Err("content")
        );
    }
}
