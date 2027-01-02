# Journal des décisions

Format : contexte, options, décision, conséquences. Statut `proposée` tant que Diego n'a pas validé.

## D001. Moteur de rendu maison (validée, 2026-12-21)
- **Contexte** : le brief impose wgpu ; Galileo existe déjà.
- **Options** : dépendre de Galileo, le forker, écrire notre moteur.
- **Décision** : écrire notre moteur, Galileo servant de référence.
- **Conséquences** : plus de travail, mais maîtrise du Lambert 93, de la 3D et de l'export.

## D002. Windows et macOS seulement, Linux mis de côté (validée, 2026-12-21)
- **Contexte** : sous Linux, wgpu et la webview scintillent sur une même surface, sans correctif prévu.
- **Options** : webview transparente partout, plusieurs webviews, image recopiée.
- **Décision** : webview transparente sur surface directe, sous Windows et macOS. Linux est abandonné pour le moment.
- **Conséquences** : un seul chemin d'affichage, CI sur deux OS. La recopie d'image reste la piste si Linux revient, ou si l'essai Windows de M0.2 échoue.

## D003. Pas de GDAL dans le cœur (validée, 2026-12-21)
- **Contexte** : installation simple sur trois OS.
- **Options** : GDAL, geozero seul, crates dédiées.
- **Décision** : crates dédiées, geo et proj4rs.
- **Conséquences** : empaquetage simple, moins de formats, robustesse à prouver par des tests comparés à QGIS.

## D004. Svelte 5 et Paraglide (validée, 2026-12-21)
- **Contexte** : interface légère, bilingue, sans style imposé.
- **Options** : Svelte, Solid, React.
- **Décision** : Svelte 5 sans bibliothèque de composants, Paraglide pour les textes.
- **Conséquences** : tous les composants sont à dessiner, ce qui sert la DA.

## D005. Licence MIT (validée, 2026-12-21)
- **Contexte** : MIT ou Apache-2.0.
- **Décision** : MIT, choix de Diego.
- **Conséquences** : fichier LICENSE ; aucune dépendance GPL acceptée. Les dépendances Apache-2.0 restent utilisables, en conservant leurs mentions.

## D006. Dépôt public et installateurs non signés (validée, 2026-12-21)
- **Contexte** : projet gratuit, sans budget.
- **Décision** : dépôt GitHub public dès le début, installateurs non signés au départ.
- **Conséquences** : CI gratuite ; Windows et macOS affichent un avertissement, à expliquer dans une notice.

## D007. Licences acceptées pour les dépendances (validée, 2026-12-21)
- **Contexte** : Tauri amène cinq petites bibliothèques sous MPL-2.0 (`cssparser`, `selectors`, `option-ext`, etc.).
- **Options** : accepter la MPL-2.0, ou renoncer à Tauri.
- **Décision** : accepter la MPL-2.0 sans modifier ces bibliothèques. GPL, LGPL et AGPL restent refusées automatiquement en CI.
- **Conséquences** : leurs mentions de licence et l'adresse de leur code source devront accompagner les installateurs.

## D008. Superposition wgpu sous la webview : validée sous Windows (2026-12-21)
- **Contexte** : principal risque du projet (D002). Les sources se contredisaient pour Windows.
- **Essai** : fenêtre Tauri transparente, surface wgpu (DirectX 12) sur la fenêtre, webview transparente au-dessus. Rendu dans un fil dédié, uniquement à la demande.
- **Résultat** : le triangle est visible sous la page, le panneau reste net, pas de scintillement au redimensionnement selon l'essai de Diego. Moteur défini en pixels : aucune déformation une fois la fenêtre relâchée.
- **Conséquences** : on garde l'option A sans repli pour Windows. Reste à confirmer sous macOS (#6). Pendant le glissement du bord, Windows peut étirer brièvement la dernière image : à surveiller quand la carte bougera.

## D009. CI macOS sur Mac Intel (validée, 2026-12-22)
- **Contexte** : les machines Mac ARM de GitHub (`macos-latest`) restaient indisponibles et les jobs étaient annulés.
- **Décision** : `macos-15-intel`, avec une compilation croisée vers ARM.
- **Conséquences** : la compilation ARM est vérifiée, pas son exécution. L'image Intel est annoncée jusqu'en août 2027 : à revoir avant.

## D010. Tuiles raster : chargement, cache et règles d'OSM (validée, 2026-12-23)
- **Contexte** : OpenStreetMap impose une identification claire, un cache local et aucun préchargement.
- **Décision** : `reqwest` avec le chiffrement du système (rien de plus à compiler ni à livrer). Quatre requêtes simultanées au plus, uniquement pour les tuiles visibles. Cache disque de 500 Mo, durée fixée par le serveur (7 jours à défaut). Une tuile périmée s'affiche tout de suite, puis est revérifiée. Une tuile en échec n'est redemandée qu'après 20 secondes.
- **Conséquences** : les zones déjà vues restent visibles hors ligne, sans fonction de téléchargement de zone, qu'OSM interdit. L'adresse du service est dans le code : elle devra devenir un réglage, comme OSM le recommande.

## D011. Vue inclinée (validée, 2026-12-23)
- **Contexte** : une seule caméra pour la 2D et la 3D, sans saut à la bascule ni avalanche de tuiles vers l'horizon.
- **Décision** : inclinaison limitée à 60°. La perspective s'ouvre avec l'inclinaison ; à plat, la projection est exactement orthographique. Les tuiles sont choisies en découpant le monde en quatre, avec moins de détail au loin. Le fond est dessiné d'abord, sans profondeur ; les volumes utilisent le tampon de profondeur.
- **Conséquences** : l'horizon reste hors de l'écran, donc ni ciel ni brume à gérer. Aller au-delà de 60° les demanderait. Le relief devra écrire la profondeur du sol. Pas encore de lissage des bords des volumes (anticrénelage) : à trancher avant les vrais bâtiments.

## D012. Bilan de la preuve de concept (proposée, 2026-12-23)
- **Contexte** : vérifier qu'un moteur wgpu sous une interface web est assez rapide pour porter tout Gisèle. Seuils : 60 images par seconde, moins de 50 ms entre un geste et son image.
- **Mesures** : trajet automatique d'environ 31 secondes (déplacement, zoom, bascule 3D, rotation), version finale, fenêtre de 1600 × 1000 px.

| | Windows 11, AMD Radeon intégrée (DirectX 12), écran 60 Hz | macOS |
|---|---|---|
| Images par seconde | 60 | à mesurer |
| Image lente (1 sur 100) ; la pire | 19 ms ; 33 ms | |
| Délai geste-image ; cas lents (1 sur 100) | 34 ms ; 37 ms | |
| Temps de dessin | 1,5 ms | |
| Mémoire : application ; moteur web | 396 Mo ; 376 Mo | |

