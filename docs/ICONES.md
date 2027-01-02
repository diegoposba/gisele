# Icônes de Gisèle

Les 85 icônes sont dessinées et l'application les utilise. Ce document garde la liste et le rôle de chacune. Pour le reste, dans `design/icones/` :

- `catalogue.html` : les voir toutes, d'un double-clic
- `ICON_ART_DIRECTION.md` : comment les dessiner. Elle remplace les réglages de trait donnés ici auparavant (bouts droits, angles vifs) : les icônes ont des bouts ronds
- `README.md` : comment en ajouter ou en modifier une

`ui/src/Icon.svelte` les affiche à 20 px, à la couleur du texte voisin. Seule exception : `chevron-bas`, à 14 px au coin des raccourcis qui ouvrent un choix. Une icône demandée mais absente du dossier laisse un carré en pointillés.

## Liste

Priorité **A** : nécessaires en premier. **B** : peuvent suivre.

### Barre de raccourcis

Les 11 emplacements choisis par Diego en M2.2, dans l'ordre (le douzième, « Interroger une entité », est retiré en M2.9). Noms attendus par `ui/src/menus.ts` ; ceux qui figurent aussi plus bas sont la même icône.

| Emplacement | Fichier | Choix déroulés |
|---|---|---|
| Enregistrer | `projet-enregistrer` | |
| Ajouter une couche | `couche-ajouter` | |
| Navigation | `main` | |
| Sélectionner | `selectionner` | `selectionner`, `selection-inverser`, `selection-localisation`, `selection-vider` |
| Toolbox | `toolbox` | |
| Table d'attributs | `table` | `table`, `table-selection` |
| Ajouter à la carte | `dessin` | `dessin-pin`, `dessin-ligne`, `dessin-route`, `dessin-polygone`, `dessin-carre`, `dessin-cercle`, `dessin-texte` |
| Dashboards | `dashboards` | `dashboard-statistiques`, `dashboard-barres`, `dashboard-histogramme`, `dashboard-courbe` |
| Annuler | `annuler` | |
| Rétablir | `retablir` | |
| Rafraîchir | `actualiser` | |

S'y ajoutent `epingler`, au bout de la barre (et sur chaque connexion de la fenêtre Flux), et `options` (trois points) quand la fenêtre est trop étroite.

### M1, coquille de l'application

| Fichier | Rôle | Priorité |
|---|---|---|
| `zoom-avant` | Zoomer | A |
| `zoom-arriere` | Dézoomer | A |
| `cadrer` | Voir toutes les données | A |
| `nord` | Remettre le nord en haut (suit la rotation et l'inclinaison de la carte) | A |
| `vue-2d` | Vue à plat | A |
| `vue-3d` | Vue inclinée | A |
| `fermer` | Fermer un panneau | A |
| `agrandir` | Passer la table d'attributs du bas de la carte à une grande fenêtre | A |
| `reduire` | Remettre la table d'attributs en bas de la carte | A |
| `options` | Autres actions | A |
| `chevron-bas` | Déplier (tourné par le code dans les autres sens) | A |
| `rechercher` | Rechercher | A |
| `reglages` | Préférences | A |
| `succes` | Message de réussite | A |
| `alerte` | Avertissement | A |
| `erreur` | Erreur | A |
| `information` | Information | B |
| `theme-clair` | Passer en clair | B |
| `theme-sombre` | Passer en sombre | B |
| `langue` | Changer de langue | B |
| `panneau-replier` | Masquer le panneau | B |
| `aide` | Aide | B |

### M2, voir ses données

| Fichier | Rôle | Priorité |
|---|---|---|
| `couches` | Panneau des couches | A |
| `couche-ajouter` | Ajouter une couche | A |
| `oeil` | Couche ou catégorie visible | A |
| `oeil-barre` | Couche ou catégorie masquée | A |
| `poignee` | Déplacer une couche ou une catégorie dans la liste | A |
| `geometrie-point` | Couche de points | A |
| `geometrie-ligne` | Couche de lignes | A |
| `geometrie-polygone` | Couche de polygones | A |
| `supprimer` | Supprimer | A |
| `selectionner` | Outil de sélection | A |
| `identifier` | Interroger une entité ; dessinée, sans emploi depuis M2.9 | A |
| `geometrie-mixte` | Géométries mélangées | B |
| `tableau` | Tableau sans géométrie, un CSV par exemple ; à ne pas confondre avec `table` | B |
| `fond-de-carte` | Couche de fond | B |
| `fichier` | Fichier local | B |
| `dossier-ouvrir` | Ouvrir un fichier | B |
| `projet-nouveau` | Nouveau projet | B |
| `projet-enregistrer` | Enregistrer | B |
| `main` | Déplacer la carte | B |
| `selection-rectangle` | Sélectionner par rectangle | B |
| `selection-vider` | Tout désélectionner | B |
| `couche-cadrer` | Zoomer sur la couche | B |
| `renommer` | Renommer | B |
| `dupliquer` | Dupliquer | B |
| `opacite` | Opacité | B |
| `style` | Symbologie | B |
| `pipette` | Prendre une couleur à l'écran | B |
| `projection` | Système de coordonnées | B |
| `annuler` | Annuler | B |
| `retablir` | Rétablir | B |

### M3, explorer

| Fichier | Rôle | Priorité |
|---|---|---|
| `table` | Table attributaire | B |
| `filtrer` | Filtrer | B |
| `trier-croissant` | Tri croissant | B |
| `trier-decroissant` | Tri décroissant | B |
| `requete` | Requête | B |
| `jointure` | Relier un tableau à une couche | B |
| `colonne` | Choisir les colonnes | B |
| `etiquette` | Étiquettes | B |
| `flux` | Flux, services en ligne (XYZ, WMS, WMTS, WFS) | B |
| `catalogue` | Catalogue Géoplateforme | B |
| `actualiser` | Recharger | B |
| `hors-ligne` | Sans connexion | B |
| `copier` | Copier une valeur | B |
| `exporter` | Exporter | B |
| `lien-externe` | Ouvrir dans le navigateur | B |

Logo temporaire, dessiné par Diego : `design/gisele_logo.svg`. Il sert d'icône à l'application, dans la barre des tâches et la barre de titre. Le logo définitif est à prévoir avant la version 0.1. Pour en changer, remplacer ce fichier, lancer `pnpm tauri icon design/gisele_logo.svg -o target/logo`, puis copier `32x32.png`, `128x128.png`, `icon.ico` et `icon.icns` dans `src-tauri/icons/`.

Les icônes des outils de M4 à M7 s'ajouteront à l'approche de ces jalons.
