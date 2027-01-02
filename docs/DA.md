# Direction artistique

**Direction retenue par Diego le 23 décembre 2026** : base Affleurement, avec des emprunts à Herbier. Futaie est écartée.

- Planche de référence : `design/gisele.html`, à ouvrir d'un double-clic, sans connexion.
- Design tokens : `design/tokens.css`.
- `design/herbier.html` et `design/affleurement.html` gardent la trace des deux sources.

## La direction

La franchise d'une carte géologique, posée légèrement sur le terrain.

- **Polices** : Young Serif pour les titres, Bricolage Grotesque pour l'interface, B612 Mono pour les coordonnées et les valeurs. Pas d'italique.
- **Formes** : angles vifs partout. Lignes de 1 px entre les rangées.
- **Panneaux** : flottants, à 16 px des bords de la carte, larges de 320 px. Une ombre très légère, sans contour.
- **Signature** : une colonne de couleur de 28 px, à gauche des couches, qui les empile comme des strates.
- **Ocre** : pour agir (boutons, cases, élément actif). Jamais en grand aplat : la barre supérieure a la couleur des panneaux.
- **Ocre clair** (`choix`, 0,89 / 0,075 / 82 en OKLCH) : la couche active et toute rangée sélectionnée, dans les listes comme dans la table. Choisi par Diego en M2.2, à la place de la sauge prévue au départ (`selection-fond`, qui ne sert plus).
- **Rose vif** (`selection`, #e91e87, et `selection-contour`, #910e52) : l'entité choisie sur la carte, dans les deux thèmes. Choisi par Diego en M2.9, à la place du contour sauge à liseré prévu au départ : la couleur de l'entité change, sans gros contour ni couleur posée par-dessus la sienne.
- **Palettes cartographiques** : Ocre, Racine, Sauge, Marne, Braise et Lagune (séquentielles), Terre et ardoise, Grenat et lagon (divergentes), huit catégories (qualitative), et cinq grilles pour croiser deux nombres (bivariées), dont Ocre et ardoise au départ. Pour les heatmaps seulement, Spectre (bleu à rouge, adoucie) et Crépuscule (jaune à violet, pâle), choisies par Diego sur image.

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
- Dans B612 Mono, la virgule laisse un léger blanc : « 43, 9000 ». Accepté par Diego.
- En petit, le « = » de B612 Mono se lit comme un tiret, et ses parenthèses comme des crochets. Ces trois signes viennent de Reddit Mono, élargis à la même largeur (`design/source/tokens.mjs`). Le « = » a été signalé par Diego.
- Écartées : Schibsted Grotesk (la virgule s'élargit avec les chiffres alignés), Source Code Pro et IBM Plex Mono (nom réservé, ce qui interdit d'en distribuer une version réduite sous le même nom).

## Couleurs

- Valeurs exactes dans `design/source/directions.mjs`, en OKLCH.
- `node design/source/verifier.mjs` contrôle les thèmes clair et sombre de chaque planche : 4,5:1 au moins pour le texte, 3:1 pour les contours de champs et la sélection.
- Pour les palettes cartographiques, le script simule les trois daltonismes (Machado, 2009) et mesure l'écart CIEDE2000 : 7 au moins entre classes voisines, 10 entre catégories, 9 entre deux cases d'une grille bivariée, 7 avec le gris de « Sans valeur ».
- Quatre palettes de catégories, sans violet : Terroir (celle de la planche), Marché, plus vive, Lavis, plus douce, et Vitrail, plus profonde. Les trois dernières attendent l'avis de Diego. `design/palettes.json` est généré par `tokens.mjs`, avec la suite de chacune, jusqu'à 1 024 couleurs (`design/suites.json`, D033).
- Les deux palettes de heatmap font exception : leurs couleurs sont écrites en hexadécimal, mélangées en OKLab, et le script ne fait qu'indiquer leur écart. Dans Spectre, la clarté monte puis redescend, comme dans toute palette du bleu au rouge ; Crépuscule passe par le violet, à la demande de Diego.
- Ces palettes ne changent pas avec le thème, pour qu'une carte exportée reste identique.

## À savoir pour la suite

- **Organisation.** Menus, barre de raccourcis, clic droit et modaux : voir D015 dans `docs/DECISIONS.md`. Elle remplace les menus de la planche.
- **Fond de carte.** Toujours tout en bas du panneau Couches, hors de la liste. Un bouton à vignette carrée, à double contour, ouvre les fonds disponibles à droite du panneau, trois par rangée, sans case à cocher : on en choisit un, ou « Aucun fond ». Demande de Diego, elle remplace la case de la planche. Liste dans `ui/src/basemaps.ts`, avec les photos aériennes du monde. Ils s'alignent sur le bas du bouton, sans jamais passer sous la barre du haut. « Autre… » ouvre les flux ; le service choisi prend alors sa place parmi les fonds, tant qu'il est affiché. Ceux que l'utilisateur épingle y restent toujours. « Aucun fond » reste l'avant-dernier, juste avant « Autre… ». Une vignette qui ne vient pas laisse voir l'icône `flux`, et non un carré gris.
- **Flux.** « Ajouter un flux » : un bouton à lui dans le panneau Couches, à gauche de « Ajouter une couche », et une entrée sous « Couche » dans la barre de raccourcis. Demande de Diego. La fenêtre est large : la liste à gauche, l'aperçu de ce que l'on choisit à droite, une vraie image autour du centre de la carte. Une connexion s'écrit dans sa propre fenêtre, et sa clé se masque dans l'adresse dès qu'elle est collée. Un œil au bout du champ la montre, comme un mot de passe. Pas de phrase d'explication sous les champs. Au passage de la souris sur une connexion de la liste paraissent une corbeille, puis une épingle, qui reste visible une fois posée. La suppression se confirme dans la rangée même, sans ouvrir la connexion. Un service entier porte un chevron : un clic remplace la liste par ses couches, avec une flèche de retour et une recherche, où les flèches du clavier parcourent la liste. L'épingle se pose alors sur chaque couche.
- **Couche d'images.** Sa colonne montre un morceau de ses images. Sous son nom, le serveur, ou ce qui ne va pas, en couleur d'alerte.
- **OpenStreetMap, d'origine ou sombre.** Deux fonds, proposés l'un et l'autre dans les deux thèmes. Le moteur assombrit les tuiles avec les réglages de la planche (`TileFilter`, dans `gisele-render`). La version claire adoucie, et la case « Teintes adoucies » de la planche, ont disparu à la demande de Diego. Par défaut : d'origine en thème clair, sombre en thème sombre ; un choix fait à la main est gardé quand le thème change. La carte vide suit aussi le thème.
- **Dépôt de fichiers.** Pendant qu'on tient un fichier au-dessus de la carte, un voile ocre transparent (32 %) change sa teinte, seule exception à la règle des grands aplats. Le texte et son cadre en pointillés grossissent et rétrécissent ensemble, lentement (6 %, 1,6 s par sens). Mouvement coupé si le système demande moins d'animations. Demande de Diego.
- **Lecture d'un fichier.** Le même voile, avec trois points de 16 px au milieu, qui montent l'un après l'autre. Ronds comme les points de la carte, seule exception aux angles vifs. Si le système demande moins d'animations, ils pâlissent sans bouger. Demande de Diego.
- **Fermer.** Une croix de 28 px en haut à droite, partout la même (`CloseButton.svelte`). Une fenêtre n'a en bas que les boutons qui répondent à sa question. Demande de Diego.
- **Valeurs à écrire.** Une valeur en B612 Mono se réécrit au clic, sans changer d'aspect : seul un filet ocre la souligne pendant la saisie (`ValueField.svelte`). Demande de Diego.
- **Groupes et opacité.** La rangée d'un groupe prend la teinte `retrait`, qui se prolonge par une marge de 12 px à gauche de ses couches et un trait plein de 9 px en dessous : le groupe forme un cadre, et on voit si on dépose une couche dedans ou dehors. Le curseur d'opacité de la planche n'apparaît que sous la couche active, pour ne pas charger la liste. Une couche cachée par son groupe est estompée, comme une couche cachée, mais son œil garde son propre réglage.
- **Symbologie.** En haut à droite, dans la même colonne que les Préférences, qui restent au-dessus. La colonne s'arrête avant le zoom. Les huit couleurs par défaut, puis le sélecteur : carré des nuances et barre des teintes, à angles vifs, avec un même repère carré à bord blanc, visible sur toutes les couleurs. Les palettes progressives attendent les cartes thématiques.
- **Catégories.** En haut de la symbologie, trois menus : le type de représentation, le champ et la palette. Les types à venir y sont en gris. Le menu des palettes en montre une, en bande de huit couleurs, et les autres au clic. En dessous, une ligne par catégorie : les huit premières, puis « Afficher 143 de plus » ouvre la suite dans une liste qui défile à part, avec une recherche au-dessus. Au repos, on n'y voit que la poignée, la couleur et le nom ; l'œil vient sous la souris ou au clavier, et reste sur une catégorie cachée. La couleur ouvre un petit panneau, « Fond » et « Contour ». Demandes de Diego, validées.
- **Choroplèthe.** Mêmes menus, avec en plus « Diviser par » et la méthode. Le menu des palettes montre celles à une teinte, puis celles à deux, découpées en autant de bandes que de classes, ou en dégradé. L'histogramme n'a ni cadre ni grille : ses barres se touchent, aux couleurs de la carte, sous un contour fin qui garde visibles les classes claires. Une limite est un trait avec une petite poignée carrée, ocre quand on la tient ; sa valeur se lit au-dessus. En dessous, une ligne par classe, dont la limite haute se réécrit ; en continue, la bande du dégradé et ses bouts. Les limites sont dans la police de l'interface, chiffres alignés : la virgule de B612 Mono y laissait un trou.
- **Bivarié.** Un type à part, pour ne pas charger les choroplèthes (demande de Diego). Le panneau suit l'ordre de lecture : le premier champ avec sa méthode et son histogramme, le second, puis la grille, sa palette et ses cases. Chaque histogramme prend les couleurs de son côté de la grille, et ses limites se réécrivent dessous. Le losange garde la même taille en 2 × 2 et en 3 × 3 ; deux flèches fines longent ses côtés du bas, et les noms des champs restent à plat dessous. Une case cachée est vide et barrée. Cliquer sur une case ouvre son fond et son contour.
- **Taille.** Le panneau va du nombre à son aspect : champ, puis cercles (plus grande taille, opacité), couleur, contour, et enfin les polygones, cachés au départ (choix de Diego). Les cercles ont un contour clair, qui les sépare quand ils se chevauchent ; si leur couleur suit un champ, il est assorti à chacune, pour que les plus pâles se voient (choix de Diego). Dans la légende, trois cercles emboîtés posés sur la même base, aussi grands que sur la carte, avec leurs vraies couleurs ; un pointillé mène du haut de chacun à sa valeur, ronde. Pour des lignes, trois traits. « Valeurs positives » et « Valeurs négatives » n'apparaissent que si la couche a les deux. Quand la couleur suit un second champ, le panneau montre les réglages habituels de ce type, sans rien de nouveau à apprendre ; dans la légende, les cercles emboîtés deviennent gris et ses lignes viennent dessous, avec leur titre. Une valeur négative garde sa couleur, avec des hachures de la couleur du contour sur son cercle (demandes de Diego), ou un filet au milieu de son trait, foncé sur une couleur claire et clair sur une couleur foncée. En couleur unie, bleu pour les valeurs positives et rouge pour les négatives.
- **Heatmap.** Rien à choisir avant de voir la carte. Le panneau tient en cinq lignes : ce que l'on compte, le rayon et son unité au bout de la ligne, l'intensité, la palette, puis « Afficher les points », ou les polygones, décoché au départ ; coché, leurs réglages habituels viennent dessous. La valeur du rayon s'écrit sans unité, puisque le choix « px / m » est à côté. Dans la légende, le dégradé, de « Peu » à « Beaucoup », sous le titre « Densité », « Surface » ou le nom du champ.
- **Hexagones (H3).** Rien à choisir avant de voir la carte. Le panneau est celui d'une choroplèthe, avec deux ou trois lignes au-dessus de la méthode : ce que l'on compte, le calcul si c'est une valeur, et la taille. Le curseur va des petits aux grands hexagones, et leur largeur s'écrit en mètres ou en kilomètres ; « Suivre le zoom » est juste dessous, décoché. Suivent l'opacité et le contour des hexagones (85 % et 0,5 px au départ), puis « Afficher les points », ou les polygones, décoché. La légende finit par « Hexagones de 2,4 km ».
- **Hachures.** Sur les polygones, pour « Sans valeur » seulement : des traits fins à 45°, de la couleur du contour, posés sur le fond. Au départ pour le bivarié, une case à cocher ailleurs. La pastille de la légende les montre. Demande de Diego.
- **Légende.** Sous le nom de la couche et en retrait, pour montrer qu'elle en fait partie. Chaque catégorie y a sa pastille : un carré avec son contour, un trait ou un disque. La colonne de couleur de la couche la borde à gauche, avec ses premières couleurs en bandes, et l'ocre clair de la couche choisie la couvre aussi. Cinq catégories, puis « Afficher 146 de plus », et « Afficher moins » tout en bas une fois dépliée. Le chevron la replie. Titre et noms se réécrivent au clic, comme une valeur ; un nom effacé redevient celui d'origine. Demandes de Diego, validées.
- **Fiche d'une entité.** Accrochée au point cliqué par une petite pointe, au-dessus de lui ou en dessous selon la place, à la manière de Felt. Elle suit la carte, mais reste droite et à la même taille quand la carte tourne ou s'incline. Le nom de l'entité est en titre s'il y en a un, sinon celui de la couche. Sur la carte, l'entité devient rose vif et rien d'autre ne change : même taille, même transparence, donc un fond de carte aussi lisible qu'ailleurs. Un polygone prend un contour fin assorti, un point garde un contour blanc. Demandes de Diego.
- **Table d'attributs.** Un panneau en bas de la carte, entre ceux de gauche et de droite, dont le bord du haut se tire. En grand, la même table au milieu de la fenêtre, sur le voile des autres fenêtres, avec 56 px de carte tout autour. Le nom de la couche, suivi d'un petit chevron, déroule la liste des autres couches, chacune avec sa couleur ; elle s'ouvre du côté où il y a le plus de place. Demandes de Diego. Rangées de 28 px séparées par un filet, sans rayures ; nombres à droite et en B612 Mono, textes à gauche ; cases vides laissées vides. La rangée choisie est en ocre clair, son entité en rose vif sur la carte.
- **Tri et filtres.** Un clic sur un titre de colonne trie, et une petite flèche dit dans quel sens. L'entonnoir, toujours au bout du titre à droite, ne se montre que sous la souris ou au clavier, et reste visible, en ocre, quand la colonne est filtrée ; les nombres laissent sa place à droite pour rester alignés sous leur titre. Il ouvre un panneau de 288 px, du côté où il y a le plus de place. Demandes de Diego. « Garder / Écarter » et « Effacer » tiennent sur une ligne, en bas. La liste des valeurs se complète en défilant, sans rien annoncer. Le panneau ne rétrécit pas pendant une recherche, pour que rien ne bouge sous la souris. Ces icônes sont à 16 px, seule exception aux 20 px.
- **Requête.** Le bouton « Requête » de la table montre un champ sous son titre, ouvert d'office quand la couche a une requête ; il est alors en ocre, champ ouvert ou non. Le texte est en B612 Mono : colonnes en ocre foncé, valeurs en vert (`succes`), commandes en texte secondaire. Une liste propose la suite au curseur, du côté où il y a le plus de place, avec le nombre d'entités à droite des valeurs. Les opérateurs y sont sans explication : l'icône `information`, à gauche du champ, ouvre une fenêtre qui les explique tous, en deux colonnes et sans phrase. Le champ vide dit « Écrivez une requête… », sans exemple tiré d'une couche. Demandes de Diego. Entrée finit le mot commencé, ou applique la requête s'il est entier ; Tab accepte aussi, Échap ferme la liste. Une erreur ne se montre qu'une fois la requête appliquée : le mot en cause est souligné, et l'explication tient en une phrase sous le champ.
- **Tableau.** Un CSV a sa ligne parmi les couches, avec « Tableau, 167 lignes » dessous. La case de la couleur reste vide, et ouvre la table ; pas d'œil. « Réglages du tableau » est une fenêtre large : séparateur et encodage en haut, puis les huit premières lignes, et le type de chaque colonne sous son nom. Chaque choix se voit aussitôt, sans que la fenêtre change de hauteur ; rien ne change dans la table avant « Appliquer ».
- **Relier un tableau.** Même fenêtre large que les réglages du tableau, de même hauteur. En haut, un champ de chaque côté, déjà choisi si Gisèle en trouve deux qui se ressemblent. En dessous, à gauche, le bilan : entités reliées sur le total, doublons, champs vides, puis les valeurs absentes du tableau ; à droite, les colonnes à ajouter. Aucune entité reliée : le bilan passe dans la couleur d'alerte. « Délier » n'apparaît que si les deux le sont déjà.
- **Tableau relié.** Il quitte sa place dans la liste pour la rangée de sa couche, en dessous du nom : une seule ligne plus basse, l'icône de jointure, son nom et son nombre de lignes, sans bouton. La couleur de la couche court le long de lui. Tout passe par le clic droit. Relié à deux couches, il se voit dans les deux.
- **Placer un tableau.** Même fenêtre que pour relier : les deux champs en haut, le bilan à gauche. À droite, la recherche et la liste des systèmes de coordonnées, les probables d'abord ; celui qui servira est rappelé en face du titre. Deux champs inversés se signalent, avec « Inverser » dans la phrase. « Placer » ne s'allume qu'avec un système et au moins une ligne à placer ; « Revenir au tableau » n'apparaît que si la couche est déjà sur la carte.
- **Plusieurs couches.** Ctrl+clic (Cmd sur Mac) ajoute une couche à la sélection, ou l'en retire ; un clic simple revient à une seule. Toutes prennent l'ocre clair ; le curseur d'opacité reste sous la couche active, que montrent la symbologie et la table, pour que la liste ne bouge pas sous la souris. Le clic droit sur l'une d'elles garde le menu habituel, pour cette couche ; « Retirer les 3 couches » s'y ajoute, sous « Retirer la couche ». Annuler les ramène d'un coup. Demande de Diego.
- **Trouver au clavier.** Dans une liste ouverte, taper le début d'un nom mène à son entrée, sans accents ni majuscules ; Entrée la choisit. À défaut, le texte tapé est cherché au milieu des noms. Après une seconde sans rien taper, un autre mot commence. Demande de Diego pour les polices, valable pour toutes les listes.
- **Sous-menus.** Les choix d'une entrée (projets récents, groupes d'une couche) s'ouvrent à côté d'elle au survol, sans clic, à droite ou à gauche selon la place. Demande de Diego.
- **Projet.** Son nom est dans le titre de la fenêtre, avec une étoile s'il a changé. Les questions (modifications à enregistrer, fichiers introuvables) sont des fenêtres au milieu, sur le voile habituel, et un clic à côté ne les ferme pas. Une couche sans fichier garde sa couleur et son nom ; seul le texte en dessous le dit, dans la couleur d'alerte. Dans les menus, les raccourcis du clavier sont à droite, en texte secondaire.
- **Icônes.** Dessinées pour Gisèle, dans `design/icones/`, avec leur charte. Traits de 2 px à bouts ronds : la main dans les icônes, les angles vifs dans l'interface. Toujours à 20 px, à la couleur du texte voisin.
- **Nord.** Le bouton du nord, sous le zoom, tourne avec la carte et se couche avec elle en 3D, aux trois quarts de son angle : couché autant qu'elle, on ne lirait plus sa direction. Un clic remet le nord en haut sans changer l'inclinaison. Il remplace « Vue de départ ». Demande de Diego.
- **Drapeaux.** Les langues sont montrées par leur drapeau (`flag-icons`), seule exception à la règle des icônes propres à Gisèle. Demande de Diego.
- **Onglets de la symbologie.** « Symboles » et « Étiquettes », sous le nom de la couche, à parts égales. Celui qui est ouvert est en gras, sur une barre ocre de 3 px ; un filet court sous les deux. Il reste ouvert d'une couche à l'autre. Demande de Diego.
- **Étiquettes.** Encre `#33201a`, contour clair `#fffaf2` de 1,5 px, Bricolage Grotesque Moyen à 13 px : choisi par Diego, pour les deux thèmes, puisque la carte garde ses couleurs. « Afficher les étiquettes » est décoché au départ : les réglages se voient quand même, grisés, avec le champ des noms déjà choisi. Demande de Diego. Pour un point, la position « Par défaut » met le nom là où il y a de la place ; Diego a préféré ce mot à une explication. Quatre sections : Texte, Contour, Placement, et Affichage pour les zooms. Sur une ligne, le nom est posé dessus, suit sa courbe et n'est écrit qu'une fois : choix de Diego. Chaque police est écrite avec elle-même, dans la liste comme dans le champ, et chaque style aussi. Demande de Diego. Les polices de symboles, comme Wingdings, gardent celle de l'interface, sans quoi leur nom ne se lirait pas. Les noms de villes du fond de carte, eux, font partie des tuiles : une couche opaque les recouvre.
- Les données sont réelles : communes du Vaucluse (geo.api.gouv.fr) et fond © les contributeurs d'OpenStreetMap.

## Modifier la direction

Changer `design/source/directions.mjs`, puis contrôler et régénérer :

```powershell
node design/source/verifier.mjs
```

```powershell
node design/source/tokens.mjs
```

```powershell
node design/source/planche.mjs
```
