# Roadmap

Systèmes visés : Windows et macOS. Linux est mis de côté pour le moment.

Une fonctionnalité = une branche = un essai par Diego. Les jalons après M3 sont indicatifs et seront réajustés. Statuts : `[ ]` à faire, `[~]` en cours, `[x]` validé.

> **Où reprendre** : M0, M1 et M2 sont terminés. Tout, jusqu'à M3.9 compris (`docs/M3.md`), est validé par Diego et fusionné dans `main` depuis le 2 janvier 2027, une demande de fusion par étape ([#14](https://github.com/diegoposba/gisele/pull/14) à [#40](https://github.com/diegoposba/gisele/pull/40)), chaque branche étant gardée. En cours : M3.10, les flux d'images. Sa première partie, XYZ et clés, est validée et fusionnée ([#41](https://github.com/diegoposba/gisele/pull/41)). Sa seconde partie, WMTS et WMS, est validée par Diego ([#42](https://github.com/diegoposba/gisele/pull/42), à fusionner). Ensuite : M3.11, le WFS, écrit et à essayer par Diego (branche `feat/m3-11-wfs`). Il ne manque que l'essai macOS pour clore M0 : `docs/ESSAI_MAC.md` ([#5](https://github.com/diegoposba/gisele/issues/5), [#6](https://github.com/diegoposba/gisele/issues/6)).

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
- [x] **M2.8** Panneau Symbologie : couleur, opacité de l'intérieur, contour, épaisseur et taille, avec un sélecteur de couleur et les couleurs par défaut (D023)
- [x] **M2.9** Sélection et attributs d'une entité au clic, dans une fiche accrochée au point cliqué (D024)
- [x] **M2.10** Table attributaire en lecture, qui sort du bas de la carte entre les panneaux, ou en grand au milieu de la fenêtre. Liée à la sélection, avec toutes les entités ou seulement les visibles (D025)
- [x] **M2.11** Projet : enregistrer et rouvrir, fond de carte compris, avec les cinq derniers projets, la question avant de perdre des modifications et la recherche des fichiers déplacés (D026)
- [x] **M2.bis** Point sur tout ce que M2 a ajouté, avec les petites corrections et les ajustements voulus par Diego, avant M3 (D027)
  - [x] Première partie : une croix pour tout fermer, points animés pendant une lecture, coordonnées dans le système de la carte, valeurs que l'on peut écrire, Préférences plus compactes
  - [x] Seconde partie : Rafraîchir, Annuler et Rétablir. *Test : retirer les parcelles puis Ctrl+Z les ramène avec leur aspect ; un fichier modifié dans QGIS se met à jour avec F5 ; un fichier déplacé ouvre « Fichiers introuvables ».*

## M3. Explorer et représenter

Détail de chaque étape : [`docs/M3.md`](M3.md). Découpage proposé le 27 décembre 2026, revu le 28 avec les types de représentation voulus par Diego (D028). Ordre à confirmer.

- [x] **M3.1** Table : tri, filtres et requêtes, qui agissent aussi sur la carte (D029)
- [x] **M3.2** Ouvrir un CSV et le relier à une couche par un champ (avancé de M4.3)
  - [x] Première partie : ouvrir un CSV et corriger sa lecture (D030). *Test : `01004` garde son zéro ; les réglages changent l'aperçu ; le tableau se filtre comme une couche.*
  - [x] Deuxième partie : le relier à une couche (D031). *Test : clic droit, « Relier un tableau » ; le bilan est juste ; les colonnes ajoutées se filtrent et se voient dans la fiche ; F5, Annuler et le projet suivent.*
  - [x] Troisième partie : placer ses lignes sur la carte à partir de X et Y (D032). *Test : clic droit sur un tableau, « Placer sur la carte » ; champs et système de coordonnées sont déjà choisis ; les points sont au bon endroit ; F5, Annuler et le projet suivent.*
- [x] Retouche demandée par Diego : sélectionner plusieurs couches avec Ctrl+clic, et les retirer ensemble. *Test : Ctrl+clic sur trois couches, clic droit, « Retirer les 3 couches » ; Ctrl+Z les ramène toutes.*
- [x] **M3.3** Choix de la représentation dans la symbologie, et catégories : une couleur par valeur. Points, lignes et polygones, avec la légende dans le panneau Couches (D033). *Test : symbologie, « Catégories », choisir un champ ; la légende correspond à la carte et un clic sur une entité confirme sa valeur ; avec un champ aux valeurs nombreuses, chacune a sa couleur ; changer palette, fond, contour, nom et ordre ; chercher et cacher une catégorie ; Annuler et le projet suivent.*
- [x] **M3.4** Choroplèthes : continue, Jenks, quantiles, intervalles égaux, moyenne et écart-type, manuelle, avec histogramme. Points, lignes et polygones (D034). *Test : symbologie, « Choroplèthe », choisir un champ ; comparer les limites avec QGIS ou Magrit pour chaque méthode ; diviser par la surface ; déplacer une limite sur l'histogramme, puis l'écrire ; cacher une classe ; Annuler et le projet suivent.*
- [x] **M3.5** Choroplèthe bivariée, sur les polygones : deux champs, grille 3 × 3 ou 2 × 2, légende en losange (D035). *Test : symbologie, « Bivarié », choisir deux champs ; cliquer sur quelques entités et retrouver leur case dans la légende ; comparer les limites avec celles d'une choroplèthe ; passer en 2 × 2 ; inverser un champ ; cacher une case ; décocher puis recocher les hachures de « Sans valeur » ; Annuler et le projet suivent.*
- [x] **M3.6** Taille (symboles proportionnels) : cercles sur les points et au centre des polygones, épaisseur des lignes, légende en cercles emboîtés (D036). Couleur unie, ou d'après un second champ, en catégories ou en choroplèthe. *Test : symbologie, « Taille », choisir un champ ; une valeur quatre fois plus grande donne un cercle deux fois plus large ; changer la plus grande taille ; afficher les polygones ; un champ avec des valeurs négatives ; colorer d'après un second champ, puis passer au type « Choroplèthe » pour y retrouver les mêmes réglages ; cacher une classe ; cliquer sur un petit cercle posé sur un grand ; Annuler et le projet suivent.*
- [x] **M3.7** Heatmap, sur les points et au centre des polygones : rayon en pixels ou en mètres, intensité, entités comptées pour un, selon un champ ou selon leur surface (D037). *Test : symbologie, « Heatmap », sur une grosse couche de points, puis de polygones ; zoomer, se déplacer et passer en 3D ; passer le rayon en mètres ; compter selon un champ, puis selon la surface des polygones ; filtrer ; afficher les points et cliquer dessus ; Annuler et le projet suivent.*
- [x] **M3.8** H3 : points et polygones regroupés par hexagones, de taille fixe ou qui suit le zoom, colorés selon leur nombre, un champ ou une surface (D038)
- [x] **M3.9** Étiquettes : le texte d'un champ sur la carte, sans que deux textes se recouvrent (D039)
  - [x] Premier temps : l'onglet « Étiquettes » de la symbologie, pour les points et les polygones. *Test : symbologie, « Étiquettes », « Afficher les étiquettes » ; le champ des noms est déjà choisi ; zoomer, tourner, passer en 3D : rien ne clignote ni ne se recouvre ; changer de police, de style, de contour ; filtrer ; Annuler et le projet suivent.*
  - [x] Second temps : textes qui suivent les lignes, zooms d'affichage. *Test : une couche de routes ou de rivières ; le nom suit la courbe et ne s'écrit qu'une fois ; tourner et incliner la carte ; le mettre au-dessus, droit, répété ; limiter les zooms.*
- [x] **M3.10** Flux d'images
  - [x] Première partie : connexions XYZ avec leur clé, import d'un XML, épingle, photos du monde, OpenStreetMap d'origine ou sombre (D040, D014). *Test : écrire une connexion avec sa clé ; importer un fichier de QGIS ; épingler une connexion, changer de fond, la retrouver ; photos du monde en fond, un flux en couche ; opacité, ordre, Annuler ; enregistrer et rouvrir ; couper le réseau.*
  - [x] Seconde partie, premier temps : services WMTS, dont la Géoplateforme, là d'office, et GeoServer (D041). *Test : Ajouter un flux, Géoplateforme ; chercher « plan ign » et « orthophotos 1950 » ; en fond, puis en couche ; épingler ; passer la carte en Lambert 93 avec « Plan IGN v2 Lambert93 » ; ajouter `https://geobretagne.fr/geoserver/gwc/service/wmts` ; enregistrer et rouvrir ; couper le réseau.*
  - [x] Seconde partie, second temps : WMS (dont GeoServer), légende du service, clic, import des connexions WMS et WMTS de QGIS (D042). *Test : ajouter `https://geoservices.brgm.fr/geologie`, puis `https://data.geopf.fr/wms-v/ows` ; une couche en Web Mercator puis en Lambert 93 ; déplier sa légende ; cliquer sur la carte, avec et sans couche de données dessous ; changer de style dans la Symbologie ; importer un fichier WMS/WMTS de QGIS ; enregistrer et rouvrir.*
- [~] **M3.11** WFS (dont GeoServer) (D043)
  - [~] Premier temps : images ou données d'un service, zone affichée ou toute la couche, progression et arrêt. *Test : Ajouter un flux, Géoplateforme, « Données » ; zoomer sur sa ville, chercher « bâtiments » et charger la zone affichée ; chercher « département » et charger toute la couche ; arrêter un téléchargement ; table, filtre, choroplèthe ; ajouter `https://geobretagne.fr/geoserver/wfs`.*
  - [~] Second temps : copie locale, actualisation, connexions WFS de QGIS. *Test : enregistrer, couper le réseau, rouvrir ; clic droit, « Actualiser les données », puis se déplacer et « Charger la zone affichée » ; importer un fichier WFS de QGIS.*
- [ ] **M3.12** Export SVG, sans fond de carte

**Première version publique (0.1)** : installateurs Windows et macOS, et notice.

- [ ] **Après la 0.1** Tuiles vectorielles MVT, et fonds de carte vectoriels dans le choix du fond (souhait de Diego). Avec eux, les adresses TileJSON, qui décrivent des tuiles vectorielles ou des images

## M4. Traiter et modifier

- [ ] **M4.1** Boîte à outils : recherche en tapant au clavier, réglages dans un modal, progression, annulation, couche résultat
- [ ] **M4.2** Tampon, intersection, découpage, fusion
- [ ] **M4.3** Jointure spatiale (celle par champ est en M3.2)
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

Demandés par Diego en M2.2, déjà visibles mais grisés dans la barre de raccourcis : ajouter à la carte (pin, ligne, route, polygone, carré, cercle, texte), dashboards (statistiques, bar chart, histogramme, line chart), choix de plusieurs entités (rectangle, inverser, vider, par localisation).

## Plus tard

FlatGeobuf, GeoParquet (Rust 1.95 requis), autres projections pour la carte, grilles IGN (Lambert II étendu au centimètre), Linux, raster (GeoTIFF, COG, MNT), extensions, signature des installateurs, mise à jour automatique.

Écartées : rangées d'icônes permanentes, panneaux à déplacer soi-même.
