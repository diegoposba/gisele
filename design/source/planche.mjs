// Génère une planche de style par direction, dans un seul fichier HTML lisible hors ligne.
// Usage : node design/source/planche.mjs
import { readFileSync, writeFileSync } from 'node:fs';
import { contraste, ecartMin, hex, simule, VISIONS } from './couleur.mjs';
import { directions, rampe } from './directions.mjs';

const ici = new URL('.', import.meta.url);
const b64 = (f) => readFileSync(new URL(f, ici)).toString('base64');
const carte = JSON.parse(readFileSync(new URL('carte.json', ici), 'utf8'));
const css = readFileSync(new URL('planche.css', ici), 'utf8');
const js = readFileSync(new URL('planche.js', ici), 'utf8');
const image = b64('carte.webp');

const nf = (n, d = 0) =>
  n.toLocaleString('fr-FR', { minimumFractionDigits: d, maximumFractionDigits: d });
const oklch = ([l, c, h]) => `oklch(${l} ${c} ${h})`;
const BORNES = [20, 50, 100, 250, 1000];
const classe = (v) => BORNES.filter((b) => v >= b).length;
const LIBELLES = [
  'moins de 20',
  '20 à 50',
  '50 à 100',
  '100 à 250',
  '250 à 1 000',
  '1 000 et plus',
];

const icone = (t) =>
  `<span class="ico" title="Emplacement d’icône : ${t}" aria-hidden="true"></span>`;

function police(p, role) {
  const face = (fichier, style) =>
    `@font-face{font-family:'${p.nom}';src:url(data:font/woff2;base64,${b64(`../polices/${fichier}.woff2`)}) format('woff2');font-weight:${p.graisse};font-style:${style}}`;
  return {
    faces: [face(p.fichier, 'normal'), ...(p.italique ? [face(p.italique, 'italic')] : [])],
    role,
  };
}

function variables(d) {
  const bloc = (t, nom) =>
    Object.entries(t)
      .map(([k, v]) => `--${k}:${oklch(v)};`)
      .join('') + `--ombre:${d.ombre[nom]};color-scheme:${nom === 'clair' ? 'light' : 'dark'};`;
  const cl = rampe(d.carto.sequentielles[0][1], 6);
  return `:root{--titre:'${d.polices.titre.nom}',Georgia,serif;--corps:'${d.polices.texte.nom}',system-ui,sans-serif;--mono:'${d.polices.mono.nom}',Consolas,monospace;
--r1:${d.rayons.petit}px;--r2:${d.rayons.moyen}px;--r3:${d.rayons.grand}px;${cl.map((c, i) => `--c${i}:${c};`).join('')}--cercle:${d.carto.qualitative[3]};}
:root,[data-theme=clair]{${bloc(d.themes.clair, 'clair')}}
[data-theme=sombre]{${bloc(d.themes.sombre, 'sombre')}}`;
}

function couche({ id, nom, detail, visible, corps = '', legende }) {
  return `<li class="couche" data-couche="${id}"><span class="strate" aria-hidden="true">${legende}</span>
<div class="couche-tete"><label class="voir"><input type="checkbox" ${visible ? 'checked' : ''} data-voir="${id}"><span class="sr">Afficher </span><span class="couche-nom">${nom}</span></label><button class="nu" title="Options de la couche ${nom}">${icone('options')}<span class="sr">Options</span></button></div>
<p class="couche-detail">${detail}</p>${corps}</li>`;
}

