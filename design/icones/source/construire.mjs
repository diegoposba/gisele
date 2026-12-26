// Vérifie les icônes, puis génère le catalogue et le sprite.
// Usage : node design/icones/source/construire.mjs
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { format, resolveConfig } from 'prettier';
import { groupes } from './icones.mjs';
import { lireIcones, lireVariantes } from './verifier.mjs';

const lire = (chemin) => readFileSync(new URL(chemin, import.meta.url), 'utf8');
const icones = lireIcones();
const parNom = new Map(icones.map((i) => [i.nom, i]));

/** Noir remplacé par la couleur du texte. Sans remplissage déclaré, le SVG est noir : on le déclare. */
function colorer(svg) {
  const racine = svg.slice(0, svg.indexOf('>'));
  return (racine.includes(' fill=') ? svg : svg.replace('<svg', '<svg fill="currentColor"'))
    .replaceAll('#000000', 'currentColor')
    .replaceAll('#000', 'currentColor');
}

const agrandir = (svg, taille) =>
  colorer(svg).replace(
    /width="20" height="20"/,
    `width="${taille}" height="${taille}" aria-hidden="true"`,
  );
const dessin = (nom, taille) => agrandir(parNom.get(nom).svg, taille);

// --- Sprite : un seul fichier, une icône par identifiant ---

const symboles = icones.map(({ nom, svg }) =>
  colorer(svg)
    .replace(/^<svg([^>]*)>/, (_, attributs) => {
      const utiles = attributs.replace(/ (?:xmlns|width|height)="[^"]*"/g, '');
      return `<symbol id="${nom}"${utiles}>`;
    })
    .replace('</svg>', '</symbol>'),
);
mkdirSync(new URL('../sprite/', import.meta.url), { recursive: true });
writeFileSync(
  new URL('../sprite/icones.svg', import.meta.url),
  `<svg xmlns="http://www.w3.org/2000/svg">\n${symboles.join('\n')}\n</svg>\n`,
);

// --- Catalogue ---

// Les polices sont incluses dans la page, comme pour les planches de la direction artistique.
const tokens = lire('../../tokens.css').replace(/url\('\.\/(polices\/[^']+)'\)/g, (_, police) => {
  const donnees = readFileSync(new URL(`../../${police}`, import.meta.url)).toString('base64');
  return `url('data:font/woff2;base64,${donnees}')`;
});

const suite = (noms, taille) => noms.map((nom) => dessin(nom, taille)).join('');
const deuxThemes = (contenu, classe = '') =>
  `<div class="themes ${classe}"><div data-theme="clair">${contenu}</div><div data-theme="sombre">${contenu}</div></div>`;

const fiche = ({ nom, role, priorite, idee }) =>
  `<li data-priorite="${priorite || 'barre'}" data-texte="${`${nom} ${role} ${idee}`.toLowerCase()}">
<div class="dessin">${dessin(nom, 120)}<span class="grille"></span></div>
<div class="nom"><h3>${role}</h3>${dessin(nom, 20)}</div>
<code>${nom}${priorite ? ` <span class="priorite" title="Priorité ${priorite}">${priorite}</span>` : ''}</code>
<p>${idee}</p></li>`;
const fiches = groupes
  .map(
    (g) =>
      `<div class="groupe"><h2>${g.titre}</h2><ul class="fiches">${g.icones.map(fiche).join('')}</ul></div>`,
  )
  .join('');

// Mesures reprises de l'application : boutons de 46 px dans la barre, panneau de 320 px.
const barre = [
  'projet-enregistrer',
  'couche-ajouter',
  'main',
  'selectionner',
  'identifier',
  'toolbox',
  'table',
  'dessin',
  'dashboards',
  'annuler',
  'retablir',
  'actualiser',
  'epingler',
]
  .map((nom) => {
    const etat = { main: 'actif', selectionner: 'survol', retablir: 'grise' }[nom] ?? '';
    return `<span class="${etat}">${dessin(nom, 20)}</span>`;
  })
  .join('');
const rangee = (nom, detail, couleur, oeil, classe = '') =>
  `<div class="rangee ${classe}"><i style="background:var(--carto-${couleur})"></i><div><strong>${nom}</strong><small>${detail}</small></div>${dessin(oeil, 20)}</div>`;
const situation = `<div class="barre">${barre}</div><div class="scene">
<div class="panneau"><div class="titre"><h3>Couches</h3>${suite(['couche-ajouter', 'panneau-replier', 'fermer'], 20)}</div>
${rangee('Communes', '151 polygones', 'ocre-4', 'oeil', 'choisie')}${rangee('Sentiers', '2 408 lignes', 'marne-4', 'oeil')}${rangee('Sources', '312 points', 'sauge-4', 'oeil-barre')}</div>
<div class="zoom">${suite(['zoom-avant', 'zoom-arriere', 'cadrer', 'nord', 'vue-3d'], 20)}</div>
<div class="messages">${[
  ['succes', 'succes', 'Projet enregistré'],
  ['alerte', 'alerte', 'Projection inconnue'],
  ['erreur', 'erreur', 'Fichier illisible'],
]
  .map(
    ([nom, couleur, texte]) =>
      `<div><span style="color:var(--couleur-${couleur})">${dessin(nom, 20)}</span>${texte}</div>`,
  )
  .join('')}</div></div>`;

