// Conversions et contrôles de couleur : OKLCH, contraste WCAG 2, daltonisme (Machado 2009), CIEDE2000.
const rad = Math.PI / 180;
const versSrgb = (c) => (c <= 0.0031308 ? 12.92 * c : 1.055 * c ** (1 / 2.4) - 0.055);
const versLin = (c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);

export function oklchVersLin([l, c, h]) {
  const a = c * Math.cos(h * rad);
  const b = c * Math.sin(h * rad);
  const L = (l + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const M = (l - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const S = (l - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return [
    4.0767416621 * L - 3.3077115913 * M + 0.2309699292 * S,
    -1.2684380046 * L + 2.6097574011 * M - 0.3413193965 * S,
    -0.0041960863 * L - 0.7034186147 * M + 1.707614701 * S,
  ];
}
export const dansGamut = (t) => oklchVersLin(t).every((v) => v >= -0.0005 && v <= 1.0005);
const borne = (v) => Math.min(1, Math.max(0, v));
/** Réduit la saturation jusqu'à entrer dans le sRGB. */
export function ajuste([l, c, h]) {
  let k = c;
  while (k > 0 && !dansGamut([l, k, h])) k -= 0.002;
  return [l, Math.max(0, k), h];
}
export const linVersHex = (lin) =>
  '#' +
  lin
    .map((v) =>
      Math.round(versSrgb(borne(v)) * 255)
        .toString(16)
        .padStart(2, '0'),
    )
    .join('');
export const hexVersLin = (x) =>
  [1, 3, 5].map((i) => versLin(parseInt(x.slice(i, i + 2), 16) / 255));
export const hex = (t) => linVersHex(oklchVersLin(ajuste(t)));

const lum = (x) => {
  const [r, g, b] = hexVersLin(x);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
export function contraste(a, b) {
  const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p);
  return (x + 0.05) / (y + 0.05);
}

const CVD = {
  protan: [
    0.152286, 1.052583, -0.204868, 0.114503, 0.786281, 0.099216, -0.003882, -0.048116, 1.051998,
  ],
  deutan: [
    0.367322, 0.860646, -0.227968, 0.280085, 0.672501, 0.047413, -0.01182, 0.04294, 0.968881,
  ],
  tritan: [
    1.255528, -0.076749, -0.178779, -0.078411, 0.930809, 0.147602, 0.004733, 0.691367, 0.3039,
  ],
};
export function simule(x, type) {
  if (!CVD[type]) return x;
  const [r, g, b] = hexVersLin(x);
  const m = CVD[type];
  return linVersHex([0, 3, 6].map((i) => m[i] * r + m[i + 1] * g + m[i + 2] * b));
}

function lab(x) {
  const [r, g, b] = hexVersLin(x);
  const f = (t) => (t > 216 / 24389 ? Math.cbrt(t) : (24389 / 27) * (t / 116) + 4 / 29);
  const X = f((0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / 0.95047);
  const Y = f(0.2126729 * r + 0.7151522 * g + 0.072175 * b);
  const Z = f((0.0193339 * r + 0.119192 * g + 0.9503041 * b) / 1.08883);
  return [116 * Y - 16, 500 * (X - Y), 200 * (Y - Z)];
}
export function deltaE(p, q) {
  const [l1, a1, b1] = lab(p);
  const [l2, a2, b2] = lab(q);
  const cm = (Math.hypot(a1, b1) + Math.hypot(a2, b2)) / 2;
  const g = 0.5 * (1 - Math.sqrt(cm ** 7 / (cm ** 7 + 25 ** 7)));
  const [x1, x2] = [a1 * (1 + g), a2 * (1 + g)];
  const [c1, c2] = [Math.hypot(x1, b1), Math.hypot(x2, b2)];
  const an = (y, x) => (Math.atan2(y, x) / rad + 360) % 360;
  const [h1, h2] = [c1 ? an(b1, x1) : 0, c2 ? an(b2, x2) : 0];
  let dh = c1 * c2 ? h2 - h1 : 0;
  if (dh > 180) dh -= 360;
  if (dh < -180) dh += 360;
  const dL = l2 - l1;
  const dC = c2 - c1;
  const dH = 2 * Math.sqrt(c1 * c2) * Math.sin((dh / 2) * rad);
  const L = (l1 + l2) / 2;
  const C = (c1 + c2) / 2;
  let H = h1 + h2;
  if (c1 * c2) {
    if (Math.abs(h1 - h2) > 180) H += H < 360 ? 360 : -360;
    H /= 2;
  }
  const T =
    1 -
    0.17 * Math.cos((H - 30) * rad) +
    0.24 * Math.cos(2 * H * rad) +
    0.32 * Math.cos((3 * H + 6) * rad) -
    0.2 * Math.cos((4 * H - 63) * rad);
  const sl = 1 + (0.015 * (L - 50) ** 2) / Math.sqrt(20 + (L - 50) ** 2);
  const sc = 1 + 0.045 * C;
  const sh = 1 + 0.015 * C * T;
  const rt =
    -2 *
    Math.sqrt(C ** 7 / (C ** 7 + 25 ** 7)) *
    Math.sin(60 * Math.exp(-(((H - 275) / 25) ** 2)) * rad);
  return Math.sqrt((dL / sl) ** 2 + (dC / sc) ** 2 + (dH / sh) ** 2 + rt * (dC / sc) * (dH / sh));
}
export const VISIONS = ['normale', 'deutan', 'protan', 'tritan'];
/** Plus petit écart CIEDE2000, toutes visions confondues. `voisins` : classes adjacentes seulement. */
export function ecartMin(liste, voisins = false) {
  let min = Infinity;
  for (const v of VISIONS) {
    const s = liste.map((x) => simule(x, v));
    for (let i = 0; i < s.length; i++)
      for (let j = i + 1; j < (voisins ? Math.min(i + 2, s.length) : s.length); j++)
        min = Math.min(min, deltaE(s[i], s[j]));
  }
  return min;
}