function scene(d) {
  const chemins = carte.communes
    .map((c, i) => `<path data-i="${i}" class="k${classe(c.dens)}" d="${c.d}"/>`)
    .join('');
  const cercles = carte.communes
    .filter((c) => c.pop > 1500)
    .sort((a, b) => b.pop - a.pop)
    .map((c) => `<circle cx="${c.x}" cy="${c.y}" r="${(Math.sqrt(c.pop) / 8).toFixed(1)}"/>`)
    .join('');
  const legende = LIBELLES.map((l, i) => `<li><i class="k${i}"></i><span>${l}</span></li>`).join(
    '',
  );
  return `<section class="scene" aria-label="Maquette de l’application">
<svg class="carte" viewBox="0 0 ${carte.l} ${carte.h}" preserveAspectRatio="xMidYMid slice" role="img" aria-label="Carte de la densité de population des communes du Vaucluse">
<image class="fond-osm adouci" href="data:image/webp;base64,${image}" width="${carte.l}" height="${carte.h}"/>
<g id="communes">${chemins}</g><g id="contours">${carte.communes.map((c) => `<path d="${c.d}"/>`).join('')}</g><g id="population" hidden>${cercles}</g><path id="lisere"/><path id="choisie"/></svg>
<div class="barre"><strong class="marque">Gisèle</strong><nav aria-label="Menus de la maquette"><button class="menu">Projet</button><button class="menu">Données</button><button class="menu">Analyse</button><button class="menu">Mise en page</button></nav>
<div class="segment" role="group" aria-label="Vue"><button aria-pressed="true">2D</button><button aria-pressed="false">3D</button></div></div>
<aside class="panneau" aria-label="Couches"><header><h2>Le Vaucluse habité</h2><p class="legende-titre">151 communes, population municipale</p></header>
<div class="panneau-actions"><h3>Couches</h3><button class="btn second petit">${icone('ajouter')}Ajouter</button></div>
<ul class="couches">
${couche({ id: 'population', nom: 'Population', detail: 'Cercles proportionnels', visible: false, legende: '<i class="s-cercle"></i>' })}
${couche({ id: 'communes', nom: 'Densité', detail: 'Habitants par km²', visible: true, legende: [0, 1, 2, 3, 4, 5].map((i) => `<i class="k${i}"></i>`).join(''), corps: `<ul class="classes">${legende}</ul><label class="curseur"><span>Opacité</span><input type="range" min="0" max="100" value="82" data-opacite><output class="mono">82 %</output></label><label class="choix-palette"><span>Palette</span><select data-palette>${d.carto.sequentielles.map(([n]) => `<option>${n}</option>`).join('')}</select></label>` })}
${couche({ id: 'contours', nom: 'Limites communales', detail: 'Ligne, 151 entités', visible: true, legende: '<i class="s-ligne"></i>' })}
${couche({ id: 'fond', nom: 'Fond OpenStreetMap', detail: '<label class="case"><input type="checkbox" checked data-adoucir> Teintes adoucies</label>', visible: true, legende: '<i class="s-fond"></i>' })}
</ul></aside>
<aside class="fiche" aria-label="Commune sélectionnée" aria-live="polite"><header><h2 data-f="nom"></h2><button class="nu" data-fermer title="Fermer">${icone('fermer')}<span class="sr">Fermer</span></button></header>
<dl><dt>Code Insee</dt><dd data-f="code"></dd><dt>Population</dt><dd data-f="pop"></dd><dt>Superficie</dt><dd data-f="km2"></dd><dt>Densité</dt><dd data-f="dens"></dd></dl></aside>
<div class="zoom"><button title="Zoom avant">${icone('zoom avant')}<span class="sr">Zoom avant</span></button><button title="Zoom arrière">${icone('zoom arrière')}<span class="sr">Zoom arrière</span></button><button title="Cadrer sur les données">${icone('cadrer')}<span class="sr">Cadrer</span></button></div>
<footer class="etat"><span class="mono" data-coord>43,9000° N&ensp;5,2200° E</span><span class="mono">EPSG:3857</span><span class="echelle"><i></i><span class="mono">10 km</span></span><span class="credits">© les contributeurs d’<a href="https://www.openstreetmap.org/copyright">OpenStreetMap</a> · Communes : geo.api.gouv.fr</span></footer>
</section>`;
}

