// Vérifie chaque SVG de design/icones/ : format, couleur, trait, noms, marges.
// Usage : node design/icones/source/verifier.mjs
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { icones } from './icones.mjs';

const dossier = new URL('../', import.meta.url);

const RACINE = { width: '20', height: '20', viewBox: '0 0 20 20' };
const DESSIN = ['fill', 'stroke', 'stroke-width', 'stroke-linecap', 'stroke-linejoin', 'fill-rule'];
// Attributs de géométrie admis, par forme. Un groupe ne sert qu'à partager des attributs.
const FORMES = {
  g: [],
  path: ['d'],
  circle: ['cx', 'cy', 'r'],
  ellipse: ['cx', 'cy', 'rx', 'ry'],
  rect: ['x', 'y', 'width', 'height', 'rx', 'ry'],
  line: ['x1', 'y1', 'x2', 'y2'],
  polyline: ['points'],
  polygon: ['points'],
};
const TRAIT = { 'stroke-width': '2', 'stroke-linecap': 'round', 'stroke-linejoin': 'round' };
const DEMI_TRAIT = 1;
// Zone de dessin de 2 à 18, plus 1 px de débord permis.
const [MIN, MAX] = [1, 19];
const POIDS_MAX = 1024;

const estNoir = (couleur) => /^#0{3}(0{3})?$/.test(couleur);
const lireAttributs = (texte) =>
  Object.fromEntries([...texte.matchAll(/([\w:-]+)="([^"]*)"/g)].map(([, nom, val]) => [nom, val]));
const nombres = (texte) => (texte.match(/-?(?:\d+\.?\d*|\.\d+)/g) ?? []).map(Number);

/** Points d'un tracé, courbes échantillonnées. Commandes admises : M L H V C S Z. */
function pointsDuTrace(d) {
  const jetons = d.match(/[a-z]|-?(?:\d+\.?\d*|\.\d+)/gi) ?? [];
  const sortie = [];
  let [x, y, x0, y0, commande, i] = [0, 0, 0, 0, '', 0];
  // Dernier point de contrôle, que la commande S prolonge.
  let controle = null;
  const lire = () => Number(jetons[i++]);
  while (i < jetons.length) {
    if (/[a-z]/i.test(jetons[i])) commande = jetons[i++];
    const [dx, dy] = commande === commande.toLowerCase() ? [x, y] : [0, 0];
    const type = commande.toUpperCase();
    let suivant = null;
    if (type === 'M' || type === 'L') {
      [x, y] = [dx + lire(), dy + lire()];
      // Après un M, les coordonnées qui suivent sont des lignes.
      if (type === 'M') {
        [x0, y0] = [x, y];
        commande = commande === 'M' ? 'L' : 'l';
      }
    } else if (type === 'H') {
      x = dx + lire();
    } else if (type === 'V') {
      y = dy + lire();
    } else if (type === 'C' || type === 'S') {
      const [ax, ay] =
        type === 'C'
          ? [dx + lire(), dy + lire()]
          : controle
            ? [2 * x - controle[0], 2 * y - controle[1]]
            : [x, y];
      const [bx, by, fx, fy] = [dx + lire(), dy + lire(), dx + lire(), dy + lire()];
      for (let t = 0.05; t < 1; t += 0.05) {
        const u = 1 - t;
        sortie.push([
          u ** 3 * x + 3 * u * u * t * ax + 3 * u * t * t * bx + t ** 3 * fx,
          u ** 3 * y + 3 * u * u * t * ay + 3 * u * t * t * by + t ** 3 * fy,
        ]);
      }
      suivant = [bx, by];
      [x, y] = [fx, fy];
    } else if (type === 'Z') {
      [x, y] = [x0, y0];
    } else {
      throw new Error(`commande de tracé non prévue : ${commande || jetons[i]}`);
    }
    controle = suivant;
    sortie.push([x, y]);
  }
  return sortie;
}

/** Coordonnées extrêmes d'une forme, sans le trait. */
function etendue(balise, a) {
  const n = (cle, defaut = 0) => Number(a[cle] ?? defaut);
  switch (balise) {
    case 'path':
      return pointsDuTrace(a.d).flat();
    case 'circle':
    case 'ellipse': {
      const [rx, ry] = [n('rx', a.r), n('ry', a.r)];
      return [n('cx') - rx, n('cx') + rx, n('cy') - ry, n('cy') + ry];
    }
    case 'rect':
      return [n('x'), n('x') + n('width'), n('y'), n('y') + n('height')];
    case 'line':
      return [n('x1'), n('y1'), n('x2'), n('y2')];
    default:
      return nombres(a.points);
  }
}

/** Liste des défauts d'un fichier, vide s'il est conforme. */
export function defauts(nom, svg) {
  const liste = [];
  if (!/^[a-z0-9]+(-[a-z0-9]+)*$/.test(nom)) liste.push('nom : minuscules, chiffres et tirets');
  if (svg.length > POIDS_MAX) liste.push(`${svg.length} octets, ${POIDS_MAX} au plus`);

  const contenu = svg.trim().match(/^<svg ([^>]*)>([^]*)<\/svg>$/);
  if (!contenu) return [...liste, 'structure : le fichier doit contenir un seul svg'];
  const racine = lireAttributs(contenu[1]);
  for (const [cle, attendu] of Object.entries(RACINE)) {
    if (racine[cle] !== attendu) liste.push(`svg : ${cle} vaut ${racine[cle] ?? 'rien'}`);
  }

  // Les attributs de dessin se transmettent du svg aux groupes, puis aux formes.
  const heritage = [{ fill: '#000', stroke: 'none', 'stroke-width': '1', ...racine }];
  const reste = contenu[2].replace(/<(\/?)(\w+)([^>]*?)(\/?)>/g, (_, fin, balise, texte, seule) => {
    if (fin) {
      heritage.pop();
      return '';
    }
    const propres = lireAttributs(texte);
    const a = { ...heritage.at(-1), ...propres };
    if (!seule) heritage.push(a);
    const permis = FORMES[balise];
    if (!permis) {
      liste.push(`élément non prévu : ${balise}`);
      return '';
    }
    for (const cle of Object.keys(propres)) {
      if (![...permis, ...DESSIN].includes(cle)) liste.push(`${balise} : attribut ${cle}`);
    }
    if (/\.\d{3}/.test(texte)) liste.push(`${balise} : plus de 2 décimales`);
    if (balise === 'g') return '';

    if (a.fill !== 'none' && !estNoir(a.fill)) liste.push(`${balise} : remplissage ${a.fill}`);
    if (a.stroke !== 'none') {
      if (!estNoir(a.stroke)) liste.push(`${balise} : trait ${a.stroke}`);
      for (const [cle, attendu] of Object.entries(TRAIT)) {
        if (a[cle] !== attendu) liste.push(`${balise} : ${cle} vaut ${a[cle] ?? 'rien'}`);
      }
    } else if (a.fill === 'none') {
      liste.push(`${balise} : invisible, ni trait ni remplissage`);
    }
    try {
      const trait = a.stroke === 'none' ? 0 : DEMI_TRAIT;
      const valeurs = etendue(balise, a);
      const [min, max] = [Math.min(...valeurs) - trait, Math.max(...valeurs) + trait];
      if (!(min >= MIN && max <= MAX)) {
        liste.push(`${balise} : sort de la zone (${min.toFixed(2)} à ${max.toFixed(2)})`);
      }
    } catch (erreur) {
      liste.push(`${balise} : ${erreur.message}`);
    }
    return '';
  });
  if (reste.trim()) liste.push(`structure : contenu inattendu « ${reste.trim().slice(0, 30)} »`);
  return liste;
}

/** Lit toutes les icônes, ou échoue en donnant la liste complète des défauts. */
export function lireIcones() {
  const fichiers = readdirSync(dossier).filter((f) => f.endsWith('.svg'));
  const problemes = [];
  const lues = icones.flatMap((icone) => {
    if (!fichiers.includes(`${icone.nom}.svg`)) {
      problemes.push(`${icone.nom} : fichier absent`);
      return [];
    }
    const svg = readFileSync(new URL(`${icone.nom}.svg`, dossier), 'utf8');
    problemes.push(...defauts(icone.nom, svg).map((d) => `${icone.nom} : ${d}`));
    return [{ ...icone, svg: svg.trim() }];
  });
  for (const f of fichiers) {
    if (!icones.some(({ nom }) => `${nom}.svg` === f)) problemes.push(`${f} : absent de la liste`);
  }
  const noms = icones.map(({ nom }) => nom);
  for (const nom of new Set(noms.filter((n, i) => noms.indexOf(n) !== i))) {
    problemes.push(`${nom} : deux fois dans la liste`);
  }
  if (problemes.length) throw new Error(`Icônes à corriger\n- ${problemes.join('\n- ')}`);
  return lues;
}

/** Versions gardées pour comparaison, dans variantes/ : « main-v3.svg » est la troisième de « main ». */
export function lireVariantes() {
  const rangees = new URL('variantes/', dossier);
  if (!existsSync(rangees)) return [];
  const problemes = [];
  const lues = readdirSync(rangees)
    .filter((f) => f.endsWith('.svg'))
    .map((f) => {
      const nom = f.slice(0, -4);
      const [, base, version] = nom.match(/^(.+)-v(\d+)$/) ?? [];
      if (!icones.some((i) => i.nom === base)) problemes.push(`${f} : attendu, nom-v2.svg`);
      const svg = readFileSync(new URL(f, rangees), 'utf8').trim();
      problemes.push(...defauts(nom, svg).map((d) => `variantes/${nom} : ${d}`));
      return { base, version: Number(version), svg };
    });
  if (problemes.length) throw new Error(`Variantes à corriger\n- ${problemes.join('\n- ')}`);
  return lues;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  try {
    console.log(`${lireIcones().length} icônes et ${lireVariantes().length} variantes conformes.`);
  } catch (erreur) {
    console.error(erreur.message);
    process.exitCode = 1;
  }
}
