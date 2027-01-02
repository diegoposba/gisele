# Recherche technique

État au 21 décembre 2026. Versions et licences relevées sur crates.io et npm ce jour-là. « À vérifier » signale ce qui n'a pas été confirmé par une source ou un essai. Rien n'a encore été compilé.

> **Décisions du 2026-12-21** : licence MIT et Linux mis de côté, contrairement aux recommandations ci-dessous. Voir [DECISIONS.md](DECISIONS.md).

## Synthèse

| Brique | Recommandation | Licence |
|---|---|---|
| Fenêtre et interface | Tauri 2.13, une webview transparente au-dessus de la carte | MIT / Apache-2.0 |
| Rendu | wgpu 31, moteur maison | MIT / Apache-2.0 |
| Tessellation | lyon 1.0 (lignes), earcut ou lyon (polygones), à départager par mesure | MIT / Apache-2.0 ; ISC pour earcutr |
| Texte | fontique, harfrust et atlas SDF maison (à la place de cosmic-text, voir D039) | MIT / Apache-2.0 |
| Front-end | Svelte 5, TypeScript, Vite | MIT ; Apache-2.0 |
| Formats | crates dédiées pur Rust, geozero pour les conversions | MIT / Apache-2.0 ; BSD-2 en plus pour flatgeobuf |
| Analyse | geo 0.34, puis DuckDB spatial en option | MIT / Apache-2.0 ; MIT |
| Projections | proj4rs 0.3 et table de CRS embarquée | MIT / Apache-2.0 ; CC0 |
| PostGIS | tokio-postgres 0.7 | MIT / Apache-2.0 |
| i18n | Paraglide JS 3 | MIT |
| CI | GitHub Actions et tauri-action | à vérifier à l'installation |

**Licence du projet : Apache-2.0 recommandée.** Aussi permissive que MIT, avec en plus une concession explicite de brevets. Aucune dépendance retenue n'est GPL. Deux points LGPL à connaître : WebKitGTK (fourni par le système sous Linux, sans conséquence) et GEOS (écarté du cœur, voir plus bas).

## 1. wgpu dans une fenêtre Tauri avec webview superposée

C'est le risque principal du projet.

| Option | Avantages | Inconvénients |
|---|---|---|
| **A. Une webview transparente plein cadre sur la surface wgpu** | Interface libre, API stable | La webview capte toute la souris. Problème connu sous Linux |
| B. Plusieurs petites webviews autour ou au-dessus de la carte | La carte reçoit directement la souris | Fonction `unstable` de Tauri, plusieurs pages à synchroniser |
| C. Rendu wgpu hors écran, image recopiée dans la fenêtre | Ne dépend pas de la composition du système | Coûte de la bande passante : environ 500 Mo/s en 1080p à 60 i/s (calcul) |

État par système :

