# Icônes à dessiner

Cahier des charges pour Illustrator. **Rien ne presse** : l'application utilise des carrés en pointillés en attendant. Le trait et les angles dépendent de la direction choisie ; le reste ne changera pas.

## Plan de travail

| Réglage | Valeur |
|---|---|
| Plan de travail | 20 × 20 px, un par icône |
| Zone de dessin | 16 × 16 px, centrée, soit 2 px de marge |
| Débord permis | 1 px pour les formes rondes ou pointues |
| Affichage | 20 px, sans réduction ; les écrans denses le doublent ou le triplent |
| Grille Illustrator | Pas de 1 px, 2 subdivisions, magnétisme activé |
| Couleur | Noir pur `#000000`, une seule, sans transparence |

Formes de départ, pour que toutes les icônes pèsent pareil : carré de 14 px, cercle de 16 px, rectangle de 16 × 12 px.

Avec un trait de 1,5 px, placer les tracés sur le quart de pixel (2,25 ou 2,75) pour qu'un bord au moins soit net. Avec un trait de 2 px, les placer sur le pixel entier.

## Trait selon la direction

| | Herbier | Affleurement | Futaie |
|---|---|---|---|
| Épaisseur | 1,5 px | 2 px | 1,75 px |
| Extrémités | Arrondies | Droites | Arrondies |
| Angles | Arrondis, rayon de 1,5 px | Vifs | Rayon de 1 px |
| Courbes | Souples, comme une tige | Rares, segments droits | Larges et simples |
| Aplats | Non | Oui, pour distinguer un plan | Oui, pour l'état actif |

À respecter partout : contour aligné au centre, même épaisseur dans toute l'icône, 2 px de vide au moins entre deux traits, 45° pour les obliques quand c'est possible.

Test simple : réduire l'icône à 20 px, plisser les yeux. Si deux icônes se confondent, en simplifier une.

## Export SVG

*Fichier > Exporter > Exporter pour les écrans*, format SVG :

- Style : **Attributs de présentation**
- Police : sans objet, vectoriser tout texte
- Images : aucune
- ID d'objet : **Minimal**
- Décimales : **2**
- Minifier : oui ; Responsive : non

Garder les traits en traits, ne pas les vectoriser : l'épaisseur restera réglable. Pas de masque, de dégradé, d'effet ni de groupe inutile. Un script remplacera le noir par la couleur du thème et vérifiera les fichiers.

## Nommage

`objet-action.svg`, en français, minuscules, sans accent, mots séparés par des tirets : `couche-ajouter.svg`. Une variante d'état se place à la fin : `oeil-barre.svg`. Dépôt dans `design/icones/`, avec le fichier source `design/icones/gisele-icones.ai`.

## Liste

Priorité **A** : nécessaires en premier. **B** : peuvent suivre. Total : 62, dont 25 en A.

### M1, coquille de l'application

| Fichier | Rôle | Priorité |
|---|---|---|
| `zoom-avant` | Zoomer | A |
| `zoom-arriere` | Dézoomer | A |
| `cadrer` | Voir toutes les données | A |
| `nord` | Remettre le nord en haut | A |
| `vue-2d` | Vue à plat | A |
| `vue-3d` | Vue inclinée | A |
| `fermer` | Fermer un panneau | A |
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
| `oeil` | Couche visible | A |
| `oeil-barre` | Couche masquée | A |
| `poignee` | Déplacer une couche dans la liste | A |
| `geometrie-point` | Couche de points | A |
| `geometrie-ligne` | Couche de lignes | A |
| `geometrie-polygone` | Couche de polygones | A |
| `supprimer` | Supprimer | A |
| `selectionner` | Outil de sélection | A |
| `identifier` | Interroger une entité | A |
| `geometrie-mixte` | Géométries mélangées | B |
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
| `colonne` | Choisir les colonnes | B |
| `etiquette` | Étiquettes | B |
| `flux` | Service en ligne (WMS, WMTS, WFS) | B |
| `catalogue` | Catalogue Géoplateforme | B |
| `actualiser` | Recharger | B |
| `hors-ligne` | Sans connexion | B |
| `copier` | Copier une valeur | B |
| `exporter` | Exporter | B |
| `lien-externe` | Ouvrir dans le navigateur | B |

Le logo et l'icône de l'application forment un travail à part, à prévoir avant la version 0.1. Les icônes des outils de M4 à M7 s'ajouteront à l'approche de ces jalons.
