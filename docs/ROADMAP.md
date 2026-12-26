# Roadmap

Systèmes visés : Windows et macOS. Linux est mis de côté pour le moment.

Une fonctionnalité = une branche = un essai par Diego. Les jalons après M3 sont indicatifs et seront réajustés. Statuts : `[ ]` à faire, `[~]` en cours, `[x]` validé.

> **Où reprendre** : M1 terminé, avec la coquille de l'application, le choix du fond de carte et le fond OSM adouci (M1.5). Fonctions, ordre et organisation de l'interface décidés avec Diego le 24 décembre 2026 (D015, D016). M2.1 (branche `feat/m2-1-geojson`), M2.2 (branche `feat/m2-2-menus`) et M2.3 (branche `feat/m2-3-projections`) sont validés par Diego le 24 décembre 2026 et envoyés sur GitHub, pas encore fusionnés. M2.4 (branche `feat/m2-4-geopackage`) est validé et envoyé aussi. La branche `feat/retouches-couches` ajoute trois retouches demandées et validées par Diego (zoom sur la première couche seulement, drapeaux, œil), envoyées aussi. M2.5 (branche `feat/m2-5-shapefile`) est validé par Diego le 25 décembre 2026 et envoyé aussi. M2.7 (performance, branche `feat/m2-7-performance`), avancé avant M2.6 en accord avec Diego, est validé le 25 décembre 2026 et envoyé aussi. La branche `feat/icones` met les icônes de `design/icones/` dans l'application et remplace « Vue de départ » par un bouton du nord : validé le 25 décembre 2026 et envoyé aussi. M2.6 (branche `feat/m2-6-couches`) est validé par Diego le 25 décembre 2026, pas encore envoyé. Les neuf branches se suivent. M0 et M1 sont fusionnés dans `main`, seuils tenus sous Windows (mesures de Diego du 23 décembre 2026). Il ne manque que l'essai macOS pour clore M0, sans bloquer M1 : `docs/ESSAI_MAC.md` ([#5](https://github.com/diegoposba/gisele/issues/5), [#6](https://github.com/diegoposba/gisele/issues/6)).

## M0. Preuve de concept technique

Objectif : savoir si l'approche wgpu et webview tient. Interface brute, sans style.

- [x] **M0.1 Socle et CI** : projet Tauri, Svelte, i18n FR/EN, formatage, lint, contrôle des licences, compilation sous Windows et macOS. *Test : la fenêtre s'ouvre, la langue change, la CI est verte.*
- [x] **M0.2 Superposition** : un triangle wgpu sous un panneau web. Essai sous Windows d'abord, macOS dès qu'un Mac est disponible. *Test : pas de scintillement au redimensionnement, au changement d'écran ou de DPI.*
- [x] **M0.3 Fond de carte** : tuiles OpenStreetMap, déplacement, zoom, cache disque, attribution visible. *Test : navigation fluide, second lancement sans retéléchargement.*
- [x] **M0.4 Pilotage par l'interface** : zoom, coordonnées du curseur, visibilité du fond. *Test : la carte répond au panneau, et le panneau ne laisse pas passer les clics.*
- [x] **M0.5 Bascule 2D/3D** : inclinaison animée et quelques volumes de démonstration. *Test : transition continue, occlusion correcte.*
- [~] **M0.6 Bilan** : mesures par OS (images par seconde, latence, mémoire) dans DECISIONS.md.

**Décision en fin de M0.** Seuils proposés : 60 i/s, moins de 50 ms entre le geste et l'image. Sinon, on revoit l'intégration avant de continuer.

## M1. Direction artistique

Session dédiée, sans écran d'application. Aucun travail d'interface sérieux avant sa validation.

- [x] **M1.1** Recherche et deux ou trois directions argumentées
- [x] **M1.2** Planches de style HTML, thèmes clair et sombre
- [x] **M1.3** Cahier des charges des icônes (`docs/ICONES.md`)
- [x] **M1.4** Choix consigné dans `docs/DA.md`, design tokens
- [x] **M1.5a** Coquille de l'application et composants de base
- [x] **M1.5b** Fond OSM adouci, et assombri en thème sombre, par le moteur

## M2. Ouvrir et voir

- [x] **M2.1** Ouvrir un GeoJSON : points, lignes et polygones dessinés par le moteur, par glisser-déposer ou bouton « Ajouter une couche »
- [x] **M2.2** Menus (Projet, Vue, Couche, Panneau), barre de 12 raccourcis repliable et menu du clic droit sur une couche : zoomer, cacher, renommer, dupliquer, retirer. Ordre des couches en les glissant
- [x] **M2.3** Projections : Lambert 93, CC, outre-mer, choix du CRS de la couche. Carte affichée en Web Mercator, Lambert 93 ou WGS 84
- [x] **M2.4** GeoPackage : une ou plusieurs couches, au choix
- [x] **M2.5** Shapefile, et systèmes de coordonnées décrits sans code EPSG (fichier `.prj`, certains GeoPackage) (D020)
- [x] **M2.6** Panneau Couches complet : opacité, groupes (D022). La visibilité d'un clic est déjà faite, avec les retouches qui suivent M2.4.
- [x] **M2.7** Performance : dessin limité à l'écran, versions simplifiées, envoi par morceaux (D021). 57 à 60 i/s avec 690 890 parcelles, contre 14
- [ ] **M2.8** Style simple : couleur, contour, taille
- [ ] **M2.9** Sélection et attributs d'une entité au clic
- [ ] **M2.10** Table attributaire en lecture, qui sort du bas de la carte, liée à la sélection
- [ ] **M2.11** Projet : enregistrer et rouvrir, fond de carte compris

## M3. Explorer et représenter

- [ ] **M3.1** Tri, filtres et requêtes dans la table
- [ ] **M3.2** Choroplèthes : quantiles, intervalles égaux, Jenks, moyenne et écart-type, manuelle, avec histogramme
- [ ] **M3.3** Étiquettes avec halo et collisions
- [ ] **M3.4** Catégories et symboles proportionnels
- [ ] **M3.5** Carte de chaleur
- [ ] **M3.6** Légende
- [ ] **M3.7** WMTS et WMS (dont GeoServer), catalogue Géoplateforme
- [ ] **M3.8** WFS (dont GeoServer)
- [ ] **M3.9** Export SVG, sans fond de carte
- [ ] **M3.10** Tuiles vectorielles MVT, et fonds de carte vectoriels dans le choix du fond (souhait de Diego)

**Première version publique (0.1)** : installateurs Windows et macOS, et notice.

## M4. Traiter et modifier

- [ ] **M4.1** Boîte à outils : recherche en tapant au clavier, réglages dans un modal, progression, annulation, couche résultat
- [ ] **M4.2** Tampon, intersection, découpage, fusion
- [ ] **M4.3** Jointures attributaires et spatiales
- [ ] **M4.4** Statistiques simples
- [ ] **M4.5** Créer et modifier des champs, annuler et rétablir
- [ ] **M4.6** Enregistrement et export vers les formats pris en charge
- [ ] **M4.7** PostGIS en lecture

## M5. 3D

- [ ] **M5.1** Extrusion par attribut (hauteur du bâti)
- [ ] **M5.2** Relief depuis un service libre, source à choisir
- [ ] **M5.3** Drapage des couches, lumière et ombrage

## M6. Mise en page

- [ ] **M6.1** Titre, légende, échelle, orientation, sources
- [ ] **M6.2** Export PNG et PDF
- [ ] **M6.3** Cartogrammes

## M7. Dessin de géométries

- [ ] **M7.1** Créer, déplacer et supprimer des géométries
- [ ] **M7.2** Accrochage et validation

## M8. Bases de données, suite

- [ ] **M8.1** PostGIS en écriture
- [ ] **M8.2** DuckDB spatial et console SQL

## À placer

Demandés par Diego en M2.2, déjà visibles mais grisés dans la barre de raccourcis : ajouter à la carte (pin, ligne, route, polygone, carré, cercle, texte), dashboards (statistiques, bar chart, histogramme, line chart), sélection par localisation, copier une couche, revenir en arrière et en avant, rafraîchir.

## Plus tard

FlatGeobuf, GeoParquet (Rust 1.95 requis), autres projections pour la carte, grilles IGN (Lambert II étendu au centimètre), Linux, raster (GeoTIFF, COG, MNT), extensions, signature des installateurs, mise à jour automatique.

Écartées : rangées d'icônes permanentes, panneaux à déplacer soi-même.
