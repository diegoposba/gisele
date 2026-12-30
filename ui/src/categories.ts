// Catégories d'une couche : une couleur par valeur d'un champ. Rust les garde, et range les
// entités. Un champ peut avoir des milliers de valeurs : seules les premières viennent avec la
// couche, les autres se lisent à mesure (`CategoryLines`).
import { invoke } from '@tauri-apps/api/core';
import source from '../../design/palettes.json';
import { fromHex, type Rgb } from './color';
import { formatValue, type Value } from './feature.svelte';
import type { Entry, LegendStyle, Line } from './legend';
import { m } from './paraglide/messages.js';

/** `rank` : ce qui la désigne auprès de Rust. Il ne change pas quand l'ordre change. */
export type Category = Entry & { rank: number; value: Exclude<Value, null> };

/** Mêmes champs que `Brief`, dans src-tauri/src/categories.rs. */
export type Categories = LegendStyle & {
  field: string;
  /** Les premières, dans l'ordre de la légende. */
  first: Category[];
  count: number;
  /** Change dès que l'une d'elles change : ce que l'on a lu est à relire. */
  turn: number;
};

export type Sorting = {
  /** Faux : le champ n'existe plus. */
  found: boolean;
  /** Des entités n'ont pas de valeur. */
  empty: boolean;
};

export type Palette = { id: string; name: string; colors: Rgb[] };

const NAMES: Record<string, () => string> = {
  terroir: m.palette_terroir,
  marche: m.palette_marche,
  lavis: m.palette_lavis,
  vitrail: m.palette_vitrail,
};

export function palettes(): Palette[] {
  return source.categories.map(({ id, colors }) => ({
    id,
    name: NAMES[id]?.() ?? id,
    colors: colors.map(fromHex).filter((color) => color !== null),
  }));
}

export function lineOf(category: Category): Line {
  return { rank: category.rank, entry: category, usual: formatValue(category.value) };
}

export function sortBy(id: number, field: string): Promise<void> {
  return invoke('sort_by', { id, field });
}

/** Catégories dont la valeur ou le nom contient `search`. `total` : combien, en tout. */
export function readCategories(
  layer: number,
  search: string,
  count: number,
): Promise<{ rows: Category[]; total: number }> {
  return invoke('category_page', { layer, search, skip: 0, count });
}

/** `from`, `to` : places dans la légende. */
export function moveCategory(id: number, from: number, to: number) {
  void invoke('move_category', { id, from, to });
}
