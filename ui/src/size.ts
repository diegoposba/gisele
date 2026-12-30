// Taille des entités d'après un nombre : un cercle par point ou par polygone, des traits plus ou
// moins épais. Rust calcule celle de chacune.
import { invoke } from '@tauri-apps/api/core';
import { type Measure } from './choropleth';
import type { Rgb } from './color';
import type { Layer } from './layers';
import type { Entry, LegendStyle, Line, Look } from './legend';
import { m } from './paraglide/messages.js';

/** Mêmes champs que `Scale`, dans src-tauri/src/size.rs. En pixels, sauf l'opacité. */
export type Scale = {
  /** Diamètre du plus grand cercle, contour compris. */
  largest: number;
  /** Épaisseur du trait le plus large. */
  widest: number;
  /** Opacité des cercles, en pour cent. */
  opacity: number;
  /** Épaisseur de leur contour. */
  ringWidth: number;
};

/** Polygones sous les cercles. Mêmes champs que `Ground`, dans src-tauri/src/size.rs. */
export type Ground = {
  shown: boolean;
  color: Rgb;
  /** En pour cent. */
  opacity: number;
  outline: Rgb;
  outlineWidth: number;
};

/** Mêmes champs que `Brief`, dans src-tauri/src/size.rs. */
export type Size = LegendStyle &
  Measure & {
    /** Type dont viennent les couleurs, avec les mêmes réglages. `simple` : celles d'`items`. */
    color: Look;
    scale: Scale;
    ground: Ground;
    /** Aspect des nombres positifs, puis des négatifs. */
    items: [Entry, Entry];
  };

/** Mêmes champs que `Sizing`, dans src-tauri/src/size.rs. */
export type Sizing = {
  /** Faux : le champ n'existe plus. */
  found: boolean;
  /** Des entités n'ont pas de valeur. */
  empty: boolean;
  /** Toutes les valeurs sont entières. */
  whole: boolean;
  /** Valeurs extrêmes. `null` : aucune entité n'a de valeur. */
  range: [number, number] | null;
};

/** Ce qui se dessine : des traits pour des lignes, des cercles pour le reste. */
export function markOf(kind: Layer['kind']): 'lines' | 'points' {
  return kind === 'lines' ? 'lines' : 'points';
}

/** Lignes utiles de la légende : 0 pour les nombres positifs, 1 pour les négatifs. */
export function signsOf(sizing: Sizing | null): number[] {
  const [min, max] = sizing?.range ?? [0, 0];
  if (min >= 0) return [0];
  return max > 0 ? [0, 1] : [1];
}

/** Une ligne par signe, si les deux se trouvent dans la couche. */
export function signLines({ items }: Size, sizing: Sizing): Line[] {
  const signs = signsOf(sizing);
  if (signs.length < 2) return [];
  const names = [m.size_positive(), m.size_negative()];
  return signs.map((rank) => ({ rank, entry: items[rank], usual: names[rank] }));
}

/** Pour montrer des tailles seules, quand la couleur dit autre chose. */
const NEUTRAL: Rgb = [138, 130, 117];

/** Aspect d'un signe de la légende, `rank`, sans sa couleur : les nombres négatifs ont une marque. */
export function neutral(entry: Entry, rank: number): Entry {
  return { ...entry, color: NEUTRAL, outline: null, marked: rank === 1 };
}

const ROUND = [9, 8, 7, 6, 5, 4, 3, 2.5, 2, 1.5, 1];

/** Le nombre rond juste en dessous. */
function roundOf(value: number): number {
  const unit = 10 ** Math.floor(Math.log10(value));
  const step = ROUND.find((step) => step * unit <= value * (1 + 1e-9)) ?? 1;
  return Number((step * unit).toPrecision(3));
}

/** Valeurs rondes que montre la légende, de la plus grande à la plus petite, sans leur signe. Leurs
 *  tailles, en parts de la plus grande, se distinguent bien. */
export function examples(
  { range, whole }: Sizing,
  mark: 'lines' | 'points',
): { value: number; share: number }[] {
  const most = Math.max(...(range ?? [0]).map(Math.abs));
  if (!(most > 0)) return [];
  const parts = mark === 'lines' ? [1, 1 / 2, 1 / 6] : [1, 1 / 4, 1 / 20];
  const values = parts.map((part) => {
    const round = roundOf(most * part);
    return whole ? Math.max(1, Math.floor(round)) : round;
  });
  return [...new Set(values)].map((value) => {
    const part = value / most;
    return { value, share: mark === 'lines' ? part : Math.sqrt(part) };
  });
}

export function sizeBy(id: number, measure: Measure): Promise<void> {
  return invoke('size_by', { id, measure });
}

export function setSizeColor(id: number, look: Look) {
  void invoke('set_size_color', { id, look });
}

export function setScale(id: number, scale: Scale, ground: Ground) {
  void invoke('set_scale', { id, scale, ground });
}
