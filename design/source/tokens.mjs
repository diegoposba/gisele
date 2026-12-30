// Écrit design/tokens.css, les variables CSS de la direction retenue, design/palettes.json, les
// palettes que l'application propose, et design/suites.json, leurs couleurs suivantes, pour les
// champs qui ont plus de valeurs qu'une palette n'a de couleurs.
// Usage : node design/source/tokens.mjs
import { writeFileSync } from 'node:fs';
import { degrade, suite } from './couleur.mjs';
import { directions, rampe } from './directions.mjs';

const d = directions.find((x) => x.id === 'gisele');
const oklch = ([l, c, h]) => `oklch(${l} ${c} ${h})`;
const slug = (n) =>
  n
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .toLowerCase()
    .replaceAll(' ', '-');
const lignes = (o) =>
  Object.entries(o)
    .map(([k, v]) => `  --${k}: ${v};`)
    .join('\n');

const theme = (nom) => ({
  ...Object.fromEntries(Object.entries(d.themes[nom]).map(([k, v]) => [`couleur-${k}`, oklch(v)])),
  'ombre-panneau': d.ombre[nom],
});
const {
  sequentielles,
  divergente,
  autresDivergentes,
  densites,
  qualitative,
  autresQualitatives,
  bivariees,
  sansValeur,
} = d.carto;
const numerote = (nom, liste) =>
  Object.fromEntries(liste.map((c, i) => [`carto-${slug(nom)}-${i + 1}`, c]));

const communs = {
  'police-titre': `'${d.polices.titre.nom}', Georgia, serif`,
  'police-texte': `'${d.polices.texte.nom}', system-ui, sans-serif`,
  'police-mono': `'Signes', '${d.polices.mono.nom}', Consolas, monospace`,
  'texte-titre-carte': '28px/34px',
  'texte-titre-panneau': '20px/26px',
  'texte-courant': '14px/21px',
  'texte-interface': '13px/18px',
  'texte-legende': '12.5px/17px',
  ...Object.fromEntries([4, 8, 12, 16, 24, 40, 64].map((p) => [`espace-${p}`, `${p}px`])),
  rayon: '0',
  'panneau-largeur': '320px',
  'panneau-marge': '16px',
  'strate-largeur': '28px',
};
const cartes = {
  ...Object.assign({}, ...sequentielles.map(([n, c]) => numerote(n, rampe(c, 6)))),
  ...numerote(divergente[0], [...rampe(divergente[1], 4), ...rampe(divergente[2], 4).slice(1)]),
  ...numerote('categorie', qualitative),
};
const polices = Object.values(d.polices)
  .map(
    (p) => `@font-face {
  font-family: '${p.nom}';
  src: url('./polices/${p.fichier}.woff2') format('woff2');
  font-weight: ${p.graisse};
  font-display: block;
}`,
  )
  .join('\n');

// En petit, B612 Mono brouille trois signes : le « = » se lit comme un tiret, les parenthèses comme
// des crochets. Ceux de Reddit Mono les remplacent, élargis pour garder la même largeur.
const signes = `@font-face {
  font-family: 'Signes';
  src: url('./polices/reddit-mono.woff2') format('woff2');
  unicode-range: U+28-29, U+3D;
  size-adjust: 115.56%;
  font-display: block;
}`;

writeFileSync(
  new URL('../tokens.css', import.meta.url),
  `/* Généré par design/source/tokens.mjs : modifier directions.mjs, pas ce fichier. */
${polices}
${signes}

:root {
${lignes(communs)}

  /* Palettes cartographiques, identiques dans les deux thèmes */
${lignes(cartes)}
}

:root,
[data-theme='clair'] {
  color-scheme: light;
${lignes(theme('clair'))}
}

[data-theme='sombre'] {
  color-scheme: dark;
${lignes(theme('sombre'))}
}
`,
);
console.log('design/tokens.css');

const categories = [['Terroir', qualitative], ...autresQualitatives].map(([nom, colors]) => ({
  id: slug(nom),
  colors,
}));
/** Couleurs d'un dégradé, à pas égaux. L'application en déduit toutes les autres : impair, pour qu'une
 *  palette à deux teintes ait bien la sienne au milieu. */
const PAS = 65;
const degrades = [
  ...sequentielles.map(([nom, cles]) => ({
    id: slug(nom),
    diverging: false,
    colors: rampe(cles, PAS),
  })),
  ...[divergente, ...autresDivergentes].map(([nom, a, b]) => ({
    id: slug(nom),
    diverging: true,
    colors: [...rampe(a, (PAS + 1) / 2), ...rampe(b, (PAS + 1) / 2).slice(1)],
  })),
];
const chaleurs = densites.map(([nom, cles]) => ({ id: slug(nom), colors: degrade(cles, PAS) }));
const grilles = bivariees.map(([nom, lignes]) => ({ id: slug(nom), colors: lignes.flat() }));
writeFileSync(
  new URL('../palettes.json', import.meta.url),
  `${JSON.stringify({
    categories,
    ramps: degrades,
    heats: chaleurs,
    grids: grilles,
    empty: sansValeur,
  })}\n`,
);

/** Couleurs différentes d'une palette et de sa suite. Au-delà, l'application recommence. */
const TOTAL = 1024;
const suites = categories.map(({ id, colors }) => [id, suite(colors, TOTAL, [sansValeur])]);
writeFileSync(
  new URL('../suites.json', import.meta.url),
  `${JSON.stringify(Object.fromEntries(suites))}\n`,
);