function typographie(d) {
  const { titre, texte, mono } = d.polices;
  const niveaux = [
    ['Titre de carte', 'n1', 'Forêts anciennes du Luberon', '28 / 34'],
    ['Titre de panneau', 'n2', 'Évapotranspiration à l’échelle du bassin', '20 / 26'],
    ['Section', 'n3', 'Symbologie par catégories', '14 / 20, 600'],
    [
      'Texte courant',
      'n4',
      'Où sont passés les cœurs de forêt ? Çà et là, un îlot ancien subsiste.',
      '14 / 21',
    ],
    [
      'Texte d’interface',
      'n5',
      'Discrétisation : quantiles, six classes, seuils arrondis',
      '13 / 18',
    ],
    ['Légende', 'n6', 'Sources : Insee, IGN. Réalisation : Gisèle', '12 / 16'],
  ];
  return `<section><h2>Typographie</h2><div class="typo"><div class="specimen"><p class="geant">${titre.nom}</p><p class="alphabet">Aa Éé Çç Œœ Àà Ùù Ïï &amp; 0123456789</p>
<p class="extrait">Les ocres de Roussillon doivent leur teinte aux oxydes de fer. ${titre.italique ? '<em>L’eau, le vent et les racines ont fait le reste.</em>' : 'L’eau, le vent et les racines ont fait le reste.'}</p></div>
<dl class="polices"><dt>Titres</dt><dd>${titre.nom}<small>${titre.credit}</small></dd><dt>Interface</dt><dd>${texte.nom}<small>${texte.credit}</small></dd><dt>Coordonnées et valeurs</dt><dd class="mono">${mono.nom}<small>${mono.credit}</small></dd></dl></div>
<table class="niveaux"><tbody>${niveaux.map(([n, c, t, v]) => `<tr><th scope="row">${n}</th><td class="${c}">${t}</td><td class="mono">${v}</td></tr>`).join('')}</tbody></table>
<div class="essais"><div><h3>Petites tailles</h3>${[11, 12, 13].map((p) => `<p style="font-size:${p}px">${p} px. Hydrographie, bâti remarquable, forêt publique, îlots regroupés</p>`).join('')}</div>
<div><h3>Chiffres alignés</h3><p class="mono chiffres">1 048 576,25<br>987 611,10<br>−4 071,08</p></div>
<div><h3>Coordonnées et confusions</h3><p class="mono">43,8761° N&ensp;5,3964° E<br>43° 52′ 34″ N&ensp;5° 23′ 47″ E<br>0 O o&ensp;1 l I&ensp;5 S&ensp;8 B</p></div></div></section>`;
}

const ROLES = {
  fond: 'Fond de l’application',
  surface: 'Panneaux',
  retrait: 'Survol, zones en retrait',
  filet: 'Séparations',
  'filet-fort': 'Contour des champs',
  texte: 'Texte',
  'texte-2': 'Texte secondaire',
  accent: 'Action principale',
  'accent-texte': 'Liens et accents',
  barre: 'Barre supérieure',
  choix: 'Rangée active',
  selection: 'Sélection sur la carte',
  'selection-fond': 'Rangée sélectionnée',
  lisere: 'Liseré de la sélection',
  succes: 'Succès',
  alerte: 'Alerte',
  erreur: 'Erreur',
};
function couleurs(d) {
  const contreQuoi = {
    accent: 'sur-accent',
    barre: 'sur-barre',
    fond: 'texte',
    surface: 'texte',
    retrait: 'texte',
    choix: 'texte',
    'selection-fond': 'texte',
    lisere: 'selection',
  };
  const bloc = (nom) => {
    const t = d.themes[nom];
    return `<div class="nuancier si-${nom}">${Object.entries(ROLES)
      .filter(([k]) => t[k])
      .map(([k, r]) => {
        const c = k === 'filet' ? null : contraste(hex(t[k]), hex(t[contreQuoi[k] ?? 'surface']));
        const role = contreQuoi[k]
          ? k === 'lisere'
            ? 'avec la sélection'
            : 'avec son texte'
          : 'sur panneau';
        return `<div class="teinte"><i style="background:var(--${k})"></i><strong>${r}</strong><code>--${k}</code><span class="mono">${t[k].map((v) => nf(v, 3).replace(/,?0+$/, '')).join(' / ')}</span><span class="mono">${c ? `${nf(c, 1)}:1 ${role}` : 'décoratif'}</span></div>`;
      })
      .join('')}</div>`;
  };
  return `<section><h2>Couleurs de l’interface</h2><p class="intro">Valeurs OKLCH (clarté, saturation, teinte) du thème affiché. Tout texte atteint au moins 4,5:1, les contours utiles 3:1.</p>${bloc('clair')}${bloc('sombre')}</section>`;
}

