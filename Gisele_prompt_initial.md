# Projet Gisèle : SIG de bureau open source

## Qui je suis et comment on travaille

Je m'appelle Diego, étudiant en M2 TSI (géomatique). Je connais bien les SIG (QGIS au quotidien), Python, R et les données publiques françaises. J'ai déjà développé un SIG 3D en C++ avec OpenGL, donc je connais les notions de pipeline de rendu, de shaders et de buffers. Je gère Git et GitHub, mais je ne vais pas coder sur ce projet : c'est toi qui écris tout le code. Mon rôle est de valider, tester, et proposer des fonctionnalités. Explique tes choix simplement, sans supposer que je lis le Rust ou le TypeScript couramment.

Ma machine de développement : [Windows / macOS / Linux, à compléter]. Rust (rustup, cargo), Node.js, Git et un compte GitHub sont déjà installés.

## Vision du projet

Gisèle est un SIG de bureau, multiplateforme (Windows, macOS, Linux), open source (licence MIT ou Apache 2.0, à toi de recommander l'une des deux) et entièrement gratuit. Il est construit avec Tauri 2 : Rust pour le back-end et le moteur de rendu cartographique, technologies web pour l'interface.

Mes inspirations :
- pour les fonctionnalités SIG : QGIS
- pour la cartographie thématique : Magrit (CNRS, UAR RIATE) : discrétisations, symboles proportionnels, cartogrammes, légendes soignées, export de cartes de qualité
- pour le design : Felt et ArcGIS (interface moderne, aérée, éditoriale)
- pour l'esprit : MapLibre et Mapbox (simplicité, rapidité, le moins de clics possible)

Attention : Magrit est sous licence GPL 3.0. On s'en inspire pour les fonctionnalités et l'ergonomie uniquement. Tu ne reprends jamais de code de Magrit ni d'aucun projet GPL.

## Choix structurant : un moteur de rendu natif en Rust avec wgpu

Je ne veux pas d'un SIG qui se contente d'embarquer MapLibre ou une autre bibliothèque cartographique web. Le cœur de Gisèle est son propre moteur de rendu, écrit en Rust avec wgpu (qui s'appuie sur Vulkan, Metal et DirectX 12, avec OpenGL en secours), dans l'esprit de mon ancien projet OpenGL.

Architecture visée :
- la carte (2D et 3D) est dessinée nativement par wgpu dans la fenêtre Tauri
- l'interface web (panneaux, table attributaire, menus) est affichée par-dessus, dans la même fenêtre (Tauri 2 permet plusieurs surfaces par fenêtre)
- les deux communiquent par les commandes et événements Tauri
- les données restent en mémoire côté Rust, sans transiter en masse vers le JavaScript

Points à étudier sérieusement, car c'est le risque principal du projet :
- la superposition surface wgpu et webview sur les trois OS (transparence, redimensionnement, DPI, Linux avec WebKitGTK)
- le partage des événements souris et clavier entre la carte et l'interface
- le rendu du texte et des étiquettes, avec gestion des collisions
- la tessellation des polygones et lignes, le niveau de détail, le passage fluide 2D vers 3D (relief, extrusion du bâti)
- Galileo (moteur cartographique Rust basé sur wgpu, licence à vérifier) : dépendance, base à forker, ou simple référence ? Compare avec un moteur écrit de zéro.

## Périmètre fonctionnel visé à terme

1. Visualiser et explorer : charger des couches, naviguer, gérer l'ordre et la visibilité des couches, inspecter les entités, table attributaire, filtres et requêtes.
2. Analyse spatiale : tampons, intersections, découpages, jointures spatiales, statistiques simples.
3. Édition : créer et modifier des géométries et des attributs, avec annulation.
4. Cartographie thématique et export : symbologie catégorisée et graduée, méthodes de discrétisation, symboles proportionnels, étiquettes, légende, mise en page, export PNG, SVG et PDF.

Vue 2D et 3D dès le départ.

Sources de données prioritaires :
- fichiers vecteur : GeoPackage, GeoJSON, Shapefile, GeoParquet, FlatGeobuf
- flux en ligne : WMS, WMTS, WFS, tuiles vectorielles MVT (Géoplateforme IGN, OpenStreetMap)
- bases de données : PostGIS distant et DuckDB spatial en local

Le raster (GeoTIFF, COG, MNT en fichier) n'est pas prioritaire, mais l'architecture ne doit pas l'empêcher plus tard.

Interface bilingue français et anglais, avec un système de traduction en place dès le premier jalon.

## Direction artistique (à traiter dans une session dédiée)

Je ne veux pas d'une interface au rendu « généré par IA ». La DA doit venir d'un vrai travail de recherche, avec des typographies cohérentes et des couleurs réfléchies. Ce que je sais déjà :
- thème clair et thème sombre, tous les deux soignés
- un outil aéré et éditorial, plus proche de Felt que d'une interface dense
- couleurs : ocre et tons terre, sauge et séquoia, un aspect un peu nature
- je dessinerai moi-même les icônes sur Illustrator le moment venu. En attendant, utilise des emplacements provisoires neutres, sans bibliothèque d'icônes qui figerait le style.

À éviter absolument : dégradés violets ou bleu-violet, effet verre dépoli, composants d'une bibliothèque UI laissés avec leur style par défaut, emojis en guise d'icônes, coins très arrondis et ombres diffuses partout, police Inter choisie par réflexe.

Ne travaille pas la DA pendant cette première session. Elle fera l'objet de la session suivante, mais prévois-la dans la roadmap avant tout travail d'interface au-delà du strict minimum.

## Contraintes

- Uniquement des briques open source et gratuites. Aucune clé API payante obligatoire, aucun service propriétaire.
- Vérifie la licence de chaque dépendance et signale-moi toute dépendance GPL ou incompatible avec la licence choisie.
- L'application doit fonctionner hors ligne avec des fichiers locaux. Les données restent sur la machine.
- Performance : elle doit rester fluide avec des couches de plusieurs centaines de milliers d'entités.
- Installation simple pour l'utilisateur final sur les trois OS. Attention à GDAL et aux autres dépendances natives : compare les solutions pur Rust et les bindings natifs, et dis-moi clairement ce que chaque choix implique pour l'empaquetage.
- J'ai un abonnement Claude Pro, donc quota limité. Travaille avec un seul agent, sans sous-agents. Sois économe : ne relis pas des fichiers sans raison, évite les longues sorties de commandes, va droit au but dans tes réponses.

## Règles de travail (à reprendre dans CLAUDE.md)

- Une fonctionnalité correspond à une branche Git, avec des commits clairs au format Conventional Commits. Tu ne merges jamais sur main sans ma validation explicite, et tu ne push pas sans que je le demande.
- Avant chaque fonctionnalité : un plan court (ce que tu vas faire, les fichiers touchés, comment je pourrai tester). Tu attends mon accord avant de coder.
- Après chaque fonctionnalité : un résumé en quelques lignes, les commandes exactes pour lancer et tester, et ce qui reste à faire.
- Tests automatisés pour la logique Rust. Formatage et lint en place (rustfmt, clippy, et l'équivalent côté front).
- Les API de Tauri 2, wgpu et des crates géospatiales évoluent vite : appuie-toi sur la documentation à jour (serveur MCP Context7 s'il est disponible, sinon recherche web) plutôt que sur ta mémoire. Vérifie les versions exactes avant d'écrire du code.
- Tiens à jour docs/ROADMAP.md et docs/DECISIONS.md (journal court des choix techniques : contexte, options, décision, conséquences).
- Pour tout choix structurant ou en cas de blocage, demande-moi plutôt que de deviner.

## Ce que je te demande pour cette première session

N'écris pas encore le code de l'application. Fais uniquement ceci, dans l'ordre :

1. **Recherche courte.** Pour chaque brique ci-dessous, compare deux ou trois options maximum (avantages, inconvénients, licence, maturité, compatibilité avec Tauri 2) et donne ta recommandation :
   - intégration wgpu dans une fenêtre Tauri 2 avec webview superposée (état actuel, exemples existants, limites connues par OS)
   - moteur cartographique : Galileo ou autre base existante, contre un moteur écrit de zéro
   - rendu du texte et des étiquettes en wgpu
   - framework front-end pour l'interface (léger, adapté à une interface superposée à la carte)
   - lecture et écriture des formats vecteur côté Rust (bindings GDAL, geozero, crates dédiées aux formats, GeoArrow et GeoParquet)
   - analyse spatiale (crate geo, bindings GEOS, DuckDB spatial)
   - lecture des tuiles vectorielles MVT et des flux OGC en Rust
   - connexion PostGIS et DuckDB local
   - projections et systèmes de coordonnées, avec une attention particulière au Lambert 93 et aux CRS français
   - traduction de l'interface (i18n)
   - empaquetage multiplateforme et intégration continue avec GitHub Actions

   Rédige le résultat dans docs/RECHERCHE.md, de façon concise.

2. **Architecture.** Propose l'architecture dans docs/ARCHITECTURE.md : modules Rust (données, rendu, analyse), rôle de l'interface web, circulation des données et des événements, et cohabitation de la 2D et de la 3D dans le moteur.

3. **Roadmap.** Propose une roadmap dans docs/ROADMAP.md, découpée en jalons, chaque jalon découpé en fonctionnalités testables séparément. Contraintes sur les premiers jalons :
   - M0 est une preuve de concept technique : une fenêtre Tauri avec une surface wgpu qui affiche un fond de carte simple (tuiles raster OpenStreetMap), un panneau d'interface web superposé qui pilote la carte, une bascule 2D et 3D basique, et une CI qui compile sur les trois OS. Interface minimale, sans travail de style.
   - Le jalon suivant est la direction artistique, avant tout développement d'interface sérieux.

4. **CLAUDE.md.** Crée un fichier CLAUDE.md à la racine qui résume le projet, la stack retenue, les conventions, les commandes utiles, les règles de travail et les principes de DA ci-dessus, pour que les prochaines sessions repartent avec ce contexte sans que j'aie à tout réexpliquer.

5. **Arrêt et synthèse.** Arrête-toi, puis résume-moi en quelques lignes tes recommandations, les risques identifiés sur l'approche wgpu, et la liste des décisions que je dois prendre. On ne commence le jalon M0 qu'après ma validation.

---

# Prompt de la session DA (à envoyer plus tard, quand le jalon DA arrive)

On attaque le jalon direction artistique. Relis la section DA de CLAUDE.md. Ne code aucun écran de l'application pendant cette session.

1. **Recherche.** Analyse mes références (Felt, ArcGIS, Magrit, QGIS) et deux ou trois logiciels ou sites éditoriaux de ton choix qui ont une identité forte. Pour chacun, dis ce qui fonctionne et ce qu'on peut en retenir pour Gisèle. Vérifie ce que tu affirmes sur leur design plutôt que de le supposer.

2. **Directions.** Propose deux ou trois directions artistiques distinctes et argumentées, toutes compatibles avec mes contraintes (clair et sombre, aéré et éditorial, ocre, terre, sauge, séquoia, aspect nature). Pour chacune :
   - un couple typographique libre (licence SIL OFL ou équivalente) : une police d'interface, éventuellement une police de titres, et une police à chasse fixe pour les coordonnées et les valeurs attributaires. Vérifie les chiffres tabulaires, les accents français et la lisibilité en petite taille.
   - une palette d'interface complète, définie en OKLCH, avec ses variantes claire et sombre, les couleurs sémantiques (succès, alerte, erreur, sélection) et des contrastes vérifiés selon WCAG AA
   - des palettes cartographiques distinctes de la palette d'interface : séquentielles, divergentes et qualitatives, lisibles par les daltoniens, dans l'esprit de ColorBrewer
   - les principes d'espacement, de grille, de rayons et d'ombres

3. **Planche de style.** Pour chaque direction, produis une page HTML statique dans design/ (typographies, couleurs, quelques composants, un faux panneau de couches posé sur une capture de carte) pour que je puisse juger sur pièce dans les deux thèmes.

4. **Cahier des charges icônes.** Rédige dans docs/ICONES.md ce dont j'ai besoin pour dessiner les icônes sur Illustrator : grille et taille de base, épaisseur de trait, style des extrémités et angles, conventions d'export SVG, nommage des fichiers, et la liste complète des icônes nécessaires pour les premiers jalons.

5. **Arrêt.** Arrête-toi et laisse-moi choisir une direction. Une fois mon choix fait, tu la consignes dans docs/DA.md, tu crées les design tokens (variables CSS) et tu mets à jour CLAUDE.md.
