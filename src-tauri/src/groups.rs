//! Groupes de couches : ordre, visibilité et aspect de la liste.
//!
//! La liste reste plate, de bas en haut, comme le dessin. Les couches d'un groupe s'y suivent
//! toujours : c'est ce que garantissent les fonctions ci-dessous. Un groupe sans couche disparaît.
//! Couches et groupes partagent les mêmes identifiants, jamais réutilisés.

use std::ops::Range;

use gisele_core::style::LayerStyle;
use serde::Serialize;

use crate::layers::{LayerInfo, LayerList};
use crate::map_view::Placed;

#[derive(Debug, Clone, Serialize)]
pub struct LayerGroup {
    pub id: u32,
    pub name: String,
    /// Caché, il cache toutes ses couches, qui gardent leur propre réglage.
    pub visible: bool,
    /// Déplié dans le panneau.
    pub open: bool,
}

impl LayerList {
    pub fn rank(&self, id: u32) -> Option<usize> {
        self.layers.iter().position(|layer| layer.id == id)
    }

    fn group_mut(&mut self, id: u32) -> Option<&mut LayerGroup> {
        self.groups.iter_mut().find(|group| group.id == id)
    }

    /// Rangs des couches d'un groupe.
    fn members(&self, group: u32) -> Option<Range<usize>> {
        let inside = |layer: &LayerInfo| layer.group == Some(group);
        let start = self.layers.iter().position(inside)?;
        let end = self.layers.iter().rposition(inside)? + 1;
        Some(start..end)
    }

    /// Ce que la carte doit montrer, de bas en haut.
    pub fn placed(&self) -> Vec<Placed> {
        let hidden = |id| self.groups.iter().any(|g| g.id == id && !g.visible);
        let layers = self.layers.iter();
        let placed = layers.map(|layer| {
            let paint = layer.paint();
            Placed {
                id: layer.id,
                style: layer.plain_style(&paint),
                labels: layer.caption(&paint),
                paint,
                visible: layer.visible && !layer.group.is_some_and(hidden),
                opacity: layer.opacity,
                images: layer.images.as_ref().and_then(|own| own.online.clone()),
            }
        });
        placed.collect()
    }

    /// Ajoute une couche d'images sous les couches de données, et par-dessus les autres images : elle
    /// ne cache rien.
    pub fn add_images(&mut self, layer: LayerInfo) {
        let mut layers = self.layers.iter();
        let rank = layers.position(|layer| layer.images.is_none());
        let rank = rank.unwrap_or(self.layers.len());
        // Un groupe ne se coupe pas en deux.
        let group = self.layers.get(rank).and_then(|layer| layer.group);
        let inside = |layer: &LayerInfo| group.is_some() && layer.group == group;
        let rank = self.layers.iter().position(inside).unwrap_or(rank);
        self.layers.insert(rank, layer);
    }

    /// Renomme une couche ou un groupe. Un nom vide est ignoré : l'ancien reste.
    pub fn rename(&mut self, id: u32, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        if let Some(rank) = self.rank(id) {
            self.layers[rank].name = name.to_owned();
        } else if let Some(group) = self.group_mut(id) {
            group.name = name.to_owned();
        }
    }

    /// Montre ou cache une couche ou un groupe.
    pub fn set_visible(&mut self, id: u32, visible: bool) {
        if let Some(rank) = self.rank(id) {
            self.layers[rank].visible = visible;
        } else if let Some(group) = self.group_mut(id) {
            group.visible = visible;
        }
    }

    pub fn set_opacity(&mut self, id: u32, opacity: u8) {
        if let Some(rank) = self.rank(id) {
            self.layers[rank].opacity = opacity.min(100);
        }
    }

    pub fn set_style(&mut self, id: u32, style: LayerStyle) {
        if let Some(rank) = self.rank(id) {
            self.layers[rank].style = style.settled();
        }
    }

    /// Déplie ou replie un groupe, ou la légende d'une couche.
    pub fn set_open(&mut self, id: u32, open: bool) {
        if let Some(rank) = self.rank(id) {
            self.layers[rank].open = open;
        } else if let Some(group) = self.group_mut(id) {
            group.open = open;
        }
    }