function cartographie(d) {
  const { sequentielles, divergente, qualitative } = d.carto;
  const div = [...rampe(divergente[1], 4), ...rampe(divergente[2], 4).slice(1)];
  const NOMS = {
    normale: 'Vision normale',
    deutan: 'Deutéranopie',
    protan: 'Protanopie',
    tritan: 'Tritanopie',
  };
  const bandes = [
    ...sequentielles.map(([n, c]) => ['Séquentielle', n, rampe(c, 6), true]),
    ['Divergente', divergente[0], div, false],
    ['Qualitative', 'Catégories', qualitative, false],
  ];
  return `<section><h2>Palettes cartographiques</h2><p class="intro">Indépendantes du thème : une carte exportée garde ses couleurs. Les trois lignes fines simulent les daltonismes ; l’écart est la plus petite différence CIEDE2000 mesurée, toutes visions confondues.</p>
<div class="palettes">${bandes
    .map(
      ([type, n, l, v]) =>
        `<figure><figcaption><strong>${n}</strong><span>${type}, écart ${nf(ecartMin(l, v), 1)}</span></figcaption>${VISIONS.map(
          (vis) =>
            `<div class="bande ${vis}" title="${NOMS[vis]}">${l.map((x) => `<i style="background:${simule(x, vis)}"></i>`).join('')}</div>`,
        ).join('')}<p class="mono codes">${l.join(' ')}</p></figure>`,
    )
    .join('')}</div></section>`;
}

function composants() {
  return `<section><h2>Composants</h2><div class="composants">
<div><h3>Boutons</h3><p class="rang"><button class="btn">Ouvrir un projet</button><button class="btn second">Importer</button><button class="btn discret">Annuler</button></p><p class="rang"><button class="btn" disabled>Exporter</button><button class="btn focus">Au clavier</button><button class="btn danger">Supprimer la couche</button></p></div>
<div><h3>Champs</h3><label class="champ">Nom de la couche<input type="text" value="Forêts anciennes"></label><label class="champ">Distance du tampon<input type="text" class="mono" value="deux cents" aria-invalid="true" aria-describedby="err"><small id="err" class="erreur">Saisissez un nombre, par exemple 250.</small></label><label class="champ">Discrétisation<select><option>Quantiles</option><option>Intervalles égaux</option><option>Jenks</option></select></label></div>
<div><h3>Choix</h3><p class="rang"><label class="case"><input type="checkbox" checked> Étiquettes</label><label class="case"><input type="checkbox"> Halo</label></p><p class="rang"><label class="case"><input type="radio" name="g" checked> Points</label><label class="case"><input type="radio" name="g"> Lignes</label><label class="case"><input type="radio" name="g"> Polygones</label></p><p class="rang"><label class="case"><input type="checkbox" class="bascule" checked> Accrochage</label></p><div class="onglets" role="tablist"><button role="tab" aria-selected="true">Style</button><button role="tab" aria-selected="false">Étiquettes</button><button role="tab" aria-selected="false">Source</button></div></div>
<div><h3>Menu contextuel</h3><div class="menu-ctx" role="menu"><button role="menuitem">Zoomer sur la couche</button><button role="menuitem" class="survol">Ouvrir la table<kbd>F6</kbd></button><button role="menuitem">Renommer<kbd>F2</kbd></button><hr><button role="menuitem" class="erreur">Supprimer</button></div></div>
<div><h3>Messages</h3><div class="message"><span class="succes">${icone('succès')}</span><p><strong class="succes">Couche importée</strong>151 communes, Lambert 93.</p></div><div class="message"><span class="alerte">${icone('alerte')}</span><p><strong class="alerte">Projection absente</strong>Choisissez le système de coordonnées pour placer la couche.</p></div><div class="message"><span class="erreur">${icone('erreur')}</span><p><strong class="erreur">Fichier .dbf introuvable</strong>Placez-le à côté du fichier .shp, puis réessayez.</p></div></div>
<div><h3>Attente et vide</h3><p class="progres-l"><span>Lecture de batiments.gpkg</span><span class="mono">62 %</span></p><progress max="100" value="62"></progress><div class="vide"><p class="vide-t">Aucune couche pour l’instant</p><p>Déposez un fichier sur la carte ou ouvrez-en un.</p><button class="btn second petit">Choisir un fichier</button></div></div>
</div></section>`;
}

