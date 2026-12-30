// Couleurs : codes hexadécimaux, repère du sélecteur, couleurs par défaut et pipette.

/** En sRGB, de 0 à 255. */
export type Rgb = [number, number, number];

/** Teinte en degrés, saturation et luminosité de 0 à 1 : le repère du sélecteur. */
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

/** Part de lumière d'un composant, de 0 à 1. */
function toLinear(part: number): number {
  const c = part / 255;
  return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
}

/** Contour assorti à une couleur. Même calcul que `shaded`, dans crates/gisele-core/src/style.rs. */
export function shaded(color: Rgb): Rgb {
  const toSrgb = (c: number) => (c <= 0.0031308 ? c * 12.92 : 1.055 * c ** (1 / 2.4) - 0.055);
  const [r, g, b] = color.map((part) => Math.round(toSrgb(toLinear(part) * 0.35) * 255));
  return [r, g, b];
}

/** Couleur d'une marque posée sur une autre : foncée si celle-ci est claire, et l'inverse. Même calcul
 *  que `ink`, dans crates/gisele-render/src/vector.wgsl. */
export function inkOn(color: Rgb): Rgb {
  const [r, g, b] = color.map(toLinear);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.2 ? [46, 27, 19] : [252, 249, 240];
}

/** Les huit couleurs que Gisèle donne aux nouvelles couches. Elles viennent de design/tokens.css. */
export function defaultColors(): Rgb[] {
  const styles = getComputedStyle(document.documentElement);
  return Array.from({ length: 8 }, (_, i) =>
    fromHex(styles.getPropertyValue(`--carto-categorie-${i + 1}`)),
  ).filter((color) => color !== null);
}

/** Fonction du navigateur, encore absente des types de TypeScript, et de Safari donc du Mac. */
type EyeDropper = { open: () => Promise<{ sRGBHex: string }> };
const { EyeDropper } = window as { EyeDropper?: new () => EyeDropper };

export const canPickFromScreen = EyeDropper !== undefined;

/** Pipette : couleur d'un point de l'écran, carte comprise. Rien si on y renonce avec Échap. */
export async function pickFromScreen(): Promise<Rgb | null> {
  if (!EyeDropper) return null;
  try {
    return fromHex((await new EyeDropper().open()).sRGBHex);
  } catch {
    return null;
  }
}
