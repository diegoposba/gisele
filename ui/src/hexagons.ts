// Hexagones H3 d'une couche : ses entités y sont comptées, ou un de leurs champs résumé. Rust les
// regroupe et place les limites des classes, comme pour une choroplèthe.
import { invoke } from '@tauri-apps/api/core';
import type { Grading, Shades } from './choropleth';
import type { Field } from './feature.svelte';
import type { Weight } from './heatmap';
import { counted, type Layer } from './layers';
import { m } from './paraglide/messages.js';
import { getLocale } from './paraglide/runtime.js';

/** Façon de résumer les valeurs d'un hexagone. Mêmes noms que dans
 *  crates/gisele-core/src/hexagons.rs. */
export type Statistic = 'sum' | 'mean' | 'min' | 'max';

/** Mêmes champs que `Grid`, dans src-tauri/src/h3.rs. */
export type Grid = {
  /** Taille H3 : de 0, la plus grande, à 15. `null` : Rust en cherche une. */
  size: number | null;
  /** Leur largeur voulue à l'écran, s'ils suivent le zoom. */
  pixels: number | null;
  /** En pour cent. */
  opacity: number;
  outlineWidth: number;
  /** Les entités restent visibles, par-dessus. */
  shown: boolean;
};

/** Mêmes champs que `Brief`, dans src-tauri/src/h3.rs. */
export type Hexagons = Shades & {
  grid: Grid;
  /** `null` : le nombre d'entités. */
  value: Weight | null;
  statistic: Statistic;
};

/** Mêmes champs que `Locating`, au même endroit. */
export type Locating = {
  /** Faux : le champ n'existe plus. */
  found: boolean;
  /** Les surfaces sont en mètres carrés, et non en kilomètres carrés. */
  small: boolean;
};

/** Répartition de leurs nombres. */
export type Gathered = Grading & {
  /** Taille H3 de ceux que la carte montre. */
  size: number;
};

/** Mêmes champs que `Cell`, au même endroit. */
export type Cell = {
  count: number;
  /** `null` : aucune de ses entités n'a de valeur. */
  value: number | null;
  /** Identifiant H3. */
  code: string;
};

export const SMALLEST = 15;

export function statistics(): { statistic: Statistic; text: string }[] {
  return [
    { statistic: 'sum', text: m.h3_sum() },
    { statistic: 'mean', text: m.h3_mean() },
    { statistic: 'min', text: m.h3_min() },
    { statistic: 'max', text: m.h3_max() },
  ];
}

/** Largeur moyenne d'un hexagone, en mètres. Même calcul que `width`, dans
 *  crates/gisele-core/src/hexagons.rs. */
export function widthOf(size: number): number {
  const area = 510_065_621.7 / (2 + 120 * 7 ** size);
  return Math.sqrt((area * 2) / Math.sqrt(3)) * 1000;
}

/** « 2,4 km ». */
export function formatWidth(size: number): string {
  const width = widthOf(size);
  const [value, unit] = width < 1000 ? [width, 'm'] : [width / 1000, 'km'];
  return `${Number(value.toPrecision(2)).toLocaleString(getLocale())} ${unit}`;
}

/** Taille dont la largeur est la plus proche de celle-ci, en mètres. */
function nearest(width: number): number {
  const far = (size: number) => Math.abs(Math.log(widthOf(size) / width));
  const sizes = Array.from({ length: SMALLEST + 1 }, (_, size) => size);
  return sizes.reduce((best, size) => (far(size) < far(best) ? size : best));
}

/** Taille du moment. `scale` : échelle de la carte, en mètres par pixel. Même calcul que dans
 *  src-tauri/src/h3.rs. */
export function sizeAt({ size, pixels }: Grid, scale: number): number | null {
  return pixels && scale ? nearest(pixels * scale) : size;
}

/** Taille la plus proche d'une largeur écrite, dans l'unité de `size` si elle n'en a pas. */
export function sizeFor(value: number, written: string, size: number): number {
  const kilometers = /k/i.test(written) || (!/m/i.test(written) && widthOf(size) >= 1000);
  return nearest(Math.max(value, 1e-3) * (kilometers ? 1000 : 1));
}

/** Ce que donne un hexagone, en quelques mots : « population (somme) ». */
export function valueName({ kind, locating, h3 }: Layer): string {
  if (!h3?.value) {
    if (kind === 'points') return m.h3_points();
    return kind === 'polygons' ? m.h3_polygons() : m.h3_features();
  }
  const unit = locating?.small ? 'm²' : 'km²';
  const name = h3.value === 'area' ? m.h3_area({ unit }) : h3.value.field;
  const statistic = statistics().find(({ statistic }) => statistic === h3.statistic)!.text;
  return m.h3_value({ name, statistic: statistic.toLocaleLowerCase(getLocale()) });
}

export function formatHexagons(count: number): string {
  return counted(count, m.h3_hexagon, m.h3_hexagons);
}

/** Ce que dit la fiche d'un hexagone. */
export function cellFields(layer: Layer, { count, value, code }: Cell): Field[] {
  const digits =
    value !== null && Math.abs(value) < 1
      ? { maximumSignificantDigits: 3 }
      : { maximumFractionDigits: 2 };
  const total = { ...layer, h3: null };
  return [
    { name: valueName(total), value: count.toLocaleString(getLocale()) },
    ...(layer.h3?.value
      ? [{ name: valueName(layer), value: value?.toLocaleString(getLocale(), digits) ?? null }]
      : []),
    { name: m.h3_code(), value: code },
  ];
}

export function setGrid(id: number, grid: Grid) {
  void invoke('set_hexagons', { id, grid });
}

export function countHexagons(id: number, value: Weight | null, statistic: Statistic) {
  void invoke('count_hexagons', { id, value, statistic });
}
