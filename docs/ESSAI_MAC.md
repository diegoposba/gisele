# Essayer Gisèle sur Mac

Pour Mac Intel et Apple Silicon. Compter une quinzaine de minutes, avec internet.

## Récupérer l'application (Diego)

1. Sur GitHub, ouvrir l'onglet [Actions](https://github.com/diegoposba/gisele/actions/workflows/mac-app.yml), « Application macOS ».
2. Ouvrir la dernière exécution verte et télécharger **Gisele-macOS**, tout en bas. Il faut être connecté à GitHub ; le fichier est gardé 30 jours.
3. L'envoyer à la personne qui teste.

## Ouvrir l'application

Gisèle n'a pas de certificat Apple (payant) : macOS refuse donc de l'ouvrir la première fois. C'est attendu.

1. Décompresser le fichier jusqu'à obtenir **Gisele**, puis glisser l'application dans Applications.
2. L'ouvrir. macOS affiche un avertissement : cliquer sur « Terminé », surtout pas sur « Placer dans la corbeille ».
3. Aller dans Réglages Système, « Confidentialité et sécurité », descendre jusqu'à la section Sécurité et cliquer sur « Ouvrir quand même ».
4. Confirmer. Les fois suivantes, l'application s'ouvre normalement.

## Vérifier

- [ ] La carte apparaît derrière les panneaux, nette, sans zone noire ni clignotement
- [ ] Redimensionner la fenêtre : la carte suit sans se déformer
- [ ] Déplacer et zoomer, à la souris puis au pavé tactile (deux doigts, pincement)
- [ ] Les boutons, le choix du fond de carte, les flèches et les touches + et − répondent
- [ ] « Passer en 3D » puis « Passer en 2D » : pas de saut
- [ ] « Voir des volumes », puis tourner au clic droit et avec Ctrl + clic : les blocs de devant cachent ceux de derrière
- [ ] Changer la couleur d'une couche, puis Cmd+Z et Maj+Cmd+Z : la couleur revient, puis repart. Cmd+R relit les fichiers
- [ ] Ajouter une couche, puis Cmd+Q : Gisèle demande s'il faut enregistrer. Annuler la garde ouverte
- [ ] Cmd+S enregistre un projet, Cmd+N repart d'une carte vide, Cmd+O le rouvre à l'identique
- [ ] Fermer, couper internet, rouvrir : les zones déjà vues s'affichent

## Mesurer

1. Brancher le Mac et fermer les applications lourdes.
2. Ouvrir Préférences, puis Diagnostic, et cliquer sur « Lancer les mesures », laisser la fenêtre visible et ne toucher à rien pendant 35 secondes.
3. Recommencer une fois : les images de la carte sont alors déjà sur le disque.
4. Copier le second résultat et l'envoyer, avec le modèle du Mac.