- **Décision** : continuer avec cette intégration. Sous macOS, elle reste à confirmer par l'essai prévu dans `docs/ESSAI_MAC.md`.
- **Contre-essai de Diego** (même PC, fenêtre agrandie de 1920 × 991 px, deux trajets) : 60 images par seconde, délai de 34 ms (36 ms dans les cas lents), pire image à 33 et 36 ms, 397 Mo pour l'application et 376 à 426 Mo pour le moteur web. Agrandir la fenêtre ne change rien.
- **Limites des mesures** : le délai va de l'interface à l'envoi de l'image. Il ne compte ni la souris, ni l'affichage par l'écran. La mémoire additionne des parties partagées entre programmes, donc surestime un peu.
- **Pièges** : session verrouillée, Windows ralentit l'affichage à environ 3 images par seconde ; ces mesures ne valent rien. Sur cinq trajets de suite, commencés session verrouillée, la mémoire de l'application s'est stabilisée à 690 Mo : pas de fuite, mais un niveau plus haut que d'habitude.
- **À surveiller** : la mémoire. Pistes si elle gêne : le réglage `MemoryHints::MemoryUsage` de wgpu, moins de tuiles gardées (400 aujourd'hui). La scène ne contient que des tuiles et neuf blocs : à remesurer avec de vraies données en M2.

## D013. Direction artistique (validée, 2026-12-23)
- **Contexte** : une identité reconnaissable, chaleureuse et terreuse, en clair et en sombre, qui laisse la carte au premier plan.
- **Options** : Herbier (sauge, proche de Felt), Affleurement (ocre, inspirée des cartes géologiques), Futaie (séquoia).
- **Décision** : base Affleurement, avec les panneaux flottants et les palettes Sauge et Racine d'Herbier. Détail dans `docs/DA.md`.
- **Conséquences** : les couleurs sont définies une seule fois, dans `design/source/directions.mjs`, d'où viennent les tokens et la planche. Les polices sont livrées avec l'application (SIL OFL). Le moteur devra savoir adoucir et assombrir le fond OSM, ce que la planche ne fait que simuler.

## D014. Teintes du fond de carte (validée, 2026-12-24)
- **Contexte** : le fond OSM, très vert, prend le pas sur les données et reste clair en thème sombre.
- **Options** : retoucher les tuiles à leur arrivée, ou régler les teintes au moment de dessiner.
- **Décision** : au moment de dessiner, dans le programme de la carte graphique. Trois nombres suffisent (saturation, facteur, décalage) pour reproduire les filtres de la planche.
- **Conséquences** : changer de thème ou de fond est immédiat, sans recharger ni garder deux versions des tuiles. Le cache contient les images d'origine. Ce réglage vaut pour les images ; les fonds vectoriels auront leurs propres styles clair et sombre.
- **Changé le 2027-01-02** : Diego ne veut plus de la version claire adoucie. Restent « D'origine » et « Sombre », proposés quel que soit le thème. Un projet qui portait l'ancien fond (`osm`) s'ouvre avec celui du thème.

## D015. Organisation de l'interface (validée, 2026-12-24)
- **Contexte** : les menus de la planche (Projet, Données, Analyse, Mise en page) n'étaient pas décidés. Diego reproche à QGIS trop de boutons et d'informations, et prend Felt comme modèle.
- **Options** : tout dans un panneau de droite propre à la couche ; des onglets par étape, comme Magrit ; l'organisation proposée par Diego, essayée sur une maquette.
- **Décision** : celle de Diego.
  - **Menus déroulants** dans la barre du haut, ouverts au survol : Projet, Couche, Sélection, Vue.
  - **Barre de raccourcis** plus étroite, cachée sous la barre du haut, dont un bord dépasse ; elle descend au survol. 12 emplacements en pointillés, en attendant les icônes de Diego. Elle est plus sombre que les panneaux en thème clair, plus claire en thème sombre, et ne recouvre ni le panneau Couches ni ceux de droite. Couleurs exactes à revoir.
  - **Clic droit sur une couche** : menu classique (zoomer, symbologie, table, exporter). Un clic simple n'ouvre pas de panneau, sauf sur la colonne de couleur (M2.8).
  - **Boîte à outils** en modal, avec recherche : taper au clavier hors d'un champ de texte suffit à l'ouvrir, comme dans FME. Elle a aussi son raccourci dans la barre.
  - **Réglages d'un outil** (tampon, intersection) : en modal aussi. À l'essai : un panneau à droite les remplacera si Diego n'est pas convaincu.
  - **Table attributaire** : sort du bas, sur la carte. Tout le reste s'ouvre en panneau.
- **Précisions de Diego** (même jour) :
  - Menus : court délai avant l'ouverture au survol, ouverture immédiate au clic.
  - Barre de raccourcis : on peut l'épingler pour la garder ouverte.
  - Petite fenêtre : le dernier emplacement devient un bouton à trois points, qui déroule vers le bas les icônes qui ne tiennent pas.
  - Panneaux de droite : les actions d'une couche passent par le clic droit, seule la symbologie ouvre un panneau. Préférences reste toujours en haut ; l'autre panneau descend quand elles s'ouvrent et remonte quand elles se ferment.
  - Mention d'OpenStreetMap : en petit dans le coin bas gauche de la carte, et non dans la barre du bas ni dans un panneau. Ses règles demandent qu'elle soit visible sans clic et acceptent la forme courte « © OpenStreetMap ».
  - Symbologie : panneau réduit, toujours ouvert en haut à droite (d'abord prévu en bas, où il aurait couvert le zoom), avec l'essentiel (couleur, contour). Plus tard, un petit bouton l'élargira sur la carte pour les réglages avancés ; détail à revoir en M2.8.
- **Contenu choisi par Diego en M2.2** (même jour). Liste exacte dans `ui/src/menus.ts`.
  - Quatre menus : Projet, Vue, Couche, Panneau. Panneau remplace Sélection : la sélection passe par la barre de raccourcis.
  - Barre, dans l'ordre : Enregistrer, Ajouter une couche, Navigation, Sélectionner, Interroger une entité, Toolbox, Table d'attributs, Ajouter à la carte, Dashboards, Revenir en arrière, Revenir en avant, Rafraîchir. Sélectionner, Table, Ajouter à la carte et Dashboards déroulent un choix.
  - Clic droit sur une couche : aussi Renommer, Copier, Dupliquer, Cacher, Ajouter à un groupe.
  - Une fonction pas encore écrite est grisée, à sa place définitive. Retirer une couche ne demande pas de confirmation : le fichier n'est pas touché.
  - Un clic sur une couche la choisit, en ocre clair : les menus Vue et Couche agissent sur elle.
  - L'ordre des couches se change en les glissant dans le panneau, ou au clavier avec Alt et les flèches. Le fond de carte reste toujours en dessous.
- **Retouches demandées par Diego après M2.4** (même jour).
  - La carte se cadre seulement sur les premières couches ouvertes. S'il y en a déjà une, la vue ne bouge pas : « Zoomer sur la couche » reste au clic droit. Corriger le système de coordonnées d'une couche cadre toujours la carte dessus, puisqu'elle change de place.
  - Un œil à droite de chaque couche la cache ou l'affiche, en plus du clic droit.
  - Langues : un drapeau à la place du nom, qui reste dans l'infobulle et pour les lecteurs d'écran. Dessins de `flag-icons` (MIT) ; seuls les deux utilisés sont livrés.
- **Conséquences** : les actions de la barre qui ne sont dans aucun menu devront se trouver dans la boîte à outils. Les lettres seules étant réservées à la recherche, les raccourcis clavier passent par Ctrl (Cmd sur Mac). Survol et clic droit doivent avoir un équivalent au clavier. Icônes de la barre : voir `docs/ICONES.md`.

## D016. Ordre des fonctions après M1 (validée, 2026-12-24)
- **Contexte** : Gisèle doit d'abord servir à explorer des données. Diego cite les fichiers vecteur, les flux, PostGIS, la table, les traitements simples, les cartes thématiques, les cartes de chaleur et l'export SVG. La lenteur est son premier reproche à QGIS.
- **Décision** : M2 ouvre et montre les données, avec l'essai de performance et la table en lecture avancés. M3 réunit exploration, cartes thématiques et flux. M4 réunit traitements, champs et lecture de PostGIS. La mise en page attend M6.
- **Conséquences** : la version 0.1 contiendra les cartes thématiques et l'export SVG. GeoServer passe par WMS, WMTS et WFS, sans travail propre. FlatGeobuf et GeoParquet sont repoussés.

## D017. Dessin des couches vecteur (proposée, 2026-12-24)
- **Contexte** : dessiner points, lignes et polygones avec précision partout sur Terre, sans figer la carte pendant la lecture.
- **Options** : pour la précision, des positions relatives à une tuile ou des entiers de 32 bits ; pour les lignes, un découpage en triangles par `lyon` ou un épaississement par la carte graphique.
- **Décision** : positions en entiers de 32 bits sur le carré du monde (un centimètre de précision) : la carte graphique en soustrait le centre de la vue sans erreur. Lignes et points sont épaissis par la carte graphique, donc de taille constante à l'écran et aux bords lisses. `earcut` découpe les polygones. `geojson` lit les fichiers. La fenêtre de choix vient de `rfd` : `tauri-plugin-dialog`, bâti dessus, demande Rust 1.94 ou entre en conflit avec notre version de Tauri.
- **Conséquences** : pas besoin de `lyon`. Une couche est envoyée en entier à la carte graphique, 256 Mo au plus par tampon ; le découpage en tuiles et les niveaux de détail viennent en M2.7. Attributs : voir D024. Systèmes de coordonnées : voir D018.

## D018. Systèmes de coordonnées (validée, 2026-12-24)
- **Contexte** : ouvrir des données dans les systèmes français, et afficher la carte en Web Mercator, en Lambert 93 ou en WGS 84, à la demande de Diego.
- **Options** : pour la carte, déformer les tuiles sur la carte graphique, ou les découper en facettes placées par le processeur ; pour le choix du système, un panneau ou un modal.
- **Décision** :
  - Calculs par `proj4rs`, table EPSG par `crs-definitions` (domaine public, licence CC0). Vérifiés contre PROJ 9 : moins d'un millimètre d'écart sur les communes du Vaucluse, en Lambert 93 et en CC44.
  - Un fichier est placé d'après le système qu'il déclare. S'il n'en déclare pas, il est lu en degrés si ses valeurs s'y prêtent. Sinon, ou si le système est inconnu, Gisèle le demande et propose les plus probables d'après les coordonnées.
  - Tuiles découpées en facettes, de 16 par côté aux petits zooms à 2 aux grands, pour un écart inférieur au pixel. Une seule façon de calculer, dans `gisele-core`, pour les tuiles, les couches et le curseur.
  - Choix en modal, préféré au panneau par Diego : celui de la carte s'ouvre depuis la barre du bas ou le menu Vue, celui d'une couche depuis le clic droit ou le menu Couche.
- **Conséquences** :
  - Le fond OSM est déformé hors Web Mercator : ses textes penchent un peu et sont moins nets.
  - En Lambert 93, la Terre se déploie en éventail autour du pôle Nord, ouvert au 180e méridien. Elle va jusqu'au cercle polaire antarctique : plus au sud, l'Antarctique prendrait plus de place que tout le reste. Une couche qui n'a rien d'autre y est signalée « Hors de la carte ». La première version s'arrêtait à l'équateur, ce qui gênait Diego.
  - Loin de la France, le Lambert 93 agrandit les distances : 1,3 fois à l'équateur, 1,9 fois à La Réunion ; la barre d'échelle en tient compte. Les tuiles, dessinées pour le Web Mercator, y sont encore plus étirées (deux fois, deux fois et demie) : elles sont prises plus détaillées pour rester nettes.
  - Lambert II étendu est décalé de quelques mètres, faute de la grille de l'IGN ; la fenêtre de choix le dit.
  - Les codes récents du RGF93 (v2 et v2b), absents de la table, sont ramenés à leur équivalent v1 : l'écart est de l'ordre du centimètre.
  - Gisèle garde en mémoire les coordonnées d'origine des couches, pour pouvoir les replacer. Le système de la carte n'est pas retenu d'une session à l'autre avant les projets (M2.11).

## D019. Lecture du GeoPackage (validée, 2026-12-24)
- **Contexte** : un GeoPackage est une base SQLite, qui peut contenir plusieurs couches. Essayé sur 50 fichiers réels de Diego.
- **Options** : la crate `gpkg`, abandonnée ; `geozero` pour les géométries ; `rusqlite` seul, avec notre propre lecture du WKB.
- **Décision** :
  - `rusqlite` (MIT), avec SQLite inclus. La lecture du WKB tient en un petit fichier de `gisele-io`, sans dépendance : elle comprend aussi l'écriture de PostGIS, pour M4.
  - Une seule couche : elle s'ouvre directement et prend le nom du fichier, souvent plus parlant que celui de la table. Plusieurs couches : une fenêtre demande lesquelles ouvrir. Tout est coché d'avance jusqu'à 10 couches, rien au-delà. Les polygones passent sous les lignes, et les lignes sous les points.
  - Système de coordonnées reconnu par son code EPSG ou, à défaut, par son nom officiel écrit en entier : QGIS écrit parfois « RGF93 Lambert 93 » sans code.
- **Conséquences** :
  - Vérifié contre la conversion de GDAL : 53 couches et 1,6 million de positions identiques.
  - Gisèle n'écrit jamais dans le fichier, ni à côté : un fichier laissé par QGIS en mode partagé (WAL) est lu sans créer de fichiers voisins.
  - Un système décrit sans code ni nom connu est demandé. Le reconnaître par ses paramètres viendra avec le Shapefile (M2.5), dont c'est le cas courant.
  - Les arcs de cercle ne sont pas dessinés : un message le dit. Les images et les tables sans géométrie sont ignorées.

## D020. Lecture du Shapefile et systèmes décrits sans code (validée, 2026-12-25)
- **Contexte** : un Shapefile tient en plusieurs fichiers voisins. Le `.prj` décrit le système de coordonnées, presque toujours sans code EPSG : 3 sur 18 dans les fichiers de Diego. ArcGIS, QGIS et GDAL n'écrivent pas les mêmes noms.
- **Options** : la crate `shapefile` ; `geozero`, qui s'appuie dessus ; notre propre lecture. Pour les systèmes : une liste de noms à tenir à jour, ou comparer les nombres de la description.
- **Décision** :
  - `shapefile` 0.9 (MIT), pour les géométries seulement. Les trous sont rattachés à leur contour par nous.
  - Seul le `.shp` est indispensable. Déposés avec lui, ses voisins (`.dbf`, `.shx`, `.prj`…) sont ignorés sans message. Un index `.shx` abîmé n'empêche pas l'ouverture.
  - Les objets marqués comme supprimés dans le `.dbf` ne sont pas affichés.
  - Un système sans code est reconnu par ses nombres : projection, paramètres, ellipsoïde, méridien d'origine. Le nom départage les systèmes équivalents. Vaut aussi pour le GeoPackage.
  - Pour un système ancien (NTF, ED50…), dont l'écart avec le WGS 84 peut dépasser 100 m, le nom doit confirmer. Dans le doute, Gisèle demande.
- **Conséquences** :
  - Lecture vérifiée contre GDAL sur 19 fichiers réels : 1,1 million d'objets et 14,1 millions de positions identiques, à deux éclats de surface nulle près.
  - Reconnaissance vérifiée sur 6 541 descriptions au format ArcGIS produites par GDAL. Sur les systèmes que Gisèle connaît, aucun n'est placé à plus de 2 m, et 4 % sont demandés, dont les anciens systèmes de Guadeloupe et de Martinique, qu'ArcGIS nomme autrement.
  - Hors de cette table, quatre systèmes rares sont confondus avec un voisin : les anciennes grilles polaires EASE-Grid (EPSG:3973 et 3974) et deux systèmes israéliens provisoires (EPSG:6989 et 6990).
  - Le fichier est lu en mémoire d'un coup : dix fois plus rapide que de suivre l'index sur le disque.
  - La lecture du Shapefile et la préparation des couches, pour tous les formats, se partagent les cœurs du processeur, sans dépendance de plus. En développement, les calculs sont compilés avec les optimisations (`Cargo.toml`). `parcelles.shp` (200 Mo, 690 890 parcelles, machine de Diego) s'ouvre en 2,5 s environ, contre près d'une minute en développement avant ce changement.
  - Reste à améliorer en M2.7, avec ce même fichier : 0,8 s pendant laquelle la carte se fige à l'envoi vers la carte graphique, 14 images par seconde quand toute la couche est à l'écran (60 sans elle), et 1 Go de mémoire.

## D021. Grosses couches : groupes, versions simplifiées, envoi par morceaux (validée, 2026-12-25)
- **Contexte** : avec `parcelles.shp` (690 890 parcelles), la carte tombait à 14 images par seconde quand toute la couche était à l'écran, et se figeait 0,8 s à la fin de l'ouverture (D020). Sur la carte graphique intégrée de Diego, le coût vient du nombre de traits et de triangles, pas des pixels.
- **Options** : des tuiles par niveau de zoom, comme les tuiles vectorielles, qui coupent les entités et multiplient les copies ; un maillage unique simplifié d'un bloc ; des groupes d'entités voisines, chacun en plusieurs versions.
- **Décision** :
  - La couche est découpée en groupes d'entités voisines (32 768 positions au plus, sauf entité plus grande). Seuls ceux qui sont à l'écran sont dessinés, chacun dans la version qui convient à son éloignement, en 3D aussi.
  - Une version simplifiée garde un sommet par case d'une grille, à sa vraie place, le même pour toutes les entités du groupe : les limites communes restent communes. Une parcelle plus petite qu'une case devient un point ou un trait, elle ne disparaît pas.
  - Les cases mesurent au plus un pixel de l'écran. Si l'image demande encore trop de travail, elles passent à 1,5, 2 puis 3 pixels.
  - Une limite commune à deux parcelles n'est dessinée qu'une fois.
  - L'envoi à la carte graphique prend au plus quelques millisecondes par image. La version la plus simple de chaque groupe part en premier : la couche apparaît en entier, puis se précise.
  - La mémoire graphique se réserve par petits blocs (réglage `MemoryUsage` de wgpu) : les gros blocs pris par défaut figeaient la carte 0,4 s.
  - Aucune dépendance de plus. Les données de la couche ne changent pas, seul le dessin est simplifié.
- **Conséquences**, mesurées dans la fenêtre avec `parcelles.shp`, machine de Diego, version finale :
  - 57 à 60 images par seconde à tous les zooms, en 2D et en 3D, contre 14 avant avec toute la couche à l'écran.
  - Ouverture en 1,8 s, et 2,7 s en développement. L'image la plus longue pendant l'ouverture dure 70 ms.
  - 720 Mo de mémoire avec la couche ouverte. Environ 1 Go en développement, comme avant.
  - Images comparées avant et après à six zooms et en 3D : pas de trou. Les limites communes sont un peu plus fines, puisqu'elles ne sont plus peintes deux fois.
  - Essayé aussi hors écran avec 700 000 points et 200 000 lignes de 40 sommets : 15 ms par image au plus.
  - Les sommets et les traits étant partagés entre entités, la carte graphique ne sait pas à quelle entité appartient un triangle. Il faudra l'ajouter pour les cartes thématiques.

## D022. Opacité et groupes de couches (validée, 2026-12-25)
- **Contexte** : une couche transparente dont les formes se chevauchent se fonce par endroits si chaque forme est rendue transparente. Et une liste de couches qui s'allonge doit se ranger.
- **Options** : pour l'opacité, multiplier celle de chaque forme, ou dessiner la couche à part puis la poser d'un bloc. Pour les groupes, un arbre de couches, ou une liste plate où chaque couche porte le numéro de son groupe.
- **Décision** :
  - Une couche transparente est dessinée dans une image à part, puis posée d'un bloc sur la carte. À 100 %, rien ne change ; à 0 %, elle n'est pas dessinée.
  - Essayé puis abandonné par Diego : ouvrir les polygones à 80 % avec ce même aspect, et les remplir complètement à 100 %.
  - L'opacité se règle par couche, pas par groupe.
  - La liste reste plate, dans l'ordre du dessin. Les couches d'un groupe s'y suivent toujours, ce que Rust garantit (`src-tauri/src/groups.rs`). Pas de groupe dans un groupe. Un groupe sans couche disparaît.
  - Cacher un groupe cache toutes ses couches, qui gardent leur propre réglage. Dégrouper un groupe caché laisse ses couches cachées.
  - À chaque changement, la carte reçoit l'ordre, la visibilité et l'opacité de toutes les couches d'un coup : un seul message, donc pas d'état qui diverge.
- **Conséquences** :
  - Mesuré en version finale, machine de Diego, avec les parcelles et les bâtiments du Cher (1,08 million de polygones) : 60 images par seconde avec les deux couches opaques, et 60 aussi avec les deux transparentes. Le délai entre le geste et l'image passe de 24 à 34 ms, sous le seuil de 50 ms.
  - Chaque couche transparente visible ajoute deux passes de dessin et partage une seule image à la taille de l'écran, libérée quand plus aucune couche n'est transparente.

## D023. Symbologie simple (validée, 2026-12-26)
- **Contexte** : régler l'aspect d'une couche sans quitter la carte des yeux, et sans la profusion de réglages de QGIS.
- **Options** : pour la couleur, le sélecteur du système ou le nôtre ; pour le contour des polygones, une couleur à part ou celle de la couche assombrie.
- **Décision** :
  - Un panneau en haut à droite, qui suit la couche choisie. Il s'ouvre par un bouton en haut du panneau Couches, par le clic droit, par les menus Couche et Panneau, ou d'un clic sur la colonne de couleur. Il ne montre que ce qui sert à la couche : intérieur et contour des polygones, trait des lignes, point et contour des points. Une couche de géométries mélangées montre tout.
  - Chaque réglage se voit tout de suite sur la carte. Il n'y a rien à valider ; un bouton rétablit l'aspect d'origine.
  - Couleurs : un sélecteur demandé par Diego (un carré pour la nuance, une barre pour la teinte), les huit couleurs par défaut des couches, et un code que l'on écrit dans le champ. La pipette du navigateur n'apparaît que là où elle existe, donc sans doute pas sur Mac. Le sélecteur du système change avec la machine.
  - Essayés puis retirés à la demande de Diego : un cercle colorimétrique, et les palettes progressives, qui ne servent qu'avec une discrétisation (M3).
  - Le contour des polygones suit la couleur de la couche, assombrie, tant qu'on n'en choisit pas une autre.
  - Deux opacités, avec l'accord de Diego : celle de l'intérieur des polygones, dans ce panneau, et celle de la couche entière, dans la liste.
  - Le style est un seul bloc de réglages (`LayerStyle`, dans `gisele-core`), envoyé en entier à chaque changement. Rust vérifie les bornes et calcule le contour assorti. Une copie de couche garde le style de l'original.
- **Conséquences** :
  - Un trait épais couvre bien plus de pixels qu'un trait fin. Avec les 690 890 parcelles et un contour de 10 px, le dessin montait à 32 ms. Le moteur compte maintenant la surface des traits et des points dans le travail d'une image, et accepte une version plus simple sous un trait épais. Mesuré hors fenêtre, en 1920 × 1080, sur la machine de Diego : 13 ms au plus en 2D comme en 3D, et 8 ms avec l'aspect d'origine. Au plus 1 % des pixels diffèrent nettement du dessin exact.
  - Pas de tirets, ni d'autres formes de points, ni de réglages avancés : le grand panneau prévu par D015 viendra avec les cartes thématiques (M3).

## D024. Sélection et attributs au clic (validée, 2026-12-26)
- **Contexte** : lire les attributs d'une entité doit être immédiat, même sur une couche de plusieurs centaines de milliers d'entités, et sans outil à choisir d'abord.
- **Options** : un outil « Interroger » dans la barre, ou le clic direct ; un panneau à droite, ou une fiche près du clic ; tous les attributs en mémoire, ou relus dans le fichier.
- **Décision** :
  - Un clic sur la carte suffit. Le bouton « Interroger une entité » quitte la barre de raccourcis, qui passe à 11 emplacements. Choix de Diego.
  - La fiche est accrochée au point cliqué, au-dessus ou en dessous, comme dans Felt, et suit la carte sans jamais tourner ni s'incliner. Demande de Diego, qui l'a préférée à un panneau à droite.
  - Seules les couches visibles répondent, celle du dessus d'abord. S'il y a plusieurs entités sous le clic, des flèches passent de l'une à l'autre. Un clic dans le vide, Échap ou la croix ferment la fiche ; cacher ou retirer la couche aussi.
  - L'entité choisie change de couleur, et rien d'autre : rose vif (#e91e87), avec un contour fin assorti (#910e52) pour un polygone et blanc pour un point. Demande de Diego, après deux essais : un épais contour sauge, puis un rose posé par-dessus, dont la transparence s'ajoutait à celle de la couche et cachait le fond.
  - Pour cela, le moteur découpe la forme de l'entité dans l'intérieur de sa couche (pochoir de la carte graphique), puis peint l'entité à cette place, avec la même opacité. Dans une couche sans intérieur, l'entité choisie en reçoit un à 30 %, sinon rien ne la montrerait.
  - Un polygone répond s'il contient le point cliqué. Sinon, comme pour les lignes et les points, l'entité doit être à 4 pixels au plus.
  - L'index de recherche est le découpage en groupes déjà fait pour le dessin (D021). La recherche se fait sur les géométries exactes, pas sur les versions simplifiées.
  - Les attributs d'un Shapefile ou d'un GeoPackage sont relus dans le fichier au moment du clic : une grosse couche ne prend pas plus de mémoire. Ceux d'un GeoJSON, que l'on ne peut pas relire par morceaux, restent en mémoire. Si le fichier a été déplacé ou modifié depuis l'ouverture, la fiche le dit au lieu de montrer les valeurs d'une autre entité.
  - Le `.dbf` est lu par notre propre code, d'après la description publique du format : seule la ligne utile est lue. Aucune dépendance de plus.
- **Conséquences** :
  - Mesuré avec les 690 890 parcelles, machine de Diego, version finale, hors fenêtre : environ 10 ms de recherche par clic, à tous les zooms, en 2D et en 3D, et moins de 2 ms pour lire les attributs. L'ouverture du fichier ne ralentit pas.
  - Montrer l'entité choisie ajoute 0,2 à 0,5 ms par image, avec les parcelles à tous les zooms, en 2D et en 3D.
  - Textes des Shapefile : UTF-8, Windows (Europe de l'Ouest) et ancien MS-DOS. Les autres alphabets, comme le cyrillique, s'affichent mal s'ils ne sont pas en UTF-8.
  - Une seule entité à la fois. La table et son lien avec la sélection viennent en M2.10, la modification des attributs en M4.5.

## D025. Table d'attributs (validée, 2026-12-27)
- **Contexte** : parcourir les attributs d'une couche, même de plusieurs centaines de milliers d'entités, sans attendre et sans perdre la carte de vue.
- **Options** : toute la largeur du bas, ou entre les panneaux ; une table seule, ou aussi une grande fenêtre ; toutes les rangées dans l'interface, ou seulement celles qui se voient ; une bibliothèque de table, ou notre propre composant.
- **Décision** :
  - La table sort du bas de la carte et prend la place entre les panneaux de gauche et de droite. Un bouton l'agrandit en une fenêtre au milieu, assez grande pour tout voir en gardant un peu de carte autour. Un autre choix, « Toutes » ou « Visibles », garde seulement les entités qui se voient sur la carte. Trois demandes de Diego.
  - Elle s'ouvre par le clic droit sur une couche, les menus Couche et Panneau et la barre de raccourcis. Elle montre la couche choisie dans la liste et la suit.
  - Son titre déroule la liste des couches, dans l'ordre du panneau Couches : on change de table sans quitter la grande fenêtre. La couche choisie change alors partout, panneau Couches et Symbologie compris. Demande de Diego.
  - Un clic sur une rangée choisit l'entité : même rose que d'un clic sur la carte (D024), sans la fiche, qui répéterait la rangée. La carte ne glisse que si l'entité ne se voit pas dans la partie libre de la carte. Un double-clic zoome dessus, et réduit la table si elle est en grand. Dans l'autre sens, un clic sur la carte fait défiler la table jusqu'à la rangée.
  - « Visibles » compte les entités dont une partie se voit là où aucun panneau ne couvre la carte, table comprise, en 2D comme en 3D. La liste se refait quand la carte s'arrête. Une couche cachée n'en a aucune.
  - Rust garde la liste des entités visibles et lit le fichier. L'interface ne demande que les rangées proches de celles qui se voient, par paquets de 100, et n'en garde que 4 000. Seules les rangées et les colonnes à l'écran existent dans la page.
  - Aucune bibliothèque de plus.
- **Conséquences** :
  - Mesuré avec les 690 890 parcelles, machine de Diego, version finale, hors fenêtre : 1,4 ms pour lire 100 rangées, au début comme à la fin du fichier ; de 7 à 190 ms pour trouver les entités visibles, selon le zoom.
  - En lecture seule : le tri et les filtres viennent en M3.1, la modification en M4.5. Une seule entité choisie à la fois.
  - Un texte de plus de 300 caractères est coupé dans la table. La fiche le montre en entier.
  - Zoomer sur une emprise très petite, comme une parcelle, va maintenant jusqu'au niveau 19 au lieu de 16. Un point seul reste à 16.
  - Au-delà d'environ un million de rangées, le défilement à la souris saute des rangées, faute de hauteur dans la page. Les flèches du clavier les atteignent toutes.

## D026. Projet (validée, 2026-12-27)
- **Contexte** : retrouver sa carte telle qu'on l'a laissée, même si les fichiers ont changé de place entre-temps.
- **Options** : copier les données dans le projet, ou retenir où elles sont ; un format binaire, ou un texte lisible ; refuser un projet incomplet, ou l'ouvrir sans les fichiers manquants.
- **Décision** :
  - Un projet est un fichier `.gisele`, en texte (JSON). Il retient les couches (fichier, nom, ordre, groupes, visibilité, opacité, symbologie, système de coordonnées) et la carte (fond, projection, position, zoom, inclinaison). Il ne contient aucune donnée. Le thème, la langue et les panneaux restent propres à la machine.
  - Chaque fichier est noté deux fois : par rapport au dossier du projet, puis en entier. Le premier chemin passe d'abord : un projet déplacé avec ses données ouvre les siennes, pas les anciennes. Le second sert quand le projet est déplacé seul.
  - Un fichier introuvable n'empêche pas d'ouvrir le reste. Ses couches gardent leur place, leur nom et leur symbologie. Une fenêtre les liste : on montre le nouvel emplacement de l'un, et Gisèle cherche les autres là où ils seraient si tout le dossier avait bougé, puis à côté de ce fichier. La même recherche se lance plus tard, au clic droit sur la couche.
  - Le nom du projet est dans le titre de la fenêtre, avec une étoile s'il a changé. Avant de le quitter, Gisèle demande : Enregistrer, Ne pas enregistrer ou Annuler. Bouger la carte ou replier un groupe n'est pas un changement.
  - « A changé » se décide en comparant la carte à ce qui est enregistré, sans drapeau à tenir à jour : revenir en arrière à la main efface l'étoile.
  - Menu Projet et clavier : Ctrl+N, Ctrl+O, Ctrl+S, Ctrl+Maj+S (Cmd sur Mac). Un `.gisele` déposé sur la fenêtre s'ouvre aussi. Les cinq derniers projets sont dans le menu, par leur nom seul ; le dossier ne s'ajoute que si deux projets portent le même. Choix de Diego.
  - « Fermer » laisse sa place à « Accueil », en tête du menu et grisé : une page d'accueil avec les projets viendra plus tard. Demande de Diego.
  - Le fichier porte un numéro de version. Une rubrique ajoutée plus tard reçoit une valeur par défaut, un projet plus récent que Gisèle est refusé avec un message clair. Un test garde un projet de la version 1, qui doit toujours s'ouvrir.
  - L'enregistrement passe par un brouillon, renommé à la fin : une coupure ne peut pas abîmer le projet déjà enregistré.
  - Aucune bibliothèque de plus.
- **Conséquences** :
  - Les données ne voyagent pas avec le projet : pour le donner à quelqu'un, il faut joindre le dossier des données. Le projet contient aussi le chemin complet des fichiers, donc souvent le nom de la session de l'ordinateur.
  - Les couches se relisent dans leurs fichiers à l'ouverture, une par une : la liste apparaît tout de suite, et chaque couche se dessine dès qu'elle est lue. Un fichier modifié entre-temps s'affiche avec son nouveau contenu.
  - Sur Mac, Cmd+Q pose aussi la question, mais pas « Quitter » dans le menu du Dock. À vérifier sur un Mac.
  - Pas d'enregistrement automatique. Ouvrir un projet par un double-clic dans l'explorateur attend le programme d'installation.

## D027. Retouches de M2 (validé, 2026-12-27)
- **Contexte** : liste de Diego après avoir tout essayé, avant de passer à M3.
- **Décision** :
  - Tout ce qui se ferme a la même croix en haut à droite : panneaux, messages, fenêtres. Elle remplace « Fermer », « Annuler » et « Plus tard ». Il ne reste en bas d'une fenêtre que les boutons qui répondent à sa question. Échap fait la même chose que la croix.
  - Une lecture qui dure montre trois points animés au milieu, sur le voile du dépôt de fichiers. Rien avant 0,3 seconde, pour ne pas clignoter avec les petits fichiers. La carte reste utilisable dessous. Les tuiles du fond ne comptent pas : elles se chargent sans arrêt.
  - Le thème est clair ou sombre, clair par défaut. Il ne suit plus celui du système.
  - La barre du bas donne X et Y en mètres en EPSG:3857 comme en Lambert 93, longitude et latitude en EPSG:4326. Sous la souris ou, quand elle quitte la carte, au centre de la partie visible.
  - Coordonnées, zoom, opacités, épaisseurs et tailles se réécrivent sur place : un clic, une valeur, Entrée. Échap ou un texte qui n'est pas un nombre rend l'ancienne valeur ; une valeur trop grande ou trop petite est ramenée à la limite. Virgule ou point, avec ou sans unité. Écrire une coordonnée amène cette valeur au centre de la partie visible, sans changer l'autre ni le zoom.
  - Symbologie et Table d'attributs quittent le menu Couche : elles sont déjà dans Panneau, au clic droit et dans la barre. « Copier » une couche disparaît, « Dupliquer » suffit.
  - Quand Préférences et Symbologie manquent de place, ce sont les Préférences qui rétrécissent.
  - **Annuler** (Ctrl+Z) et **Rétablir** (Ctrl+Y ou Ctrl+Maj+Z) remplacent « Revenir en arrière » et « Revenir en avant ». Cent actions, au plus. S'annule tout ce qu'un projet enregistre : ajouter, retirer, dupliquer, renommer, ranger, grouper, montrer ou cacher, opacité, symbologie, système d'une couche ou de la carte, fond. Ne s'annulent pas : bouger la carte, choisir une entité, replier un groupe. Ouvrir un autre projet vide l'historique.
  - Un curseur que l'on fait glisser compte pour une seule action, tant qu'il ne s'arrête pas plus de 0,8 seconde. Des fichiers ouverts ensemble aussi.
  - Dans un champ de texte, Ctrl+Z annule la frappe, comme partout ailleurs.
  - **Rafraîchir** (F5 ou Ctrl+R) relit les fichiers de toutes les couches, qui gardent leur aspect, leur ordre et leur nom. Un fichier disparu ouvre la fenêtre « Fichiers introuvables ». Un fichier abîmé, ou qu'un autre logiciel est en train d'écrire, laisse sa couche telle quelle, avec un message.
  - Une couche garde aussi le système de coordonnées choisi à la main, sauf si son fichier en annonce un autre qu'à la lecture précédente : il a été converti, et la couche le suit.
- **Conséquences** :
  - Qui avait gardé le thème « Système » passe en clair.
  - L'historique (`history.rs`) garde la liste d'avant chaque action, sans les données. Annuler le retrait d'une couche relit donc son fichier : quelques secondes pour 690 000 parcelles, mais la mémoire est rendue dès le retrait. Une copie encore sur la carte évite cette lecture.
  - Rafraîchir relit tout, même ce qui n'a pas changé : un Shapefile est fait de plusieurs fichiers, et leur date ne suffit pas à savoir lequel a bougé.

## D028. Types de représentation (validée, 2026-12-28)
- **Contexte** : M3 donne un aspect à chaque entité. Il faut savoir quels types proposer, et où, avant de construire la base commune.
- **Options** : quelques types pour toutes les couches, ou une liste propre à chaque géométrie.
- **Décision** de Diego : on choisit le type en haut du panneau Symbologie, parmi ceux qui conviennent à la couche.
  - Points : Simple, Catégories, Choroplèthe, Taille, Heatmap, H3.
  - Lignes : Simple, Catégories, Choroplèthe, Taille.
  - Polygones : Simple, Catégories, Choroplèthe simple ou bivariée, Taille. Pour la taille, Gisèle place elle-même un cercle au centre de chaque polygone.
  - Catégories et choroplèthes proposent des palettes adaptées à leur type.
  - Une choroplèthe demande le nombre de classes et la méthode : continue, Jenks, quantiles, intervalles égaux, manuelle, etc.
- **Conséquences** : M3 passe de dix à douze étapes (`docs/M3.md`), la bivariée et H3 étant nouvelles. Des palettes sont à créer, dont des grilles pour la bivariée. H3 demandera sans doute une bibliothèque de plus.

## D029. Tri, filtres et requête de la table (validée, 2026-12-29)
- **Contexte** : les attributs d'un Shapefile ou d'un GeoPackage restent dans le fichier (D024). Trier ou filtrer demande de connaître une colonne entière, et la carte doit montrer la même chose que la table.
- **Options** pour la carte : refaire le dessin avec les entités gardées, ou laisser la carte graphique les trier, ce qui arrive en M3.3.
- **Décision** :
  - Une colonne se lit en entier à la demande, et chaque valeur n'est gardée qu'une fois : les 286 communes du fichier tiennent en 286 textes et un numéro par parcelle. Les huit dernières colonnes lues restent en mémoire.
  - Le tri ne concerne que la table et ne s'enregistre pas. Les cases vides restent à la fin dans les deux sens, comme ce qui n'est pas un nombre dans une colonne de nombres. Une valeur se montre telle qu'elle est dans le fichier, même mal formée, comme le « . » écrit à la place d'une contenance dans certaines parcelles : Gisèle ne devine pas ce qu'elle veut dire, et la corriger viendra avec la modification des champs (M4.5). Choix de Diego.
  - Un filtre par colonne : des valeurs à garder ou à écarter, ou un minimum et un maximum, avec un choix pour les cases vides. Les filtres s'ajoutent. Ils s'annulent, s'enregistrent dans le projet et se réappliquent avec Rafraîchir.
  - Les valeurs d'un filtre arrivent par 200, au fil du défilement, et seules les lignes visibles sont dessinées. Ajouter les lignes sans cela prenait 0,2 s de plus par page à 10 000 lignes ; ainsi, 2 ms, même à 30 000. Rust s'arrête dès qu'il a une page : 3 ms pour 690 890 valeurs différentes, 3 à 36 ms avec une recherche, contre 260 ms avant.
  - La carte est redessinée avec les seules entités gardées. La table change tout de suite, la carte suit, et un filtre modifié entre-temps remplace le précédent. Choix de Diego.
  - Une entité écartée ne répond plus au clic, ne compte plus dans « Visibles », et « Zoomer sur la couche » cadre ce qui reste.
  - Si une colonne filtrée disparaît du fichier, son filtre est laissé de côté, avec un message.
  - La requête parle la langue de QGIS, en mots anglais seulement ; ses règles sont dans `docs/M3.md`. Choix de Diego. Elle s'ajoute aux filtres, s'annule, s'enregistre et se réapplique comme eux, et « Effacer les filtres » la retire aussi.
  - Une requête mal écrite ne change rien à la couche : Rust renvoie un code et la place du mot en cause, que l'interface souligne et explique. Une requête devenue impossible, parce qu'une colonne a disparu, est laissée de côté avec un message.
  - Une condition qui ne dépend que d'une colonne est calculée une fois par valeur différente, pas une fois par entité. Sur les 690 890 parcelles : 8 à 50 ms pour une comparaison sur une commune ou une contenance, 120 ms pour un calcul entre deux colonnes, 110 à 600 ms pour un `like` sur les identifiants, tous différents.
  - Le champ de requête est un simple champ de texte posé sur le même texte en couleurs, sans éditeur de code tout fait, trop gros pour une ligne. L'interface a son propre découpage du texte, pour les couleurs et les propositions seulement : c'est toujours Rust qui lit la requête.
  - Aucune bibliothèque de plus.
- **Conséquences** :
  - Le projet garde la version 1 : les filtres et la requête sont des rubriques facultatives. Une Gisèle plus ancienne ouvre le projet sans eux.
  - Une colonne où tout est différent, comme un identifiant, coûte plus cher : 1,5 s au premier tri de 690 890 parcelles, contre 0,1 s pour une contenance.

## D030. Tableaux CSV (en cours, 2026-12-29)
- **Contexte** : un CSV ne dit ni son séparateur, ni son encodage, ni le type de ses colonnes. Il n'a pas non plus de géométrie, alors que tout dans Gisèle part d'une couche.
- **Décision** :
  - Un tableau est une couche sans géométrie. Table, tri, filtres, requête, projet, Annuler et Rafraîchir marchent sans rien écrire de particulier. Sur sa ligne, pas d'œil, d'opacité ni de couleur : la case de la couleur est vide, et ouvre sa table. Il se trouve dans le panneau Couches et s'ouvre sans rien demander. Choix de Diego.
  - Séparateur : celui qui coupe le plus de lignes en autant de cases que la première, parmi point-virgule, virgule, tabulation et barre.
  - Encodage : UTF-8 si tout le fichier s'y prête, sinon Windows. MS-DOS se choisit à la main. L'UTF-16 est refusé, avec une explication.
  - Type : une colonne est faite de nombres si toutes ses cases remplies en sont, ce qui demande de lire tout le fichier. Un code qui perdrait un caractère (`01004`, `+33…`, entier trop long pour être exact) en fait une colonne de textes. Point ou virgule décimale se décide colonne par colonne : un même fichier peut mélanger les deux.
  - Forcée en nombres, une colonne garde telles quelles les cases qui n'en sont pas, comme « NA » ou « . », dans l'esprit de D029.
  - Une colonne sans nom s'appelle `field_3`, d'après sa place, et disparaît si elle est aussi sans valeur. Un nom en double prend un numéro. Il faut un nom à chacune : c'est lui que retiennent les filtres et les requêtes.
  - Les valeurs restent dans le fichier, comme pour un Shapefile (D024). Seule la place de chaque ligne est en mémoire.
  - Le projet ne retient que ce que l'utilisateur a corrigé ; le reste est reconnu à chaque lecture, ce qui suit un fichier modifié.
  - Bibliothèque `csv` 1.4 (MIT ou Unlicense), avec `csv-core`.
- **Mesures**, en version finale : 0,18 s pour ouvrir 690 890 lignes (50 Mo), 0,04 s pour 150 253 lignes ; 1 ms pour 100 lignes au hasard ; 0,1 s pour une colonne, 0,4 s si toutes ses valeurs diffèrent.
- **Conséquences** : un projet qui contient un tableau passe en version 2 du format, car une Gisèle plus ancienne ne saurait pas le lire ; elle dira qu'il vient d'une version plus récente. Les autres projets restent en version 1.

## D031. Relier un tableau à une couche (2026-12-29)
- **Contexte** : les chiffres à cartographier sont souvent dans un tableau à part. Il faut les rapprocher de la couche par un champ commun, sans modifier aucun des deux fichiers.
- **Décision** :
  - Rien n'est recopié : chaque entité retient seulement la place de sa ligne dans le tableau (`crates/gisele-io/src/join.rs`). Les attributs de la couche se présentent avec les colonnes du tableau à la suite ; table, tri, filtres, requête, fiche, et plus tard les cartes, les lisent sans savoir d'où elles viennent.
  - Comparaison : majuscules et espaces autour ne comptent pas, accents et zéros si. Un nombre vaut le texte qui l'écrit. Une case vide ne se relie à rien.
  - Plusieurs lignes pour une entité : la première est gardée, comme dans QGIS, et la fenêtre dit combien d'entités sont dans ce cas. Choix de Diego. Si le tableau est filtré, seules les lignes gardées comptent.
  - Une colonne garde son nom, précédé de celui du fichier du tableau si la couche en a déjà une du même nom. Par défaut, toutes sont ajoutées, sauf celle qui répète le champ de la couche ; une colonne ajoutée plus tard au fichier suit alors d'elle-même.
  - Champs proposés : ceux dont les valeurs se retrouvent d'un côté à l'autre, d'après 1 000 lignes de chaque fichier cherchées dans 30 000 lignes au plus de l'autre. Les cases vides, les valeurs qui se répètent et les paires de nombres font baisser la note, un même nom la fait monter. En dessous d'un seuil, rien n'est proposé.
  - Le lien est vivant : il se refait, à l'écart du fil principal, quand le tableau est relu, filtré ou lu autrement (`src-tauri/src/joins.rs`). Si un des deux champs disparaît, le tableau est laissé de côté avec un message, comme un filtre dont la colonne n'existe plus.
  - Retirer le tableau, le délier ou décocher une colonne retire aussi les filtres posés sur ces colonnes. Annuler ramène tout.
  - Un tableau relié se montre dans la rangée de sa couche, pour que l'on voie d'où viennent ses colonnes. Demande de Diego. Il quitte donc son groupe : retirer ce groupe ne l'emporte plus. Délié, ou sa couche retirée, il reprend une rangée à cet endroit.
  - Pas de couche reliée à une autre couche, ni de tableau relié à un tableau.
- **Mesures**, en version finale, sur 690 890 parcelles : champs proposés en 0,2 s, bilan et jointure avec un tableau par commune en moins de 0,1 s ; avec un tableau de 690 890 lignes, 0,35 s puis 0,15 s, et 0,5 s pour lire une colonne ajoutée.
- **Conséquences** : le projet désigne le tableau par son rang parmi les couches.

## D032. Placer les lignes d'un tableau sur la carte (2026-12-29)
- **Contexte** : beaucoup de CSV donnent un lieu par ligne, avec deux colonnes de coordonnées, mais rien n'y dit lesquelles ni dans quel système.
- **Décision** :
  - Un tableau placé reste la même couche, lue autrement (`CsvSettings.points`, dans `crates/gisele-io/src/points.rs`) : filtres, requête, table, F5, projet et Annuler suivent sans code à part. Le fichier n'est pas modifié. « Revenir au tableau » fait le chemin inverse, et délie les tableaux qui lui étaient reliés.
  - Colonnes proposées d'après leurs noms seulement (longitude et latitude, lon et lat, x et y, abscisse et ordonnée…), en français ou en anglais. Sinon, rien n'est proposé.
  - Système proposé d'après les coordonnées, avec les mêmes règles que pour un fichier qui n'indique pas le sien (D018). Un dixième des points de chaque côté est ignoré, pour que quelques lignes à (0, 0) ne faussent rien. Si aucun système ne va, sauf en échangeant les deux colonnes, la fenêtre le dit et propose de les inverser ; elle ne le fait jamais d'elle-même.
  - Une ligne sans coordonnées, ou dont une coordonnée n'est pas un nombre, n'est pas placée mais reste dans la table. La fenêtre les compte et montre jusqu'à 20 valeurs illisibles, sans les corriger.
  - Un tableau déjà relié le reste : ses points forment une couche de plus, du même nom, en haut de la liste.
- **Mesures**, en version finale, sur 441 734 ventes (30 Mo) : bilan en 0,15 s, lecture et mise en place en 0,4 s.
- **Conséquences** : si les colonnes disparaissent du fichier, la couche garde sa place, un message le dit, et « Position des points » relit le fichier pour en choisir d'autres. Une position écrite dans une seule colonne (« 48.85, 2.35 ») n'est pas lue pour l'instant.

## D033. Une couleur par entité, et les catégories (validé par Diego, 2026-12-30)
- **Contexte** : toutes les entités d'une couche avaient le même aspect. M3 demande une couleur par entité, sans refaire la géométrie à chaque changement (D021 partageait les sommets, sans dire à qui ils sont).
- **Première version refusée par Diego** : les huit valeurs les plus fréquentes avaient leur couleur, le reste allait dans « Autres », et le contour était un gris commun. Sur un champ aux valeurs nombreuses, presque tout était gris. Ce qui suit la remplace.
- **Décision, dans le moteur** :
  - Chaque sommet porte le rang de son entité. Deux tables font le reste : de l'entité à son rang de teinte, puis de ce rang à la teinte (fond et contour). Changer une couleur n'envoie que la seconde. Les prochains types (choroplèthe, H3) s'en serviront tels quels.
  - Une limite commune reste dessinée une seule fois, mais connaît ses deux voisines : de chaque côté, la moitié du trait a le contour de l'entité qui s'y trouve. Au-delà de 2 px, un second dessin reprend les coins, où le bout rond d'un trait débordait sur le voisin.
  - Vu de loin, là où il ne serait plus qu'un voile, le contour prend la couleur de l'entité.
- **Décision, pour les catégories** :
  - Une couleur pour **chaque** valeur, de la plus fréquente à la plus rare, quel que soit leur nombre. Il n'y a plus d'« Autres ». Les entités sans valeur ont leur ligne, grise. Des règles pour ne montrer que certaines valeurs viendront plus tard.
  - Le contour de chaque catégorie est assorti à son fond, et peut se choisir. Une case, « Même contour pour toutes », le remplace par une couleur commune ; l'épaisseur l'est toujours.
  - Un fichier qui gagne une valeur la voit s'ajouter à la fin de la légende. Les autres gardent leur couleur, même disparues du fichier.
  - Filtrer ne change ni les couleurs ni la légende, pour que deux cartes restent comparables.
  - Cacher une catégorie la retire de la carte seulement, avec le même mécanisme qu'un filtre (D029) ; la table garde ses lignes.
  - Un nom, un ordre, une couleur ou une palette changent sans rien recalculer. L'interface ne reçoit que les huit premières catégories avec la couche, et demande les autres à mesure qu'elle les montre.
  - Chaque type de représentation garde ses réglages quand on en change. Le projet les retient sans changer de version : ceux d'avant s'ouvrent comme avant.
- **Palettes** : quatre, de huit couleurs, écrites pour Gisèle, et un gris pour « Sans valeur ». Écart CIEDE2000 minimal, daltonismes compris : 11,2 (Terroir), 10,9 (Marché), 10,8 (Lavis), 12,4 (Vitrail). Une seule source, `design/palettes.json`, lue par Rust et par l'interface.
- **Suite des palettes** : chacune se prolonge jusqu'à 1 024 couleurs, toutes différentes, dans `design/suites.json`. À chaque fois, la plus éloignée des précédentes (distance OKLab), sans quitter le voisinage des huit premières ni passer par le violet. Au-delà, elles recommencent.
- **Retiré** : « Rétablir l'aspect d'origine », partout, à la demande de Diego. Annuler fait mieux.
- **Mesures**, en version finale, sur 690 890 parcelles : une image en moins de 9 ms, comme avec une seule couleur ; changer une couleur en 8 ms, toutes les classes en 11 ms ; ranger 3 639 valeurs en 2 ms ; cacher une catégorie en 0,9 à 1,2 s, le temps de refaire le dessin. Un champ dont chaque valeur est unique, comme un identifiant, demande une seconde.
- **Vérification** : à l'intérieur de polygones de vraies couches, la couleur de l'image a été comparée à la valeur de l'entité, avec 286, 3 639 et 690 890 catégories. Aucune erreur.
- **Limites** :
  - Avec beaucoup de catégories, les couleurs sont différentes mais se ressemblent : à 128, l'écart entre les deux plus proches est encore visible côte à côte, pas de mémoire. Un clic sur l'entité donne sa valeur.
  - Cacher une catégorie d'une très grosse couche prend le temps d'un filtre.
  - Sans contour, de fins traits clairs se voient entre polygones voisins, de loin ; c'était déjà le cas avec une seule couleur. Pas repris en M3.4 : le contour assorti, présent au départ, les cache.

## D034. Choroplèthes : classes, dégradé et surfaces (validé par Diego, 2026-12-30)
- **Contexte** : colorer une couche d'après un nombre, sur le socle de D033. Diego a choisi la méthode du départ (continue), la légende (une ligne par classe), le gris uni pour « Sans valeur », et des limites qu'un filtre ne change jamais.
- **Décision, pour les classes** (`crates/gisele-core/src/classes.rs`) :
  - Une valeur égale à une limite va dans la classe du dessous, comme dans QGIS.
  - **Jenks** : le meilleur découpage possible, trouvé par programmation dynamique (W. D. Fisher, 1958) en divisant les cas à chaque étape. Aucun échantillon, même sur une très grosse couche.
  - **Quantiles** : interpolés comme dans R et QGIS (type 7). Des valeurs égales restent ensemble : il peut y avoir moins de classes que demandé, jamais de classe vide.
  - **Moyenne et écart-type** : limites à la moyenne, puis de chaque côté, d'un écart-type ou d'un demi, jusqu'à trois. Une palette à deux teintes a son milieu à la moyenne, même si un côté a plus de classes.
  - **Continue** : 256 teintes entre deux bouts, au départ les valeurs extrêmes. Le milieu d'une palette à deux teintes est à zéro s'il y a des hausses et des baisses, sinon à la moyenne. Bouts et milieu se déplacent.
  - **Manuelle** : déplacer ou écrire une limite y passe. Ajouter une classe coupe la plus large ; en retirer une réunit les deux plus étroites.
- **Décision, pour le nombre représenté** : un champ, divisé au besoin par un autre ou par la surface de l'entité. Sans nombre, ou divisée par zéro, une entité est « sans valeur ».
- **Surfaces** (`crates/gisele-core/src/area.rs`) : en km², sur la sphère de même surface que l'ellipsoïde WGS 84 (J. P. Snyder, 1987), le long du plus court chemin entre deux sommets. La projection affichée n'y change rien. Aucune dépendance ajoutée.
- **Limites et projet** : une méthode calculée refait ses limites si les données changent. Des limites écrites à la main sont gardées au dernier chiffre près, écrites en texte dans le projet pour cela. Le projet ne change pas de version.
- **Interface** : les légendes des catégories et des choroplèthes partagent leurs lignes, leurs réglages et leurs commandes (`src-tauri/src/legend.rs`, `ui/src/legend.ts`) ; les prochains types s'en serviront. L'histogramme a les couleurs de la carte. Les nombres s'arrondissent d'après l'écart entre les limites ; le calcul garde les vraies valeurs.
- **Palettes** : huit dégradés dans `design/palettes.json`. Écart CIEDE2000 minimal entre classes voisines, daltonismes compris, avec 6 classes (7 à deux teintes) : Ocre 11,5, Racine 8,4, Sauge 7,6, Marne 7,7, Braise 11,5, Lagune 7,4, Terre et ardoise 10,8, Grenat et lagon 9,2.
- **Vérification** : limites comparées à R (`classInt`) et à QGIS 3.40, sur des valeurs fabriquées et sur 167 régions d'Europe. Surfaces comparées à QGIS (écart de moins d'un millionième, en Lambert 93, LAEA Europe et degrés), et à R pour 240 régions (0,7 % au plus : R compte ici sur une sphère). QGIS et R n'ont servi qu'à obtenir ces valeurs : aucun code repris.
- **Mesures**, en version finale, sur 690 890 parcelles : choisir un champ en 0,15 s ; Jenks en moins de 0,15 s, même avec vingt classes, et jusqu'à 1 s si toutes les valeurs sont différentes ; les autres méthodes et une limite déplacée en 5 ms ; diviser par la surface en 0,7 s. Cacher une classe demande ensuite le même temps qu'une catégorie, pour refaire le dessin.
- **Limites** :
  - Au-delà de sept classes environ, deux classes voisines se distinguent mal d'une seule teinte. Le choix va jusqu'à vingt, comme demandé.
  - Sur des valeurs très étalées, les limites se serrent d'un côté de l'histogramme : les écrire est alors plus précis que les déplacer.

## D035. Choroplèthe bivariée : deux nombres, une grille (validé par Diego, 2026-12-30)
- **Contexte** : colorer des polygones d'après deux nombres à la fois. Diego a choisi un type à part dans le menu, « Bivarié », plutôt qu'une option des choroplèthes ; la palette du départ (Ocre et ardoise) ; une grille 3 × 3 ou 2 × 2 ; les quantiles au départ ; et une légende en losange.
- **Décision, pour les cases** (`src-tauri/src/bivariate.rs`) :
  - Chaque nombre est classé seul, sur toutes les entités qui l'ont, avec les méthodes de D034 : ses limites sont celles d'une choroplèthe simple. La case est le croisement des deux classes.
  - Il manque un des deux nombres : l'entité est « sans valeur ».
  - Moyenne et écart-type : en deux classes, la moyenne ; en trois, un demi-écart-type de part et d'autre, ou un entier. La méthode continue n'est pas proposée.
  - Des valeurs égales restent ensemble : la grille peut devenir un rectangle. Elle prend alors les couleurs des bords de la palette, pour garder le contraste.
- **Réglages** : changer un champ garde les limites et le nom de l'autre. Changer la grille ou une méthode remet les couleurs et l'œil des cases, qui n'ont plus le même contenu ; inverser ou changer de palette ne fait que repeindre.
- **Moteur** : une case est une classe comme une autre (D033). Seul ajout, les hachures. Aucune dépendance ajoutée.
- **« Sans valeur » en hachures** (demande de Diego) : un gris uni se confondait avec certaines cases. Au départ pour le bivarié, au choix pour les catégories et les choroplèthes, sur les polygones seulement.
  - Le fond garde sa couleur et les hachures prennent celle du contour : les deux réglages existants suffisent.
  - Elles sont tracées au sol, dans le dessin des surfaces (`vector.wgsl`) : elles suivent la carte quand elle glisse, tourne ou s'incline. Leur écart, de 5 à 10 pixels, double ou se divise par deux en zoomant. Trop serrées, au loin, elles deviennent un ton uni.
  - Elles sont deux fois moins transparentes que le fond, pour rester visibles sur une couche pâle.
- **Légende** (`ui/src/Diamond.svelte`) : une grille tournée de 45°, faite de vrais boutons, donc utilisable au clavier. Survoler une case remplace les noms des champs par ses limites, et donne son nombre d'entités. Une case cachée est vide et barrée : simplement pâlie, elle ressemblait à une autre couleur.
- **Palettes** : cinq grilles de neuf couleurs dans `design/palettes.json`. Écart CIEDE2000 minimal entre deux couleurs quelconques, daltonismes compris : Ocre et ardoise 13,6, Brique et lagon 12,8, Corail et bleu 11,7, Or et marine 9,1, Grenat et sapin 9,0 ; avec le gris de « Sans valeur », 7,3 au moins.
- **Vérification** : sur 240 régions d'Europe, les mêmes effectifs par case que R (`classInt`), en 3 × 3 et en 2 × 2, pour les quantiles, Jenks et les intervalles égaux. R n'a servi qu'à obtenir ces valeurs.
- **Mesures**, sur 690 890 parcelles, en refaisant les mêmes calculs hors de l'application : deux champs en 0,25 s environ, 0,7 s de plus la première fois si l'on divise par la surface, puis 5 ms pour ranger les entités quand une limite bouge. Toutes hachurées, elles se dessinent en 11 ms au plus en Full HD, sur une puce graphique intégrée : pas d'écart mesurable avec des couleurs unies.

## D036. Taille : symboles proportionnels (validé par Diego, 2026-12-30)
- **Contexte** : montrer un nombre par la taille, sur des points, des lignes et des polygones. Diego a choisi un calcul proportionnel, sans classes ni taille minimale ; les cercles seuls au départ, les polygones en option ; et une légende en cercles emboîtés. L'étape se fait en deux temps : une couleur unie, puis la couleur d'après un second champ.
- **Décision, pour les tailles** (`src-tauri/src/size.rs`) :
  - La **surface** du cercle suit la valeur : son diamètre suit la racine carrée. Pour une ligne, c'est l'épaisseur. Le contour est compris dans la taille.
  - Chaque entité a une part de la plus grande taille, qui correspond à la plus grande valeur de la couche. Changer la plus grande taille n'envoie qu'un nombre à la carte graphique, et filtrer ne change rien.
  - Une valeur négative grossit de la même façon, à la même échelle, dans une seconde couleur. Au départ, bleu pour les valeurs positives et rouge pour les négatives ; sans valeur négative, la couleur de la couche. Choix de Diego. Une couleur choisie à la main reste quand on change de champ. Zéro ne dessine rien.
  - « Sans valeur » : un cercle de 6 pixels ou un trait de 1 pixel, gris. Son œil, comme celui des valeurs négatives, ne cache que les cercles : la table et les polygones gardent ces entités.
- **Centres** (`crates/gisele-core/src/center.rs`) : au centre de gravité du plus grand morceau, ou à un point sûrement à l'intérieur si ce centre tombe dehors. Une entité faite de plusieurs points a un seul cercle, sur celui du milieu, pour ne pas compter sa valeur plusieurs fois.
- **Ordre du dessin** (`crates/gisele-core/src/circles.rs`) : du plus grand au plus petit, pour qu'aucun petit ne disparaisse. Un clic choisit le plus petit sous la souris.
- **Vitesse** : trier toute la couche empêchait de la dessiner par morceaux, et une image demandait 250 à 440 ms vue de loin. Gisèle prépare donc d'avance, par niveaux de zoom, des listes sans les cercles que huit autres recouvrent déjà : ils ne se verraient pas.
- **Moteur** : une taille par entité, à côté de son rang de teinte (D033). Aucune dépendance ajoutée.
- **Couleur d'après un second champ** : « Unie », « Catégories » ou « Choroplèthe ».
  - Ce sont les réglages du type « Catégories » ou « Choroplèthe » de la couche, pas une copie : une choroplèthe déjà faite se retrouve sur les cercles, et une couleur changée d'un côté l'est de l'autre. Une couche a donc deux légendes en même temps, et chaque commande dit laquelle elle change.
  - Le contour reste celui des cercles : il ne suit pas la légende des couleurs. Clair en couleur unie, il devient assorti quand la couleur suit un champ (choix de Diego sur image) : les cercles les plus pâles se détachent du fond, et leurs hachures se voient. Un contour choisi à la main reste.
  - Un nombre négatif garde la couleur de son entité, avec des **hachures** sur son cercle. Demande de Diego, après un premier essai avec des cercles vides : leur bord seul ne se voyait pas dans une couleur claire. Les hachures ont toujours la couleur du contour (demande de Diego).
  - Une ligne négative a un filet au milieu, foncé sur une couleur claire et clair sur une couleur foncée, puisqu'elle n'a pas de contour : des hachures se casseraient à chaque virage.
  - Un cercle hachuré cache ceux qui sont dessous, comme les autres : le dessin n'est pas plus lent (690 890 parcelles, une sur deux négative : 66 ms par image au pire, contre 380 avec des cercles vides).
  - Dans la légende, les tailles sont alors grises, pour ne rappeler aucune couleur.
  - Cacher une catégorie ou une classe ne retire que ses cercles et ses traits. La table et les polygones du fond gardent ces entités, comme pour les lignes de la taille. Sous son propre type, la même ligne cachée retire l'entité de la carte.
  - Une entité sans taille reste grise, même si elle a une couleur.
  - Changer de palette ou de classes n'envoie que les couleurs : les cercles ne sont ni triés ni placés de nouveau.
- **Vérification** : un projet de trois couches (240 régions d'Europe, des lignes, des points avec des valeurs négatives, nulles et absentes) ouvert avec le code de l'application, puis dessiné dans une image. Même contrôle pour les couleurs : régions en choroplèthe, lignes et points en catégories, avec des valeurs négatives.
- **Mesures**, sur 690 890 parcelles, cercles de 60 pixels, en Full HD sur une puce graphique intégrée : centres en 50 à 70 ms ; préparation en 0,4 s environ, 1 s au pire ; une image en 15 à 20 ms vue d'ensemble, 5 à 10 ms de près, 72 ms au pire.
- **Limites** :
  - De très grands cercles (150 pixels) sur une très grosse couche vue de loin restent moins fluides.
  - Très pâles (moins de 44 % d'opacité), les cercles laissent deviner ceux du dessous : tous se dessinent alors. Sur la même couche, une image vue de loin peut demander 0,1 à 0,3 s si les valeurs se ressemblent.
  - Une entité choisie se montre toujours, à 8 pixels au moins, même si son cercle est plus petit.

## D037. Heatmap : densité de points et de polygones (validé par Diego, 2026-12-30)
- **Contexte** : voir où les points se concentrent. Diego a choisi un rayon en pixels au départ, ou en mètres ; une couleur la plus forte fixée sur toute la couche ; et deux palettes, bleu à rouge adoucie et jaune à violet pâle.
- **Décision, pour le calcul** (`crates/gisele-core/src/density.rs`) :
  - Chaque point s'étale en une tache qui s'annule au rayon choisi (noyau quartique, celui des SIG), et les taches s'ajoutent.
  - La couleur la plus forte revient à l'endroit le plus dense de toute la couche, pour ce rayon à ce zoom. Il est cherché d'avance, pour toute une suite de rayons : zoomer ou bouger le curseur ne recalcule rien.
  - Loin, les points voisins sont réunis par cases, plus petites que la tache : on ne voit pas la différence, et il y en a bien moins à dessiner.
  - L'intensité multiplie la densité. Au-delà de l'endroit le plus dense, tout garde la dernière couleur.
- **Ce que compte une entité** (`src-tauri/src/heat.rs`) : un, ou la valeur d'un champ. Vide, nulle ou négative, elle ne compte pas. Une entité faite de plusieurs points partage sa valeur entre eux.
- **Polygones** (demande de Diego, pour ne pas avoir à créer une couche de points) : chacun compte à son centre, celui de la taille (D036). Il peut compter pour sa surface, calculée comme pour les choroplèthes (D034), sans colonne à créer. Dans une couche mélangée, les lignes ne comptent pas.
- **Filtres** : la densité ne compte que les entités gardées, et la couleur la plus forte est cherchée parmi elles. C'est différent des choroplèthes et des tailles, dont un filtre ne change jamais l'échelle : une densité n'a pas de valeurs à lire, et une couche très filtrée serait presque invisible.
- **Rayon en mètres** : vrai au sol, donc plus grand à l'écran vers les pôles en Mercator, et ovale en degrés. Changer d'unité convertit le rayon à l'échelle de la carte.
- **Dessin** (`crates/gisele-render/src/heat.rs`) : les taches s'additionnent dans une image à part, en nombres à virgule sur 16 bits, plus petite que l'écran ; elle est ensuite posée sur la carte avec les couleurs. Une carte graphique ordinaire suffit, sans calcul particulier.
  - Transparente là où il n'y a rien, elle devient opaque à 90 % dès 12 % de la densité la plus forte. L'opacité de la couche s'y ajoute.
  - En 3D, elle est couchée au sol. Au loin, une tache trop écrasée est élargie et pâlie d'autant, pour ne pas disparaître entre deux pixels.
- **Entités** : cachées au départ, et impossibles à cliquer tant qu'elles ne se voient pas. Affichées, elles sont posées par-dessus, avec l'aspect du type « Simple ».
- **Dépendances** : aucune ajoutée. Les palettes sont dans `design/palettes.json` (`heats`), à part de celles des choroplèthes.
- **Vérification** : la densité la plus forte est comparée à un calcul direct, point par point.
- **Mesures**, en Full HD sur une puce graphique intégrée : une image en 1,5 à 6 ms le plus souvent, 10 ms au pire, pour 700 000 points, 3D comprise. Préparation, à chaque changement de champ, de filtre ou d'unité : 0,3 à 0,5 s pour 393 000 points, 0,7 à 0,8 s pour 700 000. Sur 690 890 parcelles : 3 ms par image au plus, 8 ms si elles sont affichées ; 0,05 s de plus pour les centres, et 0,6 s pour les surfaces.
- **Limites** :
  - De nombreux doublons au même endroit prennent la couleur la plus forte et pâlissent le reste de la carte : l'intensité est là pour cela.
  - Un très grand polygone fait une tache à son centre, pas sur toute sa forme. Selon la surface, une grande forêt peut donc l'emporter sur une ville.

## D038. Hexagones H3 : entités regroupées par hexagone (validé par Diego, 2026-12-30)
- **Contexte** : compter des points ou des polygones dans des cases égales, sans créer de couche. Diego a choisi Jenks au départ, une taille fixe ou qui suit le zoom, et les polygones aussi.
- **Bibliothèque** : `h3o` 0.9.4, écrite en Rust, BSD-3-Clause. Les versions suivantes ne se compilent pas avec Rust 1.93. Le découpage est une norme : une version plus récente donnera les mêmes hexagones, et les identifiants sont ceux des autres logiciels.
- **Compter** : une entité compte une fois, à son point ou au centre de son polygone (D036). Son nombre est un, la valeur d'un champ, ou sa surface (D034). Une valeur vide n'entre ni dans la somme ni dans la moyenne ; un hexagone dont aucune entité n'a de valeur prend la couleur « Sans valeur ». Contrairement à la heatmap, les valeurs nulles et négatives comptent.
- **Taille proposée** : assez d'hexagones pour voir où les entités se concentrent, sans en avoir un pour chacune. Quelques entités très éloignées n'y changent rien. Elle est ensuite gardée, comme si on l'avait choisie.
- **Largeur affichée** : distance entre deux côtés opposés, d'après la surface moyenne de cette taille. Dans le champ, on écrit une largeur et Gisèle prend la taille la plus proche.
- **Suivre le zoom** : la couche retient la largeur voulue à l'écran, et prend à chaque zoom la taille H3 la plus proche. Une taille de plus vient donc environ tous les 1,4 niveau de zoom.
  - L'échelle est mesurée en un lieu fixe, le même dans toutes les projections. Se déplacer ne change jamais les hexagones ; changer de projection, presque jamais.
  - Cocher la case ne change rien à l'écran : la taille du moment sert de repère. Bouger le curseur ensuite change ce repère.
  - En attendant les nouveaux hexagones, la carte garde ceux d'avant. Si le zoom passe plusieurs tailles d'un coup, seule la dernière est calculée.
  - Zoomer ne modifie pas le projet et ne s'annule pas.
- **Classes choisies** : un nom, une couleur ou une classe cachée tient à un nombre de classes. Si une autre taille ou un filtre en donne moins, ces choix sont mis de côté, puis reviennent avec elles.
- **Couleurs** (`Shades`, dans `src-tauri/src/choropleth.rs`) : les mêmes réglages et le même panneau que la choroplèthe, sortis de son code pour servir aux deux.
- **Filtres** : les hexagones ne comptent que les entités gardées, et leurs classes sont recalculées, sauf des limites écrites à la main. C'est différent d'une choroplèthe, dont les limites ne bougent jamais : là, ce sont les nombres eux-mêmes qui changent.
- **Dessin** : les hexagones forment une couche ordinaire, dessinée juste sous celle de leurs entités. Projections, 3D, contours et clic n'ont demandé aucun nouveau code dans le moteur. Au 180e méridien, un hexagone est coupé en deux ; autour d'un pôle, son contour suit le bord de la carte.
- **Entités** : cachées au départ, et impossibles à cliquer tant qu'elles ne se voient pas. Un clic trouve d'abord l'entité, puis l'hexagone dessous.
- **Vérification** : les identifiants suivent deux exemples de la documentation de H3 ; les hexagones d'une petite taille couvrent toute la Terre sans trou ni recouvrement ; sur trois couches, la somme des hexagones redonne le nombre d'entités.
- **Mesures**, hors lecture du fichier : 393 117 points en 1 600 hexagones, 0,1 s ; 690 890 parcelles en 1 690 hexagones, 0,2 s. Au pire, une taille bien trop petite pour ces parcelles (453 648 hexagones de 50 m) : environ 0,8 s, sans bloquer la carte. Les contours se calculent sur tous les cœurs, et une couche est partagée avec la carte au lieu d'être copiée.
- **Limites** :
  - Une grande parcelle compte en entier dans l'hexagone de son centre.
  - D'un bout à l'autre du monde, la surface des hexagones varie du simple au double.
  - En Lambert 93, une couche mondiale se déforme loin de la France, comme toute autre couche.

## D039. Étiquettes : le texte d'un champ sur la carte (validé par Diego, 2027-01-02)
- **Contexte** : écrire un champ sur la carte, quelle que soit la représentation. Diego a choisi l'onglet à part, l'aspect de départ, et la place du texte : là où il y a de la place autour d'un point, et le droit de dépasser d'un polygone.
- **Bibliothèques**, une par étape, toutes dans `crates/gisele-render/src/letters.rs` et sous licence MIT ou Apache-2.0. Le dessin et le placement sur la carte sont ceux de Gisèle.
  - `fontique` 0.13 (projet `parley`) trouve les polices de l'ordinateur et celles de secours. La 0.14 demande Rust 1.96.
  - `harfrust` 0.15 place les lettres : accents, ligatures, arabe. Il partage avec fontations (`read-fonts`) la police ouverte, qui sert aussi à lire le dessin des lettres.
  - `unicode-bidi` et `unicode-script` disent le sens de chaque mot et son écriture.
  - **Pourquoi pas `cosmic-text`**, utilisé d'abord : il amène `ttf-parser`, que son auteur ne maintient plus (RUSTSEC-2026-0192), et `cargo deny` le refuse. Diego a préféré des briques séparées, plus actives et plus faciles à remplacer. À refaire par nous : découper un texte par sens, écriture et police, soit une centaine de lignes.
  - **Comparaison** : mêmes textes, à l'espacement près autour des espaces et des tirets, mieux respecté. Arabe, hindi, thaï, chinois et coréen identiques. Même vitesse en se déplaçant et en zoomant ; premières étiquettes en 45 ms au lieu de 220, car on n'ouvre plus que la police demandée. La liste des polices demande 0,5 s au lieu de 0,2 s, à l'écart, une seule fois. Douze dépendances de moins.
- **Polices** : Bricolage Grotesque en sept graisses, Young Serif et B612 Mono sont livrées avec Gisèle (licence OFL). Celles de l'ordinateur suivent dans la liste. Un projet ne retient que le nom : si la police manque, Bricolage la remplace, un message le dit une fois, et le choix d'origine reste dans le projet.
  - La liste écrit chaque nom avec sa police. Seules les lignes visibles sont dessinées : avec 270 polices, elle s'ouvre en 0,15 s la première fois, puis en 0,03 s, au lieu de bloquer 0,8 s.
  - Les noms sont ceux que donne le système, donc ceux que connaît aussi la page. Les polices qui n'ont pas nos lettres sont écrites dans la police de l'interface.
- **Lettres** (`letters.rs`) : chacune est dessinée une fois, comme une carte des distances à son contour. Elle reste nette à toutes les tailles, et son contour ne coûte rien.
  - Une police variable fait ses lettres avec des formes qui se recouvrent. Leurs bords cachés ne comptent pas pour la distance, mais comptent pour savoir où est l'intérieur : les oublier mettait un trait en travers de certains « a ».
  - Un texte sombre est épaissi de 0,12 px, sans quoi il paraît plus maigre qu'un texte clair.
- **Placement** (`naming.rs`) : les noms sont choisis à part, dix fois par seconde au plus ; entre-temps ils suivent la carte à chaque image.
  - La couche du dessus passe d'abord. Dans une couche, les plus grands polygones, les plus longues lignes, puis l'ordre du fichier pour les points. Un champ de priorité a été essayé, puis retiré par Diego : peu utile, et trop long à expliquer.
  - Un texte ne recouvre jamais un autre texte, et évite les points nommés quand il le peut. Il garde son côté tant qu'il le peut, et ceux qui se lisent déjà passent avant les nouveaux quand on se déplace : rien ne clignote. Un nom paraît ou disparaît en 150 ms.
  - La zone étudiée dépasse l'écran de 160 px : un nom est déjà là quand son lieu entre dans l'image.
- **Lignes** (`strands.rs`, `along.rs`) :
  - Les tronçons qui se touchent et portent le même texte ne font qu'une ligne. Sans cela, une rue coupée à chaque carrefour n'aurait presque jamais la place de son nom. Là où trois se rejoignent, rien n'est réuni : on ne sait pas lesquels se suivent.
  - Le nom va au milieu de la ligne s'il se voit, sinon au milieu de ce que l'on en voit. Il cherche d'abord autour un passage presque droit, puis un passage où il se lit encore. S'il n'y en a pas, ou si la ligne est trop courte à l'écran, il attend que l'on zoome.
  - Sous le texte, la ligne est adoucie : sans cela, les lettres danseraient sur les méandres d'une rivière.
  - Répété, le nom se met au milieu, puis aux quarts, aux huitièmes, à 250 px les uns des autres au moins : en zoomant, d'autres s'ajoutent sans que les premiers bougent.
  - Le même nom n'est pas écrit sur deux lignes à moins de 200 px : les deux chaussées d'un boulevard n'en ont qu'un.
  - Les lettres sont reposées sur la ligne à chaque image : le nom la suit quand la carte tourne ou s'incline, et se lit toujours de gauche à droite.
- **Zooms** : ceux où les étiquettes se montrent, de 0 à 20, comparés au zoom écrit en bas de la fenêtre.
- **Texte** : tel qu'il est dans le fichier, sur une ligne, coupé à 120 signes. Une valeur vide n'a pas d'étiquette. Les nombres, « oui » et « non » s'écrivent dans la langue de l'interface, comme dans la table.
- **Accord avec le reste** : une entité filtrée, ou d'une classe cachée, n'a pas d'étiquette. Une couche cachée non plus. L'opacité de la couche ne change pas ses étiquettes. À côté d'un point dessiné en cercle proportionnel, le texte part du bord du cercle ; sous une heatmap ou des hexagones, où le point ne se voit plus, il se met contre son lieu.
- **3D** : les textes restent droits et de la même taille, par-dessus tout le reste. Ceux des lignes suivent la ligne telle qu'on la voit.
- **Vérification** : aucun texte n'en recouvre un autre, avec 900 points serrés sur une carte inclinée et tournée ; chaque lettre des polices livrées est contrôlée, sans trait parasite ; un nom garde la même taille et la même place quand la carte tourne et s'incline.
- **Mesures** sur 690 890 parcelles, à part du dessin : préparation d'environ 1 s à la première fois, dont 0,8 s pour lire le champ dans le fichier ; choix des noms en 20 à 35 ms en se déplaçant, 55 à 80 ms en zoomant avec tout le département à l'écran, 0,15 s la première fois.
- **Mesures** sur les 86 401 tronçons de route de la BD TOPO autour de Rouen : 47 707 portent un nom, réunis en 19 100 rues en 0,03 s. Choix des noms en 1 à 6 ms en se déplaçant ou en zoomant dans la ville, 9 à 14 ms avec toute la couche à l'écran.
- **Limites** :
  - Deux tronçons ne sont réunis que si leurs bouts ont exactement les mêmes coordonnées.
  - Un polygone a une seule étiquette, au centre de son plus grand morceau, même si ce centre est hors de l'écran.

## D040. Flux d'images : connexions XYZ, clés et couches (première partie de M3.10, validée, 2027-01-02)
- **Contexte** : prendre les images de n'importe quel service, comme dans QGIS, clés comprises. Diego ne veut aucun fournisseur proposé : on écrit l'adresse soi-même, et l'on reprend ses connexions de QGIS.
- **Options** : pour la clé, un champ à part, ou dans l'adresse. Diego a choisi l'adresse. Pour les mots de passe, attendre PostGIS, ou les faire tout de suite : sans clé, ce serait une vraie limite.
- **Clés** (`gisele-io/src/address.rs`, `src-tauri/src/services.rs`) :
  - Retirées de l'adresse dès qu'elle est écrite, et remplacées par `{key}`. On les reconnaît à leur nom (`key`, `token`…) ou à leur forme, où qu'elles soient.
  - Gardées dans le coffre du système, par `keyring-core` (MIT ou Apache-2.0) : Gestionnaire d'identification de Windows, Trousseau de macOS. Ni la liste des connexions, ni un projet ne les reçoivent. L'interface ne les demande que si l'utilisateur clique sur l'œil pour les voir.
  - Rangées d'après l'adresse : un projet reçu de quelqu'un retrouve la clé que l'on a déjà. Sinon, la couche dit « Clé manquante » et un clic droit permet de la saisir.
- **Connexions** : une liste propre à l'ordinateur (`connexions.json`), et non au projet. Chacune est essayée avant d'être enregistrée ; muette, elle peut l'être quand même. Le fichier XML que QGIS exporte se lit avec `quick-xml` (MIT). Diego préfère « Importer un XML » à « Importer de QGIS ».
- **Épingler** : une connexion épinglée reste parmi les fonds de carte, même quand un autre est affiché. L'épingle est gardée avec la connexion, donc propre à l'ordinateur, et non au projet. Demande de Diego.
- **Piège** : les commandes lentes de Tauri (`command(async)`) s'exécutent là où `reqwest::blocking` s'arrête net, sans que l'interface le sache. L'aperçu et l'essai d'une connexion demandent donc leur image depuis un fil à eux, ce qu'un essai vérifie avec un petit serveur local.
- **Adresses** : `{z}`, `{x}`, `{y}`, `{-y}`, `{q}`, `{s}` et `{switch:a,b}`, comme QGIS.
- **Images** :
  - Un service a son numéro, son chargement et son dossier de cache (`src-tauri/src/imagery.rs`). Le cache reste limité à 500 Mo, tous services réunis.
  - La taille des images se lit sur la première : des images de 512 px se prennent un zoom plus loin. Celles qui portent « @2x » restent à leur taille, sans quoi leurs textes seraient trop gros.
  - Là où un service n'a rien d'aussi détaillé, son image la plus proche est agrandie. Une image absente n'est demandée qu'une fois.
  - Une couche d'images s'ajoute sous les couches de données, qu'elle ne cache donc pas. Elle a son œil, son opacité, son groupe ; ses couleurs ne se règlent pas.
- **Photos du monde** : un fond de carte proposé d'office, et non un flux : Diego ne les veut pas deux fois. VersaTiles, sans clé, sous licences libres : le monde par satellite jusqu'au zoom 12, et des photos détaillées dans une quarantaine de pays et de régions, dont la France. Son serveur ne promet rien : s'il ne répond pas, celles de l'IGN le remplacent. Google, Bing et Esri sont propriétaires : ils ne sont contactés que si l'utilisateur ajoute leur adresse.
- **Projet** : version 3 du format, seulement s'il contient un service, les photos du monde ou le fond OpenStreetMap sombre.
- **Limites** :
  - Une clé écrite dans le chemin de l'adresse, courte et sans forme connue, n'est pas reconnue : elle resterait visible.
  - Hors Web Mercator, les images sont déformées, comme celles d'OpenStreetMap.
  - Les configurations d'authentification de QGIS (`authcfg`) ne sont pas dans son fichier : le mot de passe est à saisir de nouveau.

## D041. Services entiers : WMTS (premier temps de la seconde partie de M3.10, validé, 2027-01-02)
- **Contexte** : ajouter une couche de la Géoplateforme ou d'un GeoServer sans en connaître l'adresse exacte, et la garder nette en Lambert 93.
- **Choix de Diego** : un clic sur un service remplace la liste des flux par ses couches, avec une recherche et un retour ; la Géoplateforme de l'IGN est là d'office, et se supprime comme une autre. Supprimée, elle ne revient pas.
- **Une seule adresse à donner** : avec `{z}`, `{x}` et `{y}`, ce sont des images ; sinon, Gisèle demande au serveur la liste de ses couches. Une demande entière copiée du navigateur convient aussi, comme un fichier `WMTSCapabilities.xml`.
- **Liste des couches** (`gisele-io/src/wmts.rs`, `catalog.rs`) : lue une fois, puis gardée sur l'ordinateur (dossier `flux`, sans les clés), jusqu'à ce que l'on demande de l'actualiser. 3 Mo et 761 couches pour la Géoplateforme. Elle est alphabétique : 560 de ces couches sont rangées sous « Défaut », ses thèmes ne servent donc à rien.
- **Découpages** (`gisele-core/src/grid.rs`) :
  - Un service a souvent ses propres tuiles : autre système, autre coin, autres tailles. On les ramène à un seul carré au niveau 0, qui se coupe en quatre comme celui du web : le reste du moteur ne change pas.
  - Une couche proposée dans plusieurs projections est demandée dans celle de la carte. Sinon, ses images sont déformées, comme celles d'OpenStreetMap.
  - GeoServer compte ses rangées depuis le sud et arrondit ses coins : chaque niveau a son décalage, en nombre entier de carrés.
  - L'ordre des coordonnées (nord puis est, ou l'inverse) varie d'un serveur à l'autre. Ce que couvrent les couches départage les deux.
- **Épingles** : elles se posent sur une couche, pas sur le service. La couche épinglée est gardée entière dans `connexions.json`, pour s'afficher sans relire la liste.
- **Projet** : il retient l'adresse et le découpage de la couche. Il s'ouvre donc sans interroger le service, et la clé reste rangée au nom du service.
- **Vérifié** sur de vraies images : Plan IGN en Web Mercator et en Lambert 93, et une couche de GéoBretagne, superposés sans un pixel d'écart.
- **Limites** :
  - Les découpages irréguliers, dont les niveaux ne doublent pas, ne sont pas lus : ceux de la Suisse dans sa propre projection, par exemple. Gisèle le dit, et le même service les propose souvent en Web Mercator.
  - Les altitudes brutes (`image/x-bil`) ne sont pas des images : 4 couches de la Géoplateforme.

## D042. WMS : images à la demande, légende et clic (second temps de la seconde partie de M3.10, validé, 2027-01-02)
- **Contexte** : un WMS dessine la région qu'on lui demande, dans la projection qu'on lui demande. C'est la forme la plus répandue des services publics, GeoServer et MapServer compris.
- **Une image pour tout l'écran, ou des carrés** : QGIS demande tout l'écran d'un coup, ce qui ne coupe aucun nom mais redessine tout à chaque déplacement, et ne convient pas à la 3D. Gisèle demande des carrés de 1024 pixels, gardés comme les autres images. Mesuré sur quatre services, ils ne viennent pas moins vite que des carrés de 512, et coupent environ deux fois moins de noms dans chaque sens.
- **Projection** (`gisele-io/src/wms.rs`) : celle de la carte si le service la connaît. Ses carrés ont alors l'échelle de la carte : à un zoom entier, un pixel d'image en fait un à l'écran. L'ordre des coordonnées, changé par la version 1.3, est respecté.
- **Style** : le premier de la liste est celui que le service montre de lui-même. On ne le nomme pas dans la demande : GeoServer refuse celui qu'il annonce pour un groupe de couches. Les autres se choisissent avant d'ajouter la couche, ou ensuite dans la Symbologie.
- **Groupes** : une couche hérite des projections, des styles et de l'étendue de ses groupes. La liste garde l'ordre du service, avec un titre par groupe ; un groupe qui a un nom se montre aussi en entier.
- **Légende** : l'image que donne le service, à déplier sous le nom de la couche, sur fond blanc dans les deux thèmes, car ses textes sont noirs. Vaut aussi pour le WMTS.
- **Clic** (`gisele-io/src/info.rs`) : toutes les couches d'images visibles que le service sait interroger, WMS et WMTS, sont questionnées en même temps. Leurs réponses suivent celles des couches de données dans la même fiche. Gisèle lit le JSON, le GML, le XML de QGIS et d'ArcGIS, les lignes « nom = valeur », et à défaut montre le texte. Les géométries reçues, parfois très lourdes, ne sont pas gardées.
- **Type de service** : si l'adresse ne le dit pas, Gisèle essaie l'un puis l'autre. « Importer un XML » prend aussi le fichier WMS/WMTS de QGIS ; chaque service n'est alors interrogé que lorsqu'on y entre.
- **Vérifié** sur de vraies images du BRGM, de la Géoplateforme et de GéoBretagne, en Web Mercator et en Lambert 93 : superposées sans un pixel d'écart ; clic sur Avignon : la commune et le canton pour l'une, la feuille géologique pour l'autre.
- **Limites** :
  - Un nom peut encore être coupé ou répété à la limite de deux carrés.
  - Pas d'images par date : un service qui en propose montre sa date par défaut.
  - La légende n'est pas gardée : hors ligne, elle ne s'affiche pas.

## D043. WFS : des données en ligne, gardées dans une copie (M3.11, à essayer par Diego, 2027-01-02)
- **Contexte** : un WFS donne des entités, et non des images. Une couche peut en avoir cent, ou cinquante millions : les bâtiments de l'IGN.
- **Images ou données** : un interrupteur dans chaque service, Géoplateforme comprise. Choix de Diego. L'adresse des données se déduit de celle des images ; chaque côté garde sa propre liste de couches, avec la même clé.
- **Que télécharger** : la zone affichée ou toute la couche, au choix en l'ajoutant, avec le nombre d'entités de chacune. Choix de Diego. Toute la couche est proposée d'abord jusqu'à 20 000 entités, la zone au-delà ; un avertissement paraît après 500 000. La couche ne change plus ensuite quand la carte bouge.
- **Une copie en GeoPackage** (`gisele-io/src/copy.rs`) : Gisèle la relit comme n'importe quel fichier, donc table, filtres, jointures, cartes et étiquettes marchent sans rien de particulier. Le projet se rouvre tout de suite, même hors ligne. Choix de Diego. Les copies sont dans le dossier de Gisèle ; au-delà de 5 Go, celles qui n'ont pas servi depuis le plus longtemps sont effacées.
- **Copie absente** : sur un autre ordinateur par exemple, elle est retéléchargée à l'ouverture du projet, sans rien demander. Le projet garde l'adresse, sans la clé, et la zone.
- **Téléchargement** (`gisele-io/src/wfs.rs`) : en GeoJSON, compressé, lu et écrit au fil de son arrivée, donc sans tenir en mémoire. Quatre parties à la fois, loin des 30 requêtes par seconde que permet l'IGN. Une partie sans réponse est redemandée une fois.
- **Services capricieux** :
  - GeoServer refuse de donner « la suite » d'une table sans numéro de ligne, comme celles du Shom : tout est alors demandé d'un coup.
  - S'il n'en donne qu'une partie, Gisèle refuse la couche et propose une zone plus petite, plutôt que de montrer une couche trouée.
  - Un comptage trop long, au-delà de 30 secondes, n'empêche pas de télécharger.
- **Champs** : tels que le service les donne, même un « fid » à lui. Le numéro de ligne de la copie ne se montre pas.
- **Dépendance** : flate2 (MIT ou Apache-2.0), déjà présente par d'autres, pour lire les réponses compressées.
- **Mesuré** dans Gisèle, à l'IGN : 6 566 bâtiments en 2,4 s, 18 régions très détaillées en 11 s, réouverture du projet en 1,8 s. Téléchargement seul : 26 265 bâtiments en 2,9 s, les 101 départements en 13 s.
- **Vérifié** sur la Géoplateforme, GéoBretagne, le Shom et le BRGM : autant d'entités reçues que d'annoncées, en WGS 84 et en Lambert 93.
- **Limites** :
  - GeoJSON obligatoire : une couche donnée seulement en GML est annoncée comme telle.
  - Actualiser ne s'annule pas.
  - Pas de modification des données en ligne.