    /// Place la copie juste au-dessus de l'original, dans le même groupe. Faux si la couche
    /// n'existe plus.
    pub fn duplicate(&mut self, id: u32, copy: u32, name: String) -> bool {
        let Some(rank) = self.rank(id) else {
            return false;
        };
        let mut layer = self.layers[rank].clone();
        layer.id = copy;
        layer.name = name;
        self.layers.insert(rank + 1, layer);
        true
    }

    /// Retire des couches, ou des groupes avec leurs couches. Renvoie les couches retirées.
    pub fn remove_all(&mut self, ids: &[u32]) -> Vec<u32> {
        ids.iter().flat_map(|id| self.remove(*id)).collect()
    }

    /// Retire une couche, ou un groupe avec ses couches. Renvoie les couches retirées. Leurs
    /// tableaux restent.
    pub fn remove(&mut self, id: u32) -> Vec<u32> {
        let goes = |layer: &LayerInfo| layer.id == id || layer.group == Some(id);
        let Some(place) = self.layers.iter().position(goes) else {
            return Vec::new();
        };
        let gone: Vec<_> = self.layers.extract_if(.., |layer| goes(layer)).collect();
        self.forget_empty();
        for join in gone.iter().flat_map(|layer| &layer.joins) {
            self.release(join.table, place);
        }
        let gone: Vec<u32> = gone.iter().map(|layer| layer.id).collect();
        self.forget_tables(&gone);
        gone
    }

    /// Déplace une couche. `to` : rang voulu, compté une fois la couche retirée ; il est ramené
    /// dans le groupe demandé, ou hors de tout groupe.
    pub fn move_layer(&mut self, id: u32, group: Option<u32>, to: usize) {
        let Some(from) = self.rank(id) else {
            return;
        };
        let group = group.filter(|id| self.groups.iter().any(|group| group.id == *id));
        let mut layer = self.layers.remove(from);
        layer.group = group;
        let to = match group.and_then(|group| self.members(group)) {
            Some(members) => to.clamp(members.start, members.end),
            None => self.outside(to),
        };
        self.layers.insert(to, layer);
        self.forget_empty();
    }

    /// Déplace un groupe entier. `to` : rang de sa couche du bas, compté une fois le groupe retiré.
    pub fn move_group(&mut self, id: u32, to: usize) {
        let Some(members) = self.members(id) else {
            return;
        };
        let layers: Vec<_> = self.layers.drain(members).collect();
        let to = self.outside(to);
        self.layers.splice(to..to, layers);
    }

    /// Met une couche en haut d'un groupe existant, qui se déplie.
    pub fn join(&mut self, id: u32, group: u32) {
        self.set_open(group, true);
        self.move_layer(id, Some(group), usize::MAX);
    }

    /// Crée un groupe autour d'une couche, à sa place. Faux si la couche n'existe plus.
    pub fn wrap(&mut self, id: u32, group: u32, name: String) -> bool {
        let Some(rank) = self.rank(id) else {
            return false;
        };
        self.move_layer(id, None, rank);
        self.groups.push(LayerGroup {
            id: group,
            name,
            visible: true,
            open: true,
        });
        let layers = self.layers.iter_mut();
        for layer in layers.filter(|layer| layer.id == id) {
            layer.group = Some(group);
        }
        true
    }

    /// Défait un groupe. Ses couches restent en place ; celles d'un groupe caché restent cachées.
    pub fn ungroup(&mut self, id: u32) {
        let visible = self.groups.iter().any(|g| g.id == id && g.visible);
        let layers = self.layers.iter_mut();
        for layer in layers.filter(|layer| layer.group == Some(id)) {
            layer.group = None;
            layer.visible &= visible;
        }
        self.forget_empty();
    }