const essai = ['oeil', 'rechercher', 'couches', 'nord', 'reglages', 'supprimer', 'main', 'table'];
const tailles = `<div class="tailles">${[16, 20, 24, 40]
  .map((t) => `<div><code>${t} px</code>${suite(essai, t)}</div>`)
  .join('')}${[
  ['accent-texte', 'ocre'],
  ['selection', 'sauge'],
  ['erreur', 'erreur'],
]
  .map(
    ([v, nom]) =>
      `<div style="color:var(--couleur-${v})"><code>${nom}</code>${suite(essai, 20)}</div>`,
  )
  .join('')}</div>`;

// Versions gardées : chacune en grand, à 20 px, puis dans la barre, au repos et active.
const variantes = lireVariantes();
const comparaisons = [...new Set(variantes.map(({ base }) => base))]
  .map((base) => {
    const versions = variantes
      .filter((v) => v.base === base)
      .sort((v, w) => v.version - w.version)
      .map(({ version, svg }) => {
        const enPlace = svg === parNom.get(base).svg;
        return `<div class="version"><h3>v${version}${enPlace ? ', en place' : ''}</h3>${agrandir(svg, 120)}
<div class="barre"><span>${agrandir(svg, 20)}</span><span class="actif">${agrandir(svg, 20)}</span></div></div>`;
      })
      .join('');
    return `<section><h2>Versions gardées : ${parNom.get(base).role.toLowerCase()}</h2>${deuxThemes(`<div class="versions">${versions}</div>`)}</section>`;
  })
  .join('');

const script = `const champ = document.querySelector('#recherche');
const choix = document.querySelector('#priorite');
const sansAccent = (t) => t.normalize('NFD').replace(/[\\u0300-\\u036f]/g, '').toLowerCase();
function trier() {
  const mots = sansAccent(champ.value).split(/\\s+/);
  let total = 0;
  for (const groupe of document.querySelectorAll('.groupe')) {
    let vues = 0;
    for (const li of groupe.querySelectorAll('li')) {
      const texte = sansAccent(li.dataset.texte);
      const garder = mots.every((m) => texte.includes(m)) && (!choix.value || li.dataset.priorite === choix.value);
      li.hidden = !garder;
      vues += garder;
    }
    groupe.hidden = !vues;
    total += vues;
  }
  document.querySelector('#total').textContent = total ? total + (total > 1 ? ' icônes' : ' icône') : 'Aucune icône ne correspond.';
}
champ.addEventListener('input', trier);
choix.addEventListener('change', trier);
trier();`;

const page = `<!doctype html>
<html lang="fr" data-theme="clair"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width">
<title>Icônes de Gisèle</title><style>${tokens}${lire('catalogue.css')}</style></head><body>
<header><h1>Icônes de Gisèle</h1>
<p>La bibliothèque complète, ${icones.length} icônes. Pour juger la taille réelle, garder le zoom du navigateur à 100 %.</p></header>
<main>
<section><h2>Taille réelle, 20 × 20 px</h2>${deuxThemes(`<div class="reelle">${suite([...parNom.keys()], 20)}</div>`)}</section>
<section><h2>Dans l’interface</h2><p>Dans la barre : la main est active, la sélection est survolée, « rétablir » est indisponible.</p>${deuxThemes(situation, 'larges')}</section>
<section><div class="outils"><label for="recherche">Chercher <input type="search" id="recherche" placeholder="couche, losange, zoom…"></label>
<label for="priorite">Priorité <select id="priorite"><option value="">Toutes</option><option value="A">A</option><option value="B">B</option><option value="barre">Barre seulement</option></select></label>
<label><input type="checkbox" id="grille">Grille de 20 px</label><span id="total" role="status"></span></div>
${fiches}</section>
<section><h2>Autres tailles et couleurs du thème</h2><p>Le dessin est réglé pour 20 px. À 16 et 24 px, les traits ne tombent plus sur des pixels entiers.</p>${deuxThemes(tailles)}</section>
${comparaisons}</main><script>${script}</script></body></html>`;

const sortie = new URL('../catalogue.html', import.meta.url);
const options = await resolveConfig(sortie);
writeFileSync(sortie, await format(page, { ...options, parser: 'html' }));
console.log(`${icones.length} icônes conformes, catalogue et sprite écrits.`);
