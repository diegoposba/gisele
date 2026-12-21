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
