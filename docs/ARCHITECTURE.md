# Architecture

Validée le 2026-12-21. Les choix de briques sont justifiés dans [RECHERCHE.md](RECHERCHE.md).

## Vue d'ensemble

```
┌──────────────────────── Fenêtre Tauri ────────────────────────┐
│  Interface web (Svelte) : panneaux, table, menus, légende     │
│      │ commandes (actions)            ▲ événements (états)    │
├──────▼────────────────────────────────┴───────────────────────┤
│  gisele-app : état du projet, commandes, annulation           │
│      │               │                │              │        │
│  gisele-core    gisele-io      gisele-analysis  gisele-render │
│  couches, CRS   fichiers, flux tampons, etc.    moteur wgpu   │
└───────────────────────────────────────────────────────┬───────┘
                                                  Présentateur
                                       surface wgpu sous la webview     
```

Principe central : **Rust détient les données et l'état, l'interface les affiche**. Le JavaScript ne reçoit que des métadonnées, la page visible de la table et l'entité inspectée.

## Modules Rust

| Crate | Rôle | Dépend de |
|---|---|---|
| `gisele-core` | Couches, schéma, géométries, CRS, styles, projet, filtres | rien d'interne |
| `gisele-io` | Lecture et écriture des formats, flux, bases, cache de tuiles | core |
| `gisele-analysis` | Opérations spatiales, discrétisations | core |
| `gisele-render` | Caméra, tuiles, tessellation, shaders, étiquettes, sélection, export image | core |
| `gisele-app` (`src-tauri`) | Assemblage, commandes Tauri, tâches de fond, présentateurs | toutes |

`gisele-render` ignore Tauri : il se teste sans fenêtre, en comparant des images de référence. Seuls `core`, `render` et `app` existent en M0 ; les autres arrivent avec leur première fonctionnalité.

## Données en mémoire

- Stockage en colonnes, selon la disposition GeoArrow : compact, rapide à parcourir, proche de GeoParquet et DuckDB.
- Coordonnées en `f64` **dans le CRS d'origine**. La reprojection sert à l'affichage et ne modifie jamais la source.
- Chaque entité a un identifiant stable, commun à la carte, à la table et à l'édition.
- Un index spatial par couche, pour l'affichage, la sélection et l'analyse. Ce sont les groupes d'entités voisines du dessin (D021, D024). Il sert aussi à trouver les entités visibles à l'écran, pour la table (`seen.rs` dans `gisele-core`, D025).
- Les attributs d'un Shapefile, d'un GeoPackage ou d'un CSV restent dans le fichier, relu à la demande. Ceux d'un GeoJSON sont gardés en mémoire. Un CSV est une couche sans géométrie. Relié à une couche, il ajoute ses colonnes aux siennes sans être recopié (D031).
- Une source est un contrat (`schéma`, `emprise`, `lire une zone`) : un fichier, un flux ou une table PostGIS se branchent de la même façon. Une source raster y trouvera sa place.
- Édition : les changements forment une liste d'opérations réversibles au-dessus de la source, ce qui donne l'annulation et un enregistrement explicite.

## Circulation

**Action** (exemple : masquer une couche) : clic, commande Tauri, modification de l'état Rust, image redessinée, événement `layers-changed`, interface mise à jour.

**Navigation** : la webview couvre la carte et reçoit donc la souris. Une zone transparente de la page capte glisser, molette et clavier, puis envoie à Rust au plus un message regroupé par image. Rust calcule la caméra et l'inertie. Les panneaux gardent naturellement leurs propres événements. Latence à mesurer en M0.

**Chargement** : une tâche de fond lit, reprojette et tessele par morceaux, puis transmet au moteur. L'interface ne se fige pas, la progression passe par événement et toute tâche est annulable.

**Projet** (D026) : `project.rs` traduit la liste des couches et la carte en fichier `.gisele`, et retour ; `session.rs` tient le projet ouvert, les derniers projets et la question avant de les quitter. À l'ouverture, les couches prennent leur place tout de suite, puis se remplissent une par une. Changer de projet rend sans effet les lectures commencées pour l'ancien.

