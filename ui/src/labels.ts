// Étiquettes d'une couche : le texte d'un champ, écrit sur la carte. Rust choisit celles qui se
// montrent, et les dessine : ici, de quoi les régler.
import { invoke } from '@tauri-apps/api/core';
import type { Rgb } from './color';
import { NAME } from './feature.svelte';
import type { Layer } from './layers';
import { readFields } from './legend';
import { m } from './paraglide/messages.js';
import { getLocale } from './paraglide/runtime.js';

/** Style d'une police. Mêmes champs que `Face`, dans crates/gisele-core/src/labels.rs. */
export type Face = {
  /** De 100, très fin, à 900, très gras. */
  weight: number;
  italic: boolean;
  /** De 1, très étroit, à 9, très large. */
  width: number;
};

/** Par rapport à son point. `free` : là où il y a de la place. */
export type Side = 'free' | 'right' | 'left' | 'above' | 'below' | 'over';

/** Ce qui fait passer une étiquette avant une autre : les plus grandes valeurs d'un champ, ou les
 *  plus petites. */
export type Priority = { field: string; ascending: boolean };

/** Mêmes champs que `Labels`, dans src-tauri/src/labels.rs. */
export type Labels = Face & {
  shown: boolean;
  field: string;
  font: string;
  size: number;
  color: Rgb;
  /** Contour des lettres. */
  halo: Rgb;
  haloWidth: number;
  /** Pour les points. */
  side: Side;
  /** Pour les polygones : seulement si le texte y tient. */
  fits: boolean;
  /** Pour les lignes : dessus (`over`), au-dessus ou en dessous. */
  lineSide: Side;
  /** Le texte suit la courbe de la ligne. */
  curved: boolean;
  repeated: boolean;
  /** `null` : les plus grandes entités d'abord. */
  priority: Priority | null;
  /** Zooms auxquels il se montre. */
  zooms: [number, number];
};

/** Mêmes champs que `Font`, dans src-tauri/src/labels.rs. */
export type Font = {
  name: string;
  /** Livrée avec Gisèle. */
  own: boolean;
  /** Faite de symboles : on n'y lirait pas son nom. */
  symbols: boolean;
  /** Nom PostScript de son style le plus courant. */
  usual: string;
  faces: Face[];
};

/** Bornes des réglages, en pixels. Les mêmes que dans crates/gisele-core/src/labels.rs. */
export const SIZE = [6, 72];
export const HALO = [0, 5];
export const ZOOM = [0, 20];

const START: Omit<Labels, 'field'> = {
  shown: false,
  font: 'Bricolage Grotesque',
  weight: 500,
  italic: false,
  width: 5,
  size: 13,
  color: [51, 32, 26],
  halo: [255, 250, 242],
  haloWidth: 1.5,
  side: 'free',
  fits: false,
  lineSide: 'over',
  curved: true,
  repeated: false,
  priority: null,
  zooms: [ZOOM[0], ZOOM[1]],
};

export function setLabels(id: number, labels: Labels) {
  void invoke('set_labels', { id, labels });
}

/** Étiquettes proposées pour une couche, encore cachées. Rien si elle n'a aucun champ. */
export async function firstLabels(id: number): Promise<Labels | null> {
  const fields = await readFields(id);
  const texts = fields.filter(({ numeric }) => !numeric);
  const field = texts.find(({ name }) => NAME.test(name)) ?? texts[0] ?? fields[0];
  return field ? { ...START, field: field.name } : null;
}

/** Les nombres, « oui » et « non » s'écrivent sur la carte dans la langue de l'interface. */
export function setWords() {
  const decimal = getLocale() === 'fr' ? ',' : '.';
  void invoke('set_words', { words: { decimal, yes: m.yes(), no: m.no() } });
}

let fonts: Promise<Font[]> | undefined;

/** Polices de Gisèle, puis de l'ordinateur. Lues une seule fois. */
export function readFonts(): Promise<Font[]> {
  return (fonts ??= invoke<Font[]>('fonts').then((all) => {
    // Certaines ne se trouvent pas par leur nom de famille. Rien ne se charge avant de servir.
    for (const { name, own, symbols, usual } of all) {
      if (!own && !symbols) document.fonts.add(new FontFace(spare(name), `local(${quote(usual)})`));
    }
    return all;
  }));
}