    /// Rang le plus proche au-dessus de `to` qui ne coupe aucun groupe en deux.
    fn outside(&self, to: usize) -> usize {
        let to = to.min(self.layers.len());
        let around = to
            .checked_sub(1)
            .and_then(|below| self.layers.get(below))
            .zip(self.layers.get(to));
        let cut =
            around.and_then(|(below, above)| below.group.filter(|_| below.group == above.group));
        cut.and_then(|group| self.members(group))
            .map_or(to, |members| members.end)
    }

    pub fn forget_empty(&mut self) {
        let layers = &self.layers;
        self.groups
            .retain(|group| layers.iter().any(|layer| layer.group == Some(group.id)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layers::tests::list;
    use crate::services::Named;

    #[test]
    fn images_go_under_the_data() {
        let mut list = grouped();
        let mut add = |id: u32, name: &str| {
            let mut own = crate::services::world();
            own.name = name.into();
            list.add_images(LayerInfo::of_images(id, own));
            shape(&list)
        };
        assert_eq!(add(20, "x"), "xa(bc)d");
        // Par-dessus les images déjà là.
        assert_eq!(add(21, "y"), "xya(bc)d");
        // Un groupe tout en bas n'est pas coupé.
        list.remove(0);
        list.remove(20);
        list.remove(21);
        let own = crate::services::world();
        list.layers.insert(
            0,
            LayerInfo::of_images(
                22,
                Named {
                    name: "z".into(),
                    ..own.clone()
                },
            ),
        );
        list.join(22, 10);
        let before = shape(&list);
        list.add_images(LayerInfo::of_images(
            23,
            Named {
                name: "w".into(),
                ..own
            },
        ));
        let after = shape(&list);
        assert_eq!(after.replace('w', ""), before);
        assert_eq!(after.matches('(').count(), 1, "{after}");
    }

    /// Liste de bas en haut : `a (b c) d`, le groupe portant le numéro 10.
    fn grouped() -> LayerList {
        let mut list = list(&["a", "b", "c", "d"]);
        assert!(list.wrap(1, 10, "groupe".into()));
        list.join(2, 10);
        assert_eq!(shape(&list), "a(bc)d");
        list
    }

    /// Ordre et groupes, de bas en haut.
    fn shape(list: &LayerList) -> String {
        let mut text = String::new();
        let mut last = None;
        for layer in &list.layers {
            if last.is_some() && last != layer.group {
                text.push(')');
            }
            if layer.group.is_some() && last != layer.group {
                text.push('(');
            }
            last = layer.group;
            text += &layer.name;
        }
        if last.is_some() {
            text.push(')');
        }
        text
    }

    #[test]
    fn a_layer_moves_up_and_down() {
        let moved = |id, to| {
            let mut list = list(&["a", "b", "c", "d"]);
            list.move_layer(id, None, to);
            shape(&list)
        };
        assert_eq!(moved(0, 2), "bcad", "vers le haut");
        assert_eq!(moved(3, 1), "adbc", "vers le bas");
        assert_eq!(moved(1, 1), "abcd", "sur place");
        assert_eq!(moved(0, 99), "bcda", "trop loin : en dernier");
        assert_eq!(moved(42, 0), "abcd", "absente");
    }

    #[test]
    fn layers_enter_and_leave_a_group() {
        let moved = |id, group, to| {
            let mut list = grouped();
            list.move_layer(id, group, to);
            shape(&list)
        };
        assert_eq!(moved(3, Some(10), 1), "a(dbc)", "en bas du groupe");
        assert_eq!(moved(3, Some(10), 2), "a(bdc)", "au milieu");
        assert_eq!(moved(3, Some(10), 0), "a(dbc)", "ramenée dans le groupe");
        assert_eq!(moved(0, Some(10), 99), "(bca)d", "ramenée dans le groupe");
        assert_eq!(moved(1, None, 0), "ba(c)d", "sortie par le bas");
        assert_eq!(moved(2, None, 2), "a(b)cd", "sortie par le haut");
        assert_eq!(moved(3, None, 2), "a(bc)d", "un groupe n'est jamais coupé");
        assert_eq!(moved(1, Some(10), 2), "a(cb)d", "déplacée dans son groupe");
        assert_eq!(moved(3, Some(42), 0), "da(bc)", "groupe disparu");
    }

    #[test]
    fn a_group_moves_as_one_piece() {
        let mut list = grouped();
        list.move_group(10, 0);
        assert_eq!(shape(&list), "(bc)ad");
        list.move_group(10, 99);
        assert_eq!(shape(&list), "ad(bc)");
        list.wrap(0, 11, "autre".into());
        list.join(3, 11);
        assert_eq!(shape(&list), "(ad)(bc)");
        list.move_group(10, 1);
        assert_eq!(shape(&list), "(ad)(bc)", "jamais dans un autre groupe");
        list.move_group(10, 0);
        assert_eq!(shape(&list), "(bc)(ad)");
        list.move_group(42, 0);
        assert_eq!(shape(&list), "(bc)(ad)", "groupe absent");
    }

    #[test]
    fn an_empty_group_disappears() {
        let mut list = grouped();
        list.move_layer(1, None, 0);
        assert_eq!(list.groups.len(), 1);
        assert_eq!(list.remove(2), [2]);
        assert!(list.groups.is_empty());

        // Seule dans son groupe, une couche peut en changer sans que rien ne se perde.
        let mut list = grouped();
        list.wrap(3, 11, "autre".into());
        list.join(3, 10);
        assert_eq!(shape(&list), "a(bcd)");
        assert_eq!(list.groups.len(), 1);
        list.wrap(2, 12, "encore".into());
        assert_eq!(shape(&list), "a(bd)(c)", "sortie de l'ancien groupe");
    }

    #[test]
    fn hiding_a_group_keeps_what_each_layer_had() {
        let visible = |list: &LayerList| -> Vec<bool> {
            list.placed().iter().map(|layer| layer.visible).collect()
        };
        let mut list = grouped();
        list.set_visible(1, false);
        list.set_visible(10, false);
        assert_eq!(visible(&list), [true, false, false, true]);
        assert!(list.layers[2].visible, "la couche garde son réglage");
        list.set_visible(10, true);
        assert_eq!(visible(&list), [true, false, true, true]);

        list.set_visible(10, false);
        list.ungroup(10);
        assert_eq!(shape(&list), "abcd");
        let shown = visible(&list);
        assert_eq!(shown, [true, false, false, true], "rien ne réapparaît");
    }

    #[test]
    fn a_group_goes_with_its_layers() {
        let mut list = grouped();
        assert_eq!(list.remove(10), [1, 2]);
        assert_eq!(shape(&list), "ad");
        assert!(list.groups.is_empty());
        assert!(list.remove(10).is_empty());
    }

    #[test]
    fn a_copy_sits_just_above_its_original() {
        let mut list = grouped();
        list.set_visible(2, false);
        list.set_opacity(2, 40);
        let style = LayerStyle::new([1, 2, 3]);
        list.set_style(2, style);
        assert!(list.duplicate(2, 7, "x".into()));
        assert_eq!(shape(&list), "a(bcx)d");
        let copy = &list.layers[3];
        assert_eq!((copy.id, copy.visible, copy.opacity), (7, false, 40));
        assert_eq!(copy.style, style);
        assert!(!list.duplicate(42, 8, "absente".into()));
        assert_eq!(list.layers.len(), 5);
    }

    #[test]
    fn a_style_from_the_interface_is_checked() {
        let mut list = list(&["a", "b"]);
        let style = LayerStyle {
            color: [200; 3],
            line_width: 500.0,
            ..list.layers[1].style
        };
        list.set_style(1, style);
        list.set_style(42, style);
        assert_eq!(list.layers[1].style, style.settled());
        assert_eq!(list.placed()[1].style, style.settled());
        assert_ne!(list.layers[0].style, list.layers[1].style);
    }

    #[test]
    fn a_blank_name_is_ignored() {
        let mut list = grouped();
        list.rename(1, "  routes ");
        list.rename(0, "   ");
        list.rename(10, " réseau ");
        list.rename(42, "absente");
        assert_eq!(list.layers[0].name, "a");
        assert_eq!(list.layers[1].name, "routes");
        assert_eq!(list.groups[0].name, "réseau");
    }
}
