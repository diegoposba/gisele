/* global D */
const $ = (s) => document.querySelector(s);
const $$ = (s) => [...document.querySelectorAll(s)];
const racine = document.documentElement;

function theme(nom) {
  racine.dataset.theme = nom;
  for (const b of $$('[data-theme-choix]'))
    b.setAttribute('aria-pressed', String(b.dataset.themeChoix === nom));
  for (const a of $$('.entete nav a')) a.hash = nom;
}
for (const b of $$('[data-theme-choix]'))
  b.addEventListener('click', () => theme(b.dataset.themeChoix));
theme(location.hash === '#sombre' ? 'sombre' : 'clair');

for (const b of $$('[data-panneaux-choix]'))
  b.addEventListener('click', () => {
    racine.dataset.panneaux = b.dataset.panneauxChoix;
    for (const x of $$('[data-panneaux-choix]')) x.setAttribute('aria-pressed', String(x === b));
  });

function choisir(i) {
  const c = D.c[i];
  $('.fiche').hidden = !c;
  for (const id of ['#lisere', '#choisie'])
    $(id).setAttribute('d', c ? $(`#communes [data-i="${i}"]`).getAttribute('d') : '');
  if (c)
    ['nom', 'code', 'pop', 'km2', 'dens'].forEach(
      (k, n) => ($(`[data-f=${k}]`).textContent = c[n]),
    );
  for (const r of $$('tr[data-i]')) r.setAttribute('aria-selected', String(+r.dataset.i === i));
}
$('#communes').addEventListener('click', (e) => e.target.dataset.i && choisir(+e.target.dataset.i));
$('[data-fermer]').addEventListener('click', () => choisir(-1));
for (const r of $$('tr[data-i]')) {
  r.addEventListener('click', () => choisir(+r.dataset.i));
  r.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      choisir(+r.dataset.i);
    }
  });
}
choisir(D.c.findIndex((c) => c[0] === 'Roussillon'));

const cible = {
  communes: '#communes',
  contours: '#contours',
  population: '#population',
  fond: '.fond-osm',
};
for (const b of $$('[data-voir]'))
  b.addEventListener('change', () =>
    $(cible[b.dataset.voir]).toggleAttribute('hidden', !b.checked),
  );
$('[data-adoucir]').addEventListener('change', (e) =>
  $('.fond-osm').classList.toggle('adouci', e.target.checked),
);
$('[data-opacite]').addEventListener('input', (e) => {
  $('#communes').style.opacity = e.target.value / 100;
  e.target.nextElementSibling.textContent = `${e.target.value} %`;
});
$('[data-palette]').addEventListener('change', (e) =>
  D.p[e.target.value].forEach((c, i) => racine.style.setProperty(`--c${i}`, c)),
);
for (const g of $$('.scene .segment, .onglets'))
  g.addEventListener('click', (e) => {
    const b = e.target.closest('button');
    if (!b) return;
    const attr = b.hasAttribute('aria-pressed') ? 'aria-pressed' : 'aria-selected';
    for (const x of g.children) x.setAttribute(attr, String(x === b));
  });

const carte = $('.carte');
carte.addEventListener('pointermove', (e) => {
  const p = new DOMPoint(e.clientX, e.clientY).matrixTransform(carte.getScreenCTM().inverse());
  const n = 2 ** D.z * 256;
  const lon = ((p.x + D.x0 * 256) / n) * 360 - 180;
  const lat = (Math.atan(Math.sinh(Math.PI * (1 - (2 * (p.y + D.y0 * 256)) / n))) * 180) / Math.PI;
  const f = (v) => v.toFixed(4).replace('.', ',');
  $('[data-coord]').textContent = `${f(lat)}° N\u2002${f(lon)}° E`;
});
// Barre d'échelle : 10 km réels à la latitude du centre.
const ajusterEchelle = () => {
  const mpp = (40075016.7 * Math.cos((43.93 * Math.PI) / 180)) / (2 ** D.z * 256);
  $('.echelle i').style.width = `${(10000 / mpp) * carte.getScreenCTM().a}px`;
};
addEventListener('resize', ajusterEchelle);
ajusterEchelle();