function table() {
  const noms = [
    'Apt',
    'Roussillon',
    'Gordes',
    'Rustrel',
    'Bonnieux',
    'Avignon',
    'Carpentras',
    'Cavaillon',
    'Lourmarin',
    'Sault',
  ];
  const l = noms.map((n) => carte.communes.findIndex((c) => c.nom === n)).filter((i) => i >= 0);
  l.sort((a, b) => carte.communes[b].dens - carte.communes[a].dens);
  return `<section><h2>Table attributaire</h2><p class="intro">Cliquez une rangée : la commune se choisit aussi sur la carte, en haut de page.</p><div class="table"><table><thead><tr><th>Commune</th><th>Code</th><th class="n">Population</th><th class="n">Superficie (km²)</th><th class="n" aria-sort="descending">Densité (hab./km²) <span class="tri"></span></th><th>Classe</th></tr></thead><tbody>${l
    .map((i) => {
      const c = carte.communes[i];
      return `<tr data-i="${i}" tabindex="0"><td>${c.nom}</td><td class="mono">${c.code}</td><td class="mono n">${nf(c.pop)}</td><td class="mono n">${nf(c.km2, 2)}</td><td class="mono n">${nf(c.dens, 1)}</td><td><i class="pastille k${classe(c.dens)}"></i>${LIBELLES[classe(c.dens)]}</td></tr>`;
    })
    .join('')}</tbody></table></div></section>`;
}

function principes(d) {
  return `<section><h2>Espace, angles et profondeur</h2><div class="principes"><dl>${d.principes.map(([a, b]) => `<dt>${a}</dt><dd>${b}</dd>`).join('')}<dt>Icônes</dt><dd>${d.icones} Les carrés en pointillés de cette planche marquent leur place.</dd></dl>
<div><h3>Espacements</h3><div class="pas">${[4, 8, 12, 16, 24, 40, 64].map((p) => `<span><i style="width:${p}px;height:${p}px"></i><b class="mono">${p}</b></span>`).join('')}</div><h3>Angles et profondeur</h3><div class="angles"><span style="border-radius:var(--r1)">Champ</span><span style="border-radius:var(--r2)">Bouton</span><span class="flotte">Panneau</span></div></div></div></section>`;
}

for (const d of directions) {
  const vues = new Set();
  const faces = Object.entries(d.polices)
    .flatMap(([role, p]) => police(p, role).faces)
    .filter((f) => !vues.has(f) && vues.add(f))
    .join('\n');
  const donnees = JSON.stringify({
    x0: carte.x0,
    y0: carte.y0,
    z: carte.z,
    p: Object.fromEntries(d.carto.sequentielles.map(([n, c]) => [n, rampe(c, 6)])),
    c: carte.communes.map((c) => [
      c.nom,
      c.code,
      nf(c.pop),
      `${nf(c.km2, 2)} km²`,
      `${nf(c.dens, 1)} hab./km²`,
    ]),
  });
  const html = `<!doctype html>
<html lang="fr" data-theme="clair" data-direction="${d.id}" data-panneaux="ombre"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>Gisèle, direction ${d.nom}</title>
<style>${faces}
${variables(d)}
${css}</style></head><body>
<header class="entete"><nav aria-label="Directions">${directions.map((x) => `<a href="${x.id}.html"${x === d ? ' aria-current="page"' : ''}>${x.nom}</a>`).join('')}</nav><div class="reglages">${d.id === 'gisele' ? '<div class="segment" role="group" aria-label="Panneaux"><button data-panneaux-choix="ombre" aria-pressed="true">Ombre</button><button data-panneaux-choix="contour" aria-pressed="false">Contour</button></div>' : ''}<div class="segment" role="group" aria-label="Thème"><button data-theme-choix="clair" aria-pressed="true">Clair</button><button data-theme-choix="sombre" aria-pressed="false">Sombre</button></div></div></header>
<main>${scene(d)}
<section class="presentation"><h1>${d.nom}</h1><div><p class="phrase">${d.phrase}</p><p>${d.esprit}</p></div></section>
${typographie(d)}${couleurs(d)}${cartographie(d)}${composants()}${table()}${principes(d)}</main>
<script>const D=${donnees};
${js}</script></body></html>`;
  writeFileSync(new URL(`../${d.id}.html`, ici), html);
  console.log(`design/${d.id}.html`, `${Math.round(html.length / 1024)} Ko`);
}
