// Couleurs : codes hexadécimaux, cercle colorimétrique et palettes de Gisèle.
import { m } from './paraglide/messages.js';

/** En sRGB, de 0 à 255. */
export type Rgb = [number, number, number];

/** Teinte en degrés, saturation et luminosité de 0 à 1 : le repère du cercle. */
export type Hsv = { hue: number; saturation: number; value: number };

export function sameColor(a: Rgb, b: Rgb): boolean {
  return a.every((part, i) => part === b[i]);
}

export function toHex(color: Rgb): string {
  return `#${color.map((part) => part.toString(16).padStart(2, '0')).join('')}`.toUpperCase();
}

/** Lit « #D59530 », « d59530 » ou « #abc ». Rien si ce n'est pas un code. */
export function fromHex(text: string): Rgb | null {
  const digits = /^\s*#?([\da-f]{6}|[\da-f]{3})\s*$/i.exec(text)?.[1];
  if (!digits) return null;
  const size = digits.length / 3;
  const part = (i: number) =>
    parseInt(digits.slice(i * size, (i + 1) * size).padStart(2, digits[i]), 16);
  return [part(0), part(1), part(2)];
}

export function toHsv([r, g, b]: Rgb): Hsv {
  const top = Math.max(r, g, b);
  const spread = top - Math.min(r, g, b);
  let sector = 0;
  if (spread && top === r) sector = (g - b) / spread;
  else if (spread && top === g) sector = 2 + (b - r) / spread;
  else if (spread) sector = 4 + (r - g) / spread;
  return {
    hue: (sector * 60 + 360) % 360,
    saturation: top ? spread / top : 0,
    value: top / 255,
  };
}

export function toRgb({ hue, saturation, value }: Hsv): Rgb {
  const part = (shift: number) => {
    const sector = (shift + hue / 60) % 6;
    const drop = saturation * Math.max(0, Math.min(sector, 4 - sector, 1));
    return Math.round(255 * value * (1 - drop));
  };
  return [part(5), part(3), part(1)];
}

/** Des gris un peu chauds, comme le reste de Gisèle, entre le blanc et le noir. */
const NEUTRALS = ['#ffffff', '#dcd6cc', '#aca498', '#756d63', '#3b342e', '#000000'];

export type Palette = { id: string; name: string; colors: Rgb[] };

/** Les catégories, puis les palettes progressives. Leurs couleurs viennent de design/tokens.css. */
export function palettes(): Palette[] {
  const styles = getComputedStyle(document.documentElement);
  const read = (id: string, name: string, count: number) => {
    const codes = Array.from({ length: count }, (_, i) =>
      styles.getPropertyValue(`--carto-${id}-${i + 1}`),
    );
    return { id, name, colors: known(codes) };
  };
  return [
    read('categorie', m.palette_categories(), 8),
    read('ocre', m.palette_ochre(), 6),
    read('racine', m.palette_root(), 6),
    read('sauge', m.palette_sage(), 6),
    read('marne', m.palette_marl(), 6),
    { id: 'neutre', name: m.palette_neutral(), colors: known(NEUTRALS) },
  ];
}

function known(codes: string[]): Rgb[] {
  return codes.map(fromHex).filter((color) => color !== null);
}