const quote = (name: string) => `'${name.replace(/['\\]/g, '\\$&')}'`;
/** Nom d'une police dans la page, si son nom de famille n'y est pas connu. */
const spare = (name: string) => `${name} (Gisèle)`;

const WEIGHTS: Record<number, () => string> = {
  100: m.weight_thin,
  200: m.weight_extra_light,
  300: m.weight_light,
  350: m.weight_semi_light,
  400: m.weight_regular,
  500: m.weight_medium,
  600: m.weight_semi_bold,
  700: m.weight_bold,
  800: m.weight_extra_bold,
  900: m.weight_black,
  950: m.weight_extra_black,
};

const WIDTHS: Record<number, () => string> = {
  1: m.width_extra_condensed,
  2: m.width_extra_condensed,
  3: m.width_condensed,
  4: m.width_semi_condensed,
  6: m.width_semi_expanded,
  7: m.width_expanded,
  8: m.width_extra_expanded,
  9: m.width_extra_expanded,
};

/** « Gras italique », par exemple. */
export function faceName({ weight, italic, width }: Face): string {
  const known = Object.keys(WEIGHTS).map(Number);
  const nearest = known.reduce((best, next) =>
    Math.abs(next - weight) < Math.abs(best - weight) ? next : best,
  );
  const words = [WIDTHS[width]?.(), nearest === 400 ? undefined : WEIGHTS[nearest]()];
  if (italic) words.push(m.face_italic());
  const name = words.filter(Boolean).join(' ') || WEIGHTS[400]();
  return name[0].toLocaleUpperCase(getLocale()) + name.slice(1);
}

/** Le style qui ressemble le plus à celui-ci. */
export function nearestFace(faces: Face[], { weight, italic, width }: Face): Face {
  const gap = (face: Face) =>
    Math.abs(face.weight - weight) +
    (face.italic === italic ? 0 : 1000) +
    Math.abs(face.width - width) * 100;
  return faces.reduce((best, next) => (gap(next) < gap(best) ? next : best));
}

/** De 1, très étroit, à 9, très large, en pour cent. */
const STRETCH = [50, 62.5, 75, 87.5, 100, 112.5, 125, 150, 200];

/** Pour écrire un texte dans ce style. Une police que la page ne trouve pas laisse la sienne. */
export function faceCss(font: string, { weight, italic, width }: Face): string {
  const slant = italic ? 'italic ' : '';
  const stretch = STRETCH[width - 1] ?? 100;
  const names = `${quote(font)}, ${quote(spare(font))}, var(--police-texte)`;
  return `font: ${slant}${weight} 1em/20px ${names}; font-stretch: ${stretch}%`;
}

/** Pour écrire le nom d'une police avec elle, dans son style le plus courant. */
export function fontCss({ name, symbols, faces }: Font): string | undefined {
  if (symbols) return undefined;
  return faceCss(name, nearestFace(faces, { weight: 400, italic: false, width: 5 }));
}

/** Ce que la couche a à nommer, selon ce qu'elle contient. */
export function placementsFor(kind: Layer['kind']) {
  const holds = (own: Layer['kind']) => kind === 'mixed' || kind === own;
  return { points: holds('points'), lines: holds('lines'), polygons: holds('polygons') };
}

/** Qui passe d'abord, si aucun champ ne le dit. */
export function usualOrder(kind: Layer['kind']): string {
  if (kind === 'points') return m.labels_order_file();
  return kind === 'lines' ? m.labels_order_longest() : m.labels_order_largest();
}

export function sides(): { side: Side; text: string }[] {
  return [
    { side: 'free', text: m.labels_side_free() },
    { side: 'right', text: m.labels_side_right() },
    { side: 'left', text: m.labels_side_left() },
    { side: 'above', text: m.labels_side_above() },
    { side: 'below', text: m.labels_side_below() },
    { side: 'over', text: m.labels_side_over() },
  ];
}

export function lineSides(): { side: Side; text: string }[] {
  return [
    { side: 'over', text: m.labels_side_on_line() },
    { side: 'above', text: m.labels_side_above() },
    { side: 'below', text: m.labels_side_below() },
  ];
}
