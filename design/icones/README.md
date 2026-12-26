# Icônes de Gisèle

80 icônes de 20 × 20 px, dessinées pour Gisèle.

| Fichier | Rôle |
|---|---|
| `*.svg` | **Les sources**, une icône par fichier. À modifier directement |
| `variantes/` | Versions gardées pour comparaison (`main-v3.svg`), montrées en bas du catalogue |
| `catalogue.html` | Toutes les icônes, à ouvrir d'un double-clic. Généré |
| `sprite/icones.svg` | Toutes les icônes en un fichier, déjà à la couleur du texte. Généré |
| `ICON_ART_DIRECTION.md` | La charte : comment dessiner, sens de chaque signe |
| `source/icones.mjs` | La liste : nom, rôle, priorité, idée |
| `source/verifier.mjs` | Le contrôle des fichiers |
| `source/construire.mjs` | Contrôle, puis génère le catalogue et le sprite |

## Ajouter ou modifier une icône

1. Partir d'un SVG voisin, dans Illustrator ou un éditeur de texte. Garder les traits en traits, 2 px, bouts ronds.
2. L'enregistrer ici sous son nom : français, minuscules, sans accent, tirets (`couche-ajouter.svg`).
3. Si elle est nouvelle, l'ajouter dans `source/icones.mjs`.
4. Contrôler et régénérer, depuis `C:\dev\gisele` :

```powershell
node design/icones/source/construire.mjs
```

Si un fichier n'est pas conforme, rien n'est généré et la liste des défauts s'affiche. Finir par un regard au catalogue, à 20 px et à côté des autres.

Réglages d'export Illustrator : style « Attributs de présentation », ID d'objet « Minimal », 2 décimales, minifier, sans « Responsive ».

## Utiliser une icône

Avec le sprite inséré dans la page, l'icône prend la couleur du texte qui l'entoure :

```html
<svg width="20" height="20" aria-hidden="true"><use href="#couche-ajouter" /></svg>
```

L'afficher à 20 px, ou au double et au triple : ailleurs, les traits perdent leur netteté. L'icône est décorative ; c'est le bouton qui porte le nom, avec `aria-label` ou un texte.
