// Contrôle des directions : contrastes WCAG AA et palettes lisibles par les daltoniens.
// Usage : node design/source/verifier.mjs
import { contraste, dansGamut, distanceMin, ecartMin, hex, suite } from './couleur.mjs';
import { directions, rampe } from './directions.mjs';

// [couleur, fond, seuil] : 4,5 pour le texte, 3 pour les contours utiles et les repères.
export const PAIRES = [
  ...['fond', 'surface', 'retrait', 'choix'].flatMap((f) => [
    ['texte', f, 4.5],
    ['texte-2', f, 4.5],
  ]),
  ...['succes', 'alerte', 'erreur', 'accent-texte'].flatMap((c) => [
    [c, 'surface', 4.5],
    [c, 'fond', 4.5],
  ]),
  ['sur-accent', 'accent', 4.5],
  ['sur-barre', 'barre', 4.5],
  ['filet-fort', 'surface', 3],
  ['filet-fort', 'fond', 3],
  ['selection', 'surface', 3],
  ['texte', 'selection-fond', 4.5],
  ['texte-2', 'selection-fond', 4.5],
];
const ECART = { qualitative: 10, rampe: 7, sansValeur: 7, suite: 0.035, grille: 9 };

let echecs = 0;
const note = (ok, texte) => {
  if (!ok) echecs++;
  console.log(`${ok ? '  ok   ' : '  ÉCHEC'} ${texte}`);
};
for (const d of directions) {
  console.log(`\n${d.nom}`);
  for (const [nom, t] of Object.entries(d.themes)) {
    const r = PAIRES.filter(([a, b]) => t[a] && t[b]).map(([a, b, s]) => [
      contraste(hex(t[a]), hex(t[b])),
      a,
      b,
      s,
    ]);
    for (const [v, a, b, s] of r) if (v < s) note(false, `${nom} ${a} / ${b} : ${v.toFixed(2)}`);
    const hors = Object.entries(t).filter(([, c]) => !dansGamut(c));
    if (hors.length)
      console.log(`  info   ${nom}, saturation réduite : ${hors.map(([n]) => n).join(', ')}`);
    const texte = r.filter((x) => x[3] === 4.5).map((x) => x[0]);
    note(true, `${nom} : ${r.length} paires, texte au minimum à ${Math.min(...texte).toFixed(2)}`);
  }
  const {
    sequentielles,
    divergente,
    autresDivergentes = [],
    densites = [],
    qualitative,
    autresQualitatives = [],
    bivariees = [],
    sansValeur,
  } = d.carto;
  for (const [n, c] of sequentielles) {
    const e = ecartMin(rampe(c, 6), true);
    note(e >= ECART.rampe, `séquentielle ${n}, 6 classes : écart ${e.toFixed(1)}`);
  }
  for (const [n, a, b] of [divergente, ...autresDivergentes]) {
    const e = ecartMin([...rampe(a, 4), ...rampe(b, 4).slice(1)]);
    note(e >= ECART.rampe, `divergente ${n}, 7 classes : écart ${e.toFixed(1)}`);
  }
  // Du bleu au rouge, la clarté monte puis redescend : c'est l'usage pour une carte de chaleur, mais
  // elle se lit moins bien. Un simple renseignement.
  for (const [n, c] of densites)
    console.log(`  info   densité ${n}, couleurs voisines : écart ${ecartMin(c, true).toFixed(1)}`);
  for (const [n, lignes] of bivariees) {
    const c = lignes.flat();
    const e = ecartMin(c);
    note(e >= ECART.grille, `bivariée ${n}, 9 couleurs : écart ${e.toFixed(1)}`);
    const g = Math.min(...c.map((x) => ecartMin([x, sansValeur])));
    note(
      g >= ECART.sansValeur,
      `bivariée ${n}, avec le gris « Sans valeur » : écart ${g.toFixed(1)}`,
    );
  }
  for (const [n, c] of [['Terroir', qualitative], ...autresQualitatives]) {
    const q = ecartMin(c);
    note(q >= ECART.qualitative, `qualitative ${n}, 8 classes : écart ${q.toFixed(1)}`);
    if (!sansValeur) continue;
    const g = ecartMin([...c, sansValeur]);
    note(
      g >= ECART.sansValeur,
      `qualitative ${n}, avec le gris « Sans valeur » : écart ${g.toFixed(1)}`,
    );
    const s = distanceMin([...c, ...suite(c, 128, [sansValeur])]);
    note(s >= ECART.suite, `qualitative ${n}, 128 couleurs : distance OKLab ${s.toFixed(3)}`);
  }
}
if (echecs) {
  console.error(`\n${echecs} contrôle(s) en échec`);
  process.exitCode = 1;
} else console.log('\nTous les contrôles passent.');
