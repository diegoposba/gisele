# Gisèle

SIG de bureau open source, gratuit et pour Windows et macOS (Linux mis de côté pour le moment), sous licence MIT, avec Tauri 2 et un moteur cartographique natif en Rust et wgpu. 2D et 3D, interface FR et EN.

**État : cadrage validé le 2026-12-21, y compris l'absence de GDAL. M0.1 (socle) validé, M0.2 (superposition wgpu et webview) validé sous Windows, macOS à essayer. M0.3 (fond de carte OSM) validé sous Windows. M0.4 (pilotage par l'interface) validé sous Windows. M0.5 (bascule 2D/3D) validé sous Windows. M0.6 (bilan) : 60 i/s et 34 ms de délai sous Windows, confirmés par Diego ; reste l'essai Mac. M1.1 à M1.4 (direction artistique) validés. M1.5 (coquille, choix du fond, fond OSM adouci) validé. Fonctions et organisation de l'interface décidées (D015, D016). M2.1 (ouvrir un GeoJSON) validé. M2.2 (menus, barre de raccourcis, clic droit) validé. M2.3 (projections, D018) validé. M2.4 (GeoPackage, D019) validé. M2.5 (Shapefile, systèmes sans code, D020) validé. M2.7 (performance, D021), avancé avant M2.6, validé. M2.6 (opacité et groupes de couches, D022) validé. M2.8 (symbologie simple, D023) validé. M2.9 (sélection et attributs au clic, D024) validé. Tout cela est fusionné dans `main`. M2.10 (table d'attributs, D025) validé et fusionné. M2.11 (projet, D026) validé et fusionné. M2.bis (petites corrections avant M3, D027) validé et fusionné. M3 (explorer et représenter, détail dans `docs/M3.md`) : M3.1 à M3.10 validés par Diego, dernière étape faite : les flux d'images XYZ, WMTS et WMS, avec leurs clés (D040 à D042). Ensuite : M3.11, le WFS.**

## Avec qui

Diego, étudiant en M2 géomatique : à l'aise avec les SIG, Python, R, Git et les notions de rendu OpenGL. Diego n'écrit pas de code ici : son rôle est de valider, tester et proposer. Répondre en français, expliquer simplement, sans supposer une lecture courante du Rust ou du TypeScript.

Machine de développement : Windows 11, Rust 1.93 (MSVC), Node 24, pnpm 10, relevés le 2026-12-21. Dossier du projet : `C:\dev\gisele`. Pas de Mac sur place : un ami de Diego teste ponctuellement, donc regrouper les essais macOS.

## Documents

Ne les lire que si la tâche le demande.

- `docs/RECHERCHE.md` : comparaison des briques, versions, licences, limites par OS
- `docs/ARCHITECTURE.md` : modules, circulation des données, 2D et 3D
- `docs/ROADMAP.md` : jalons et avancement, **à tenir à jour**
- `docs/DECISIONS.md` : journal des choix techniques, **à tenir à jour**
- `docs/DA.md` : direction artistique retenue, à lire avant tout travail d'interface
- `docs/ICONES.md` : liste des icônes et de leur rôle ; charte et mode d'emploi dans `design/icones/`
- `docs/ESSAI_MAC.md` : marche à suivre pour la personne qui teste sur Mac
- `Gisele_prompt_initial.md` : brief d'origine, et prompt de la session DA. Gardé sur la machine de Diego, hors du dépôt

## Stack retenue

- Tauri 2.13, wgpu 31, moteur maison ; Galileo sert de référence, pas de dépendance
- Svelte 5, TypeScript 6.0, Vite 8, Paraglide (i18n), aucune bibliothèque de composants
- Formats : rusqlite, geojson, shapefile, flatgeobuf, geoparquet, geozero. Pas de GDAL
- Analyse : geo, rstar. Projections : proj4rs, crs-definitions
- Texte : fontique, harfrust et atlas SDF maison (D039)
- Services en ligne : reqwest et quick-xml ; clés dans le coffre du système, avec keyring-core (D040)
- Plus tard : tokio-postgres, DuckDB spatial

## Architecture en bref

- Rust détient les données et l'état. Le JavaScript ne reçoit que des métadonnées et les lignes visibles.
- `gisele-render` ne dépend jamais de Tauri.
- Coordonnées en `f64` dans le CRS source ; `f32` relatif à la tuile pour la carte graphique.
- Une seule scène et une seule caméra pour la 2D et la 3D.
- Linux n'est pas pris en charge : wgpu et la webview y scintillent sur une même surface (voir D002). Ne pas y consacrer de travail sans demande.
- Rust renvoie des codes d'erreur, l'interface les traduit.

## Règles de travail

- Une fonctionnalité = une branche, commits au format Conventional Commits. **Jamais de merge sur main sans validation explicite, jamais de push sans demande.**
- **Avant** : plan court (quoi, fichiers touchés, comment tester), puis attendre l'accord.
- **Après** : résumé en quelques lignes, commandes exactes pour lancer et tester, reste à faire.
- Tests automatisés pour la logique Rust. rustfmt et clippy ; Prettier, ESLint et svelte-check côté interface.
- Vérifier API et versions dans la documentation à jour (Context7, sinon web) avant d'écrire du code.
- Choix structurant ou blocage : demander, ne pas deviner.
- Quota limité : un seul agent, pas de sous-agents, pas de relecture inutile, sorties courtes, réponses directes.

## Contraintes

- Briques open source et gratuites, sans clé payante ni service propriétaire.
- Licence de chaque dépendance vérifiée ; signaler toute GPL ou incompatibilité. **Ne jamais reprendre de code de Magrit, de QGIS ni d'un autre projet GPL.**
- Fonctionne hors ligne avec des fichiers locaux ; les données restent sur la machine.
- Fluide avec plusieurs centaines de milliers d'entités.
- Tuiles OSM : User-Agent propre à Gisèle, cache, attribution visible, aucun préchargement.
- Tous les textes d'interface passent par l'i18n, en français et en anglais.

## Direction artistique

Choisie par Diego en M1 : `docs/DA.md`, planche de référence `design/gisele.html`, variables dans `design/tokens.css` (généré, modifier `design/source/directions.mjs`).

- Thèmes clair et sombre, aussi soignés l'un que l'autre
- Aéré et éditorial : panneaux flottants sur la carte, ombre très légère, sans contour
- Angles vifs partout, colonne de couleur à gauche des couches
- Young Serif (titres), Bricolage Grotesque (interface), B612 Mono (coordonnées et valeurs), pas d'italique
- Ocre pour agir, ocre clair pour la couche active et les rangées sélectionnées, sauge (et non bleu) pour la sélection sur la carte ; pas de grand aplat ocre
- Icônes dessinées par Diego : emplacements neutres en attendant, aucune bibliothèque d'icônes
- **À proscrire** : dégradés violets ou bleu-violet, verre dépoli, composants au style par défaut, emojis en guise d'icônes, coins très arrondis et ombres diffuses partout, Inter par réflexe

Inspirations : QGIS (fonctions SIG), Magrit (thématique), Felt et ArcGIS (design), MapLibre et Mapbox (simplicité, rapidité, peu de clics).

## Commandes

À lancer depuis `C:\dev\gisele`.

- `pnpm install` : installer les dépendances de l'interface
- `pnpm tauri dev` : lancer l'application en développement
- `pnpm tauri build --no-bundle` : version finale, dans `target/release/gisele.exe`
- `cargo test --workspace` : tests Rust
- `cargo clippy --workspace --all-targets -- -D warnings` : lint Rust
- `pnpm lint` et `pnpm check` : formatage, lint, traductions et types de l'interface
- `pnpm format` : tout reformater
- `node design/source/verifier.mjs` : contrastes et palettes ; `tokens.mjs` et `planche.mjs`, au même endroit, régénèrent les tokens et les planches
- `cargo deny check` et `pnpm check:licenses` : licences des dépendances (`cargo-deny` 0.21, dernière version compatible avec Rust 1.93)

Repères : le rendu tourne dans un fil dédié (`src-tauri/src/map_view.rs`) qui ne redessine que sur message ; `crates/gisele-render` dessine aussi dans une image en mémoire, pour les tests. La caméra est dans `gisele-core` (carré unité, pixels logiques, inclinaison et cap), avec les projections de la carte (`projection.rs` : 3857, 2154, 4326) et les systèmes de coordonnées des couches (`crs.rs`) ; les tuiles et leur cache dans `gisele-io`, testés avec un faux réseau. `cargo test -p gisele-io -- --ignored` interroge le vrai serveur OSM, et `cargo test -p gisele real_ -- --ignored` l'IGN, le BRGM et le coffre de l'ordinateur. Services en ligne : connexions, clés et listes de couches dans `src-tauri/src/services.rs`, lecture de chaque type dans `gisele-io`. Mesures de fluidité : bouton « Lancer les mesures » (Préférences, Diagnostic), en version finale et session Windows déverrouillée (sinon Windows bride l'affichage). Ne pas lancer `pnpm tauri build` pendant que `pnpm tauri dev` tourne : l'exécutable est verrouillé et les traductions générées se vident (`pnpm i18n` les rétablit). Agents : lancer Gisèle avec `pnpm tauri dev`, jamais en ouvrant directement l'exécutable, sinon le cache de la page s'abîme dans AppData et l'interface reste vide ; en développement, ce profil est dans `target/webview` (`.cargo/config.toml`). Interface : style commun dans `ui/src/styles.css`, un fichier par composant dans `ui/src/`, thème dans `theme.ts` ; mesures et volumes de démonstration sont dans Préférences, Diagnostic. Textes dans `ui/messages/`, code généré dans `ui/src/paraglide/` (ne pas modifier). TypeScript reste en 6.0 tant que `typescript-eslint` n'accepte pas la 7.
