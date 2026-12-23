# Direction artistique

**État : le 23 décembre 2026, Diego a écarté Futaie et demandé un mélange d'Affleurement et d'Herbier. La planche fusionnée `design/gisele.html` attend sa validation.** Les design tokens (M1.4) suivront.

Les planches s'ouvrent d'un double-clic, sans connexion. `design/herbier.html` et `design/affleurement.html` restent là pour comparer.

## Direction en cours

Base **Affleurement** : angles vifs, Young Serif pour les titres, Bricolage Grotesque pour l'interface, B612 Mono pour les valeurs, composants, colonne de couleur des couches. À l'essai pour les panneaux : ombre très légère sans contour (demande de Diego, affichée par défaut) ou contour brun de 2 px sans ombre. Le bouton « Ombre / Contour » de la planche permet de comparer.

| Demande de Diego | Traduction |
|---|---|
| Panneaux flottants d'Herbier | Barre, couches, fiche et zoom posés à 16 px des bords |
| Palette Sauge d'Herbier | Ajoutée aux palettes séquentielles, à côté d'Ocre et de Marne |
| Pas de bleu pour la sélection | Contour sauge, et même sauge pour la rangée choisie dans la table |
| Barre orange trop agressive | Même couleur que les panneaux ; l'ocre ne sert plus qu'aux actions |
| Pas d'italique | Les légendes restent en Bricolage Grotesque droit, car ni elle ni Young Serif n'ont d'italique |

La sélection porte un liseré, clair en thème clair et foncé en thème sombre : elle reste visible même sur une carte en palette Sauge.

## Ce que disent les références

Relevé le 23 décembre 2026 en ouvrant les sites (polices et angles lus dans les pages), sauf mention contraire.

| Référence | Ce qui fonctionne | Pour Gisèle |
|---|---|---|
| **[Felt](https://felt.com)** (site public ; l'éditeur demande un compte, non vu) | Fond crème, grand titre à empattements, texte en Atlas Grotesk, coordonnées en chasse fixe, angles de 4 px, boutons noirs. L'illustration de carte porte la couleur, l'interface reste neutre. | Le contraste empattements et sans empattements, la chaleur du papier. S'en écarter par la couleur d'action et par le traitement des légendes. |
| **[ArcGIS Map Viewer](https://www.arcgis.com/apps/mapviewer/index.html)** | Deux barres verticales : à gauche, sombre, le contenu ; à droite, claire, les réglages. Avenir Next en 14 et 16 px, [angles de 0 à 4 px](https://developers.arcgis.com/calcite-design-system/foundations/tokens/reference/). | Séparer « ce que j'ai » de « ce que je règle ». Éviter les longues colonnes d'icônes sans texte. |
| **[Magrit](https://magrit.cnrs.fr/app/)** | Six volets dans l'ordre du travail, de l'import à l'export. Consigne de dépôt au centre de la carte. | Un parcours lisible et des états vides utiles. À éviter : Inter en très gras partout, qui met tout au même niveau. |
| **[QGIS](https://docs.qgis.org/latest/en/docs/user_manual/introduction/qgis_gui.html)** (captures de la documentation 3.44) | Tout est accessible, panneaux déplaçables, barre d'état riche : coordonnées, échelle, rotation, projection. | Garder la barre d'état. Ne pas reprendre les rangées de petites icônes multicolores. |
| **[Unigrid](https://www.nps.gov/subjects/hfc/a-brief-history-of-the-unigrid.htm)**, dépliants des parcs américains (Vignelli, 1977) | Une bande noire, une grille et peu de polices suffisent à faire reconnaître des centaines de dépliants. | Une signature forte et constante, le reste libre. Inspire Futaie. |
| **[Swisstopo](https://www.swisstopo.admin.ch/en/modernisation-of-the-national-maps-2001-2021)** (d'après ses textes ; carte non affichée lors de l'essai) | Lettres sans empattements, routes colorées selon leur importance, relief éclairé du nord-ouest. | La couleur sert à hiérarchiser. À reprendre pour les fonds et le relief en M5. |
| **[iA Writer](https://ia.net/fr/writer)** | Une seule famille de caractères, une seule couleur vive, celle du curseur. Le texte inactif s'estompe. | Une couleur d'action unique, le contenu avant l'outil. |

## Les trois directions proposées

| | Herbier | Affleurement | Futaie |
|---|---|---|---|
| Idée | Planche de botaniste | Carte géologique, carrières d'ocre | Panneaux en bois gravé des parcs |
| Couleur dominante | Sauge sur papier chaud | Ocre franc | Séquoia et sous-bois |
| Titres | Newsreader | Young Serif | National Park |
| Interface | Hanken Grotesk | Bricolage Grotesque | National Park |
| Valeurs | Reddit Mono | B612 Mono | Reddit Mono |
| Panneaux | Flottants, à 16 px des bords | Ancrés bord à bord | Ancrés sous une bande |
| Angles | 4, 6 et 10 px | 0 | 3 et 5 px |
| Profondeur | Une ombre courte | Aucune, filets bruns | Presque aucune |
| Signature | Légendes en italique | Colonne de couleur des couches | Bande séquoia |
| Point fort | Chaleureux, laisse vivre la carte | Très reconnaissable | Contemporain, solide |
| Risque | Voisin de Felt | L'ocre de l'interface concurrence les cartes ocre | Beaucoup de rouge à côté des messages d'erreur |

## Polices

Toutes sous licence SIL OFL 1.1, compatible avec la distribution dans une application MIT. Fichiers réduits au latin et licences dans `design/polices/`, 19 à 128 Ko chacun.

- Vérifié dans les fichiers : accents français, Œ, guillemets, chiffres de même largeur, signe moins, `°` `′` `″` pour les chasses fixes.
- Dans Hanken Grotesk, `′` et `″` manquent : les coordonnées passent toujours par la chasse fixe.
- L'espace fine insécable (U+202F) manque presque partout. Le système la remplace sans défaut visible sous Windows ; à revoir sur Mac.
- Dans B612 Mono, la virgule laisse un blanc visible : « 43, 9000 ».
- Écartées : Schibsted Grotesk (la virgule s'élargit avec les chiffres alignés), Source Code Pro et IBM Plex Mono (nom réservé, ce qui interdit d'en distribuer une version réduite sous le même nom).

## Couleurs

- Valeurs exactes dans `design/source/directions.mjs`, en OKLCH.
- `node design/source/verifier.mjs` contrôle les thèmes clair et sombre de chaque planche : 4,5:1 au moins pour le texte, 3:1 pour les contours de champs et la sélection.
- Palettes cartographiques : deux séquentielles, une divergente et une qualitative de huit teintes par direction. Le script simule les trois daltonismes (Machado, 2009) et mesure l'écart CIEDE2000 : 7 au moins entre classes voisines, 10 entre catégories.
- Ces palettes ne changent pas avec le thème, pour qu'une carte exportée reste identique.

## À savoir avant de choisir

- **Fond adouci.** Les planches atténuent les tuiles OSM, et les assombrissent en thème sombre, par un filtre de la page. Dans l'application, ce sera au moteur wgpu de le faire. Sans cela, le fond OSM d'origine, très vert, reste clair en thème sombre. La case « Teintes adoucies » montre la différence.
- **Étiquettes.** Les noms de villes font partie des tuiles, donc une couche opaque les recouvre. Les étiquettes de Gisèle arrivent en M3.3.
- Les données sont réelles : communes du Vaucluse (geo.api.gouv.fr) et fond © les contributeurs d'OpenStreetMap.

## Refaire les planches

```powershell
node design/source/planche.mjs
```