- **Windows** : fonctionne dans une [démo communautaire](https://github.com/clearlysid/tauri-wgpu-cam). Mais l'auteur d'une [PR wry encore ouverte](https://github.com/tauri-apps/wry/pull/1762) affirme que le mode actuel de WebView2 masque ce qui est dessous. Les deux sources se contredisent : à trancher par un essai sur ta machine. L'[exemple wry](https://github.com/tauri-apps/wry/blob/dev/examples/wgpu.rs) désactive `clip_children` pour que cela fonctionne.
- **macOS** : comportement correct selon un [mainteneur de Tauri](https://github.com/tauri-apps/tauri/issues/10155). La transparence demande l'option `macos-private-api`, a priori incompatible avec l'App Store (à vérifier), sans effet sur une distribution directe.
- **Linux** : [scintillement connu](https://github.com/tauri-apps/tauri/issues/9220), car GTK et wgpu dessinent sur la même surface. Les mainteneurs indiquent ne pas pouvoir le corriger. L'exemple wry refuse en outre de démarrer sous Wayland. L'option A n'est donc **pas viable telle quelle sous Linux**. S'ajoutent des [soucis de pilotes WebKitGTK](https://v2.tauri.app/develop/debug/linux-graphics/), surtout avec NVIDIA.

**Recommandation** : option A sous Windows et macOS, option C sous Linux, derrière une même interface Rust (« présentateur »). Le moteur ne sait pas où va son image. M0 valide les deux avant tout autre développement.

## 2. Moteur cartographique

| Option | Avantages | Inconvénients |
|---|---|---|
| [Galileo](https://github.com/galileo-map/galileo) | Rust et wgpu, Apache-2.0, projections, tuiles, début de 3D, actif (dernier commit : novembre 2026) | Dernière version publiée en juillet 2025, sur wgpu 24. API non stabilisée. Relief et styles avancés encore au stade de la roadmap |
| maplibre_native (bindings Rust) | Rendu MVT mûr | Cœur C++, contraire au choix structurant, modèle pensé pour Web Mercator |
| **Moteur maison** | Lambert 93, 2D/3D, thématique et export conçus dès le départ | Plus long, tout est à notre charge |

**Recommandation** : moteur maison, avec Galileo comme référence de lecture. En dépendre lierait nos versions de wgpu et nos choix 3D aux siens ; le forker nous donnerait à maintenir une grande base que nous n'avons pas conçue. Sa licence permet de reprendre un morceau ponctuel en le citant.

## 3. Texte et étiquettes

| Option | Avantages | Inconvénients |
|---|---|---|
| glyphon 0.12 | Simple, éprouvé | Impose wgpu 30. Pensé pour du texte d'interface ; halo et rotation à vérifier |
| vello 0.12 | Très belle qualité vectorielle | Impose wgpu 30, moteur complet pour un seul besoin |
| **cosmic-text et atlas SDF maison** | Halo, rotation et texte le long des lignes. Indépendant de la version de wgpu | Shader et atlas à écrire |

SDF : chaque lettre est stockée comme une carte de distances au contour, donc nette à toute échelle, avec un halo presque gratuit.

**Recommandation** : cosmic-text pour la mise en forme, atlas SDF maison. Collisions calculées côté processeur avec une grille spatiale et des priorités.

## 4. Framework front-end

| Option | Avantages | Inconvénients |
|---|---|---|
| **Svelte 5** | Compilé, léger, peu de code, animations et styles locaux intégrés | Écosystème plus petit que React |
| Solid 2 | Très rapide | Version majeure récente, écosystème réduit |
| React 19 | Écosystème immense | Plus lourd et plus verbeux, sans bénéfice ici |

**Recommandation** : Svelte 5 sans bibliothèque de composants, pour ne pas figer la DA. Table attributaire virtualisée : seules les lignes visibles sont demandées à Rust. TypeScript reste en 6.0, car `typescript-eslint` 8 n'accepte pas encore la 7.1.

## 5. Formats vecteur

| Option | Avantages | Inconvénients |
|---|---|---|
| GDAL (bindings 0.19) | Tous les formats, très robuste | Bibliothèque C++ à compiler et livrer sur trois OS avec PROJ, GEOS et leurs données. Installateur plus lourd, CI plus fragile |
| geozero seul | Conversions en flux | Pas de lecteur GeoPackage complet, Shapefile en lecture seule |
| **Crates dédiées** | Presque tout en Rust, rien à installer | Un adaptateur par format, cas tordus à gérer nous-mêmes |

| Format | Crate | Lecture | Écriture |
|---|---|---|---|
| GeoPackage | rusqlite 0.44 (SQLite inclus) et geozero | oui, tables à gérer nous-mêmes | oui, idem |
| GeoJSON | geojson 1.0 | oui | oui |
| Shapefile | shapefile 0.9 | oui | oui |
| FlatGeobuf | flatgeobuf 7.2 | oui, index spatial | oui |
| GeoParquet | geoparquet 0.10 | oui | oui |

**Recommandation** : crates dédiées. Seul SQLite est en C, compilé et inclus automatiquement. La crate `gpkg` est à l'abandon (2022). GDAL pourra devenir un module optionnel si un format rare ou le raster l'exige. GeoParquet demande **Rust 1.95** ; ta machine a la 1.93, donc une mise à jour sera nécessaire à ce moment-là.

## 6. Analyse spatiale

| Option | Avantages | Inconvénients |
|---|---|---|
| **geo 0.34** | Pur Rust : opérations booléennes, tampon, relations, validation, simplification | Moins éprouvé que GEOS sur les géométries invalides |
| GEOS (bindings 11.3) | Référence, moteur de QGIS et PostGIS | C++ sous LGPL : empaquetage et obligations de redistribution |
| DuckDB spatial | SQL, très rapide en masse | Extension native, voir section 8 |

**Recommandation** : geo avec index rstar, et des tests comparés à des résultats QGIS. DuckDB en complément pour les gros volumes et le SQL.

## 7. MVT et flux OGC

- **MVT** : mvt-reader 2.5 (MIT) ou geozero. Recommandation : **mvt-reader**, dédié et actif. pmtiles 0.28 permettra des fonds hors ligne.
- **WMS, WMTS, WFS** : pas de client Rust complet évalué. Recommandation : **client maison** avec reqwest et quick-xml, limité au nécessaire (capacités, tuiles, entités paginées).
- **Géoplateforme** : WMTS Plan IGN, tuiles MVT et capacités WFS et WMS testés ce jour, réponses 200 **sans clé**. WFS limité à [30 requêtes/s par IP](https://www.data.gouv.fr/dataservices/api-geoplateforme-diffusion-dobjets-wfs). Les capacités WFS pèsent 5,6 Mo : à lire en flux et à mettre en cache.
- **OpenStreetMap** : la [politique d'usage](https://operations.osmfoundation.org/policies/tiles/) impose un User-Agent propre à Gisèle, une attribution visible, un cache local, et interdit le préchargement et l'usage hors ligne. Convient au M0, pas comme fond par défaut d'une application très diffusée.

## 8. PostGIS et DuckDB

- **PostGIS** : tokio-postgres (direct, léger, flux et curseurs) contre sqlx (vérifie les requêtes à la compilation, inutile ici car les tables sont inconnues d'avance). Recommandation : **tokio-postgres**, géométries en WKB, mots de passe dans le trousseau du système.
- **DuckDB** : crate officielle, MIT, avec moteur C++ inclus (compilation longue, binaire plus lourd). L'extension spatiale est MIT mais [embarque sa propre copie de GDAL](https://duckdb.org/docs/current/core_extensions/spatial/gdal). Elle se télécharge à la première utilisation : il faudra la livrer avec l'application ou l'annoncer clairement pour respecter le hors-ligne. Licences des composants embarqués à vérifier avant redistribution. Recommandation : **option de compilation, jalon tardif**.

## 9. Projections

| Option | Avantages | Inconvénients |
|---|---|---|
| **proj4rs 0.3** | Pur Rust, écart visé avec PROJ de 1e-6 m, grilles NTv2 et GeoTIFF | 2D seulement, pas de WKT directement, pas de base EPSG |
| PROJ (crate 0.32) | Référence complète | C++, CMake, base `proj.db` à livrer |
| geodesy 0.15 | Pur Rust, élégant | Pas de compatibilité directe avec les chaînes PROJ, usage plus restreint |

Couverture française :

- Lambert 93 (EPSG:2154) et CC42 à CC50 (3942 à 3950) : projection `lcc`, prise en charge.
- Outre-mer (5490, 2972, 2975, 4471) : UTM, pris en charge.
- Lambert II étendu (27572) : l'ancien système NTF demande une grille de l'IGN pour être précis. Sans elle, l'erreur est de l'ordre de quelques mètres. Licence et format de la grille à vérifier.
- RGF93 v1, v2 et v2b : écarts trop faibles pour l'affichage, mais codes EPSG à ne pas confondre à l'export.

**Recommandation** : proj4rs, crs-definitions pour la table EPSG, proj4wkt pour les `.prj`. Tests sur des points de référence IGN.

## 10. Traduction

| Option | Avantages | Inconvénients |
|---|---|---|
| **Paraglide JS 3** | Clés vérifiées à la compilation, seuls les textes utilisés sont livrés | Étape de génération |
| svelte-i18n 4 | Simple | Clés non vérifiées |
| Fluent | Excellente gestion des pluriels | Plus lourd à relier à Svelte |

**Recommandation** : Paraglide. Rust renvoie des codes d'erreur et des paramètres, jamais de phrases : toute la traduction reste dans l'interface.

## 11. Empaquetage et CI

- Matrice GitHub Actions sur trois OS. Formats : NSIS (Windows), DMG (macOS), AppImage et deb (Linux).
- **Signature** : sans certificat, Windows affiche SmartScreen et macOS bloque l'ouverture par défaut. Le compte développeur Apple coûte 99 $ par an (montant à reconfirmer). Contrainte « gratuit » : versions non signées au début, avec une notice d'installation.
- **Dépôt public conseillé** : les minutes GitHub Actions standard y sont gratuites, alors qu'elles sont décomptées en privé.
- **cargo-deny** en CI pour refuser automatiquement toute dépendance GPL.
- La CI prouve que l'application compile, pas que la superposition s'affiche bien : **macOS et Linux demandent un essai sur une vraie machine**.
