# Roadmap

Systèmes visés : Windows et macOS. Linux est mis de côté pour le moment.

Une fonctionnalité = une branche = un essai par Diego. Les jalons après M3 sont indicatifs et seront réajustés. Statuts : `[ ]` à faire, `[~]` en cours, `[x]` validé.

> **Où reprendre (21 décembre 2026)** : M0.1 est écrit sur `feat/m0-1-socle`, rien n'est poussé.
> Déjà vérifié : build de l'interface, lint, types, traductions, clippy, licences npm et Rust.
> Reste à faire : confirmer `cargo test --workspace` et `pnpm tauri build --no-bundle`, lancer la fenêtre et essayer le bouton FR/EN, puis faire valider M0.1 par Diego. La CI n'a jamais tourné. Avant le premier push, choisir l'adresse e-mail visible dans les commits (dépôt public). Retirer cette note ensuite.

## M0. Preuve de concept technique

Objectif : savoir si l'approche wgpu et webview tient. Interface brute, sans style.

- [~] **M0.1 Socle et CI** : projet Tauri, Svelte, i18n FR/EN, formatage, lint, contrôle des licences, compilation sous Windows et macOS. *Test : la fenêtre s'ouvre, la langue change, la CI est verte.*
- [ ] **M0.2 Superposition** : un triangle wgpu sous un panneau web. Essai sous Windows d'abord, macOS dès qu'un Mac est disponible. *Test : pas de scintillement au redimensionnement, au changement d'écran ou de DPI.*
- [ ] **M0.3 Fond de carte** : tuiles OpenStreetMap, déplacement, zoom, cache disque, attribution visible. *Test : navigation fluide, second lancement sans retéléchargement.*
- [ ] **M0.4 Pilotage par l'interface** : zoom, coordonnées du curseur, visibilité du fond. *Test : la carte répond au panneau, et le panneau ne laisse pas passer les clics.*
- [ ] **M0.5 Bascule 2D/3D** : inclinaison animée et quelques volumes de démonstration. *Test : transition continue, occlusion correcte.*
- [ ] **M0.6 Bilan** : mesures par OS (images par seconde, latence, mémoire) dans DECISIONS.md.

**Décision en fin de M0.** Seuils proposés : 60 i/s, moins de 50 ms entre le geste et l'image. Sinon, on revoit l'intégration avant de continuer.

## M1. Direction artistique

Session dédiée, sans écran d'application. Aucun travail d'interface sérieux avant sa validation.

- [ ] **M1.1** Recherche et deux ou trois directions argumentées
- [ ] **M1.2** Planches de style HTML, thèmes clair et sombre
- [ ] **M1.3** Cahier des charges des icônes (`docs/ICONES.md`)
- [ ] **M1.4** Choix consigné dans `docs/DA.md`, design tokens
- [ ] **M1.5** Coquille de l'application et composants de base

## M2. Voir ses données

- [ ] **M2.1** Moteur vecteur : points, lignes, polygones, avec GeoJSON
- [ ] **M2.2** Projections : Lambert 93, CC, outre-mer, choix du CRS de la couche
- [ ] **M2.3** GeoPackage
- [ ] **M2.4** Shapefile et FlatGeobuf
- [ ] **M2.5** Panneau de couches : ordre, visibilité, opacité, glisser-déposer de fichiers
- [ ] **M2.6** Style simple : couleur, contour, taille
- [ ] **M2.7** Inspection et sélection d'entités
- [ ] **M2.8** Performance : niveaux de détail, essai avec 500 000 entités
- [ ] **M2.9** Projet : enregistrer et rouvrir

## M3. Explorer

- [ ] **M3.1** Table attributaire virtualisée, liée à la sélection
- [ ] **M3.2** Tri, filtres et requêtes
- [ ] **M3.3** Étiquettes avec halo et collisions
- [ ] **M3.4** WMTS et WMS, catalogue Géoplateforme
- [ ] **M3.5** Tuiles vectorielles MVT
- [ ] **M3.6** WFS
- [ ] **M3.7** GeoParquet (Rust 1.95 requis)
- [ ] **M3.8** Carte affichée en Lambert 93

**Première version publique (0.1)** : installateurs Windows et macOS, et notice.

## M4. Cartographie thématique

- [ ] **M4.1** Catégories
- [ ] **M4.2** Discrétisations : quantiles, intervalles égaux, Jenks, moyenne et écart-type, manuelle, avec histogramme
- [ ] **M4.3** Symboles proportionnels
- [ ] **M4.4** Légende
- [ ] **M4.5** Mise en page : titre, échelle, orientation, sources
- [ ] **M4.6** Export PNG
- [ ] **M4.7** Export SVG et PDF
- [ ] **M4.8** Cartogrammes

## M5. 3D

- [ ] **M5.1** Extrusion par attribut (hauteur du bâti)
- [ ] **M5.2** Relief depuis un service libre, source à choisir
- [ ] **M5.3** Drapage des couches, lumière et ombrage

## M6. Analyse spatiale

- [ ] **M6.1** Cadre commun : paramètres, progression, annulation, couche résultat
- [ ] **M6.2** Tampon, découpage, intersection, fusion
- [ ] **M6.3** Jointures attributaires et spatiales
- [ ] **M6.4** Statistiques simples

## M7. Édition

- [ ] **M7.1** Modifier des attributs, annuler et rétablir
- [ ] **M7.2** Créer, déplacer et supprimer des géométries
- [ ] **M7.3** Accrochage et validation
- [ ] **M7.4** Enregistrement et export vers les formats pris en charge

## M8. Bases de données

- [ ] **M8.1** PostGIS en lecture
- [ ] **M8.2** PostGIS en écriture
- [ ] **M8.3** DuckDB spatial et console SQL

## Plus tard

Linux, raster (GeoTIFF, COG, MNT), extensions, signature des installateurs, mise à jour automatique.