**Annuler, rétablir, rafraîchir** (D027) : toute action de l'utilisateur passe par `Layers::act`, qui confie à `history.rs` la liste d'avant, sans les données. Y revenir change la liste aussitôt ; ce qui demande un calcul (projection) ou un fichier suit en arrière-plan, par le même chemin que l'ouverture d'un projet. Rafraîchir emprunte ce chemin pour toutes les couches.

**Types partagés** : les types TypeScript sont générés depuis Rust, afin que les deux côtés ne divergent pas.

**Fils d'exécution** : interface système, rendu (seul propriétaire de wgpu), et un groupe de fils pour les calculs. Ils communiquent par files de messages. Une image n'est dessinée que si quelque chose change, pour épargner la batterie.

## Présentateur : le point sensible

Le moteur dessine dans une texture. Le présentateur l'amène à l'écran :

- `Surface` (Windows, macOS) : surface wgpu sous la webview transparente. C'est le seul présentateur prévu.
- Une variante par recopie d'image reste possible pour Linux, ou en secours. Elle n'est pas développée.

Le présentateur gère aussi redimensionnement, DPI et perte du périphérique graphique. Le moteur ne travaille qu'en pixels physiques ; l'interface en pixels logiques ; la conversion se fait à un seul endroit.

## Cohabitation 2D et 3D

**Un seul moteur, une seule scène, une seule caméra.** La 2D est la même scène vue strictement du dessus.

- La caméra a un centre, une échelle, une rotation et une inclinaison. La bascule anime l'inclinaison de 0 à environ 60°.
- En 2D, projection orthographique ; en 3D, perspective. Le champ de vision s'ouvre progressivement pour éviter un saut.
- Ordre de dessin : fond, relief, surfaces, lignes, volumes, étiquettes. En 2D, l'ordre des couches décide ; en 3D, le tampon de profondeur décide pour les volumes et le relief.
- Les données planes sont drapées sur le relief quand il existe.
- Les étiquettes restent face à l'écran et passent en dernier, avec leurs collisions.

**Précision** : les cartes graphiques calculent en `f32`, insuffisant pour des coordonnées Lambert 93 en mètres à fort zoom. Les sommets sont donc stockés par rapport à l'origine de leur tuile, et le décalage avec la caméra est calculé en `f64` côté processeur.

**Performance** : une couche est découpée en groupes d'entités voisines, tesselés une fois en plusieurs versions, de plus en plus simples (D021, `mesh.rs` dans `gisele-render`). À chaque image, on dessine les groupes à l'écran, dans la version qui convient à leur éloignement. Une grosse couche part vers la carte graphique en plusieurs images, sans figer la carte. Changer l'aspect d'une couche (`style.rs` dans `gisele-core`, D023) ne retouche pas la géométrie. Une couche transparente est dessinée à part, puis posée d'un bloc (D022, `veil.rs`). Pour les cartes thématiques, le style sera lu dans une table par entité, dans le shader, ce qui rendra la discrétisation interactive : il faudra alors dire à quelle entité appartient chaque triangle.

**CRS de la carte** : Web Mercator par défaut, pour coller aux tuiles, ou Lambert 93, ou WGS 84 (D018). La caméra et le moteur travaillent dans un repère abstrait, le « monde », de côté 1 en Web Mercator ; `projection.rs`, dans `gisele-core`, dit où chaque lieu s'y trouve. Hors Web Mercator, chaque tuile raster est découpée en facettes, replacées une à une ; un service qui a ses propres tuiles dans la projection de la carte y échappe (`grid.rs`, D041). Quand la projection change, les couches sont recalculées en tâche de fond depuis leurs coordonnées d'origine, puis remplacées d'un coup.

**Export** : PNG par rendu hors écran à la résolution voulue. SVG et PDF par un second traducteur qui lit la même scène stylée, pour garder du vrai vectoriel.

## Sécurité et confidentialité

- Aucun appel réseau sans couche en ligne ajoutée par l'utilisateur, aucune télémétrie.
- La page web n'accède ni au disque ni au réseau : tout passe par des commandes Rust déclarées.
- Mots de passe dans le trousseau du système, jamais dans le fichier projet.

## Arborescence visée

```
Cargo.toml          espace de travail Rust
crates/             core, render, puis io et analysis
src-tauri/          application Tauri
ui/                 interface Svelte
  messages/         fr.json, en.json
docs/               documents du projet
design/             planches de style (jalon M1)
.github/workflows/  CI
```
