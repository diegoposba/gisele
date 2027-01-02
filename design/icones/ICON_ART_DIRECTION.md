# Charte des icônes de Gisèle

**État : style validé par Diego le 25 décembre 2026 sur 8 prototypes, puis étendu aux 80 icônes ; sept d'entre elles redessinées le même jour à sa demande.** Les voir dans `design/icones/catalogue.html`, d'un double-clic. Pour ajouter une icône : `design/icones/README.md`.

Le cahier des charges est le ICONES.md remis par Diego le 25 décembre 2026 : formats, noms et liste. Cette charte dit seulement *comment dessiner*. Les trois images de référence donnent le style ; aucun de leurs signes n'est repris, et elles ne sont pas dans le dépôt.

## L'idée

Un petit alphabet de signes peints à la main, où chaque icône se lit comme un glyphe avant d'être un outil. L'interface garde ses angles vifs ; les icônes y apportent la main.

## Ce que disent les références

| Observé | Traduit pour 20 px |
|---|---|
| Trait épais, environ 1/8 de la hauteur du signe | 2 px pour 16 px de dessin |
| Bouts et angles toujours adoucis | Extrémités et jonctions rondes |
| Points plus gros que le trait | Pastilles de 2,4 à 3,6 px |
| Petits cils soudés au contour, inégaux | 2 à 3 px visibles, longueurs différentes |
| Vides à peu près égaux au trait | 2 px visés, 1 px au moins |
| Côtés bombés ou creusés, rarement droits | Courbes très tendues à la place des droites |
| Losanges, spirales, soleils, peignes, rangées de points | L'alphabet ci-dessous |

## L'alphabet

Un signe garde le même sens dans toute la bibliothèque.

| Signe | Sens | Exemples |
|---|---|---|
| **Losange** | Le terrain, une couche, une donnée ; dans `reglages`, un bouton que l'on glisse | `couches`, `oeil`, `zoom-avant`, `identifier`, `dupliquer` |
| **Point** | Ce qu'on regarde, un sommet, un pivot | `oeil`, `geometrie-polygone`, `dashboards` |
| **Cils** | Ouvert, actif, tourné vers l'extérieur ; baissés, fermé | `oeil`, `oeil-barre` |
| **Spirale** | Chercher, revenir en arrière ou en avant | `rechercher`, `annuler`, `aide` |
| **Étoile à quatre branches** | L'orientation | `nord` |
| **Rang de perles** | Une suite, des données qui continuent | `couches`, `table`, `fichier` |
| **Cadre de perles** | Une sélection | `selection-rectangle`, `selection-vider` |
| **Trait ou plein, puis perles** | Ce qui avance ou s'efface | toute la série `dessin-…`, `opacite`, `dashboards` |
| **Quatre coins** | Cadrer la vue | `cadrer`, `couche-cadrer` |
| **Croisement** | Le tissage : tables | `table`, `table-selection` |
| **Croix** | Retirer, fermer, échouer | `fermer`, `erreur`, `hors-ligne`, `selection-vider` |
| **Plus, en bas à droite** | Ajouter | `couche-ajouter`, `projet-nouveau` |
| **Plein** | Le côté, la rangée ou le plan qui compte | `nord`, `couches`, `colonne`, `table-selection` |

## Dessiner

**Composer.** Une forme mère et un ou deux signes, pas plus. Si l'icône rappelle une bibliothèque connue, remplacer la forme mère par un signe de l'alphabet.

**Trait.** 2 px partout, jamais plus fin ni plus épais. L'irrégularité vient du tracé, pas de l'épaisseur : ainsi le trait reste un trait, réglable d'un seul coup.

**La main.** Elle doit se voir en grand et ne pas gêner en petit.

- Grands traits horizontaux et verticaux : posés sur le pixel entier, bombés de 0,2 px au plus.
- Obliques et courbes : libres, sans deux côtés exactement symétriques.
- Cils, doigts, bouts de lignes : longueurs inégales, de 0,2 à 0,8 px d'écart.
- Pastilles : légèrement ovales quand elles sont seules.
- Perles en ligne ou en cadre : un trait presque nul (`h.4`, puis `v.4`), pour qu'elles suivent l'épaisseur du trait.
- Pas de tremblement ajouté au hasard : à 20 px, il devient du flou.

**Place.** Dessin entre 2 et 18 px. Pointes, cils et formes rondes peuvent déborder de 1 px. Départs : carré de 14 px, cercle de 16 px, rectangle de 16 × 12 px.

**Vides.** 2 px visés entre deux traits, 1 px au moins : les doigts de `main`, deux perles voisines.

**États et ajouts.** Une variante garde la forme mère au même endroit. Un signe ajouté se place en bas à droite.

## Deux tests avant de garder une icône

1. **À 20 px, à côté des autres** : se lit-elle sans son nom, et ne se confond-elle avec aucune ? C'est ce test qui a fait refaire `reglages` (trop proche de `oeil`), `projet-nouveau` (de `fichier`), `hors-ligne` (de `flux`) et `actualiser` (de `retablir`).
2. **En grand** : voit-on la main, ou une figure tracée à la règle ?

## Fichier SVG

```svg
<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">…</svg>
```

- Noir `#000` seulement, remplacé par la couleur du thème à l'affichage.
- Pastilles et pleins sans contour : `fill="#000" stroke="none"`.
- Ni masque, ni dégradé, ni transformation, ni style CSS, ni texte, ni identifiant.
- 2 décimales au plus, 1 Ko au plus.
