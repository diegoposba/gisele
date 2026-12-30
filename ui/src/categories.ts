// Catégories d'une couche : une couleur par valeur d'un champ. Rust les garde, et range les
// entités. Un champ peut avoir des milliers de valeurs : seules les premières viennent avec la
// couche, les autres se lisent à mesure (`CategoryLines`).
import { invoke } from '@tauri-apps/api/core';
import source from '../../design/palettes.json';
import { fromHex, shaded, type Rgb } from './color';
import { formatValue, type Value } from './feature.svelte';
import type { Layer } from './layers';
import { m } from './paraglide/messages.js';

/** Types de représentation. Mêmes noms que `Look`, dans src-tauri/src/categories.rs. */
export type Look = 'simple' | 'categories';

/** Aspect d'une catégorie. `name` : écrit à la main. `outline` : absent s'il suit la couleur. */
export type Entry = {
  name?: string | null;
  color: Rgb;
  outline?: Rgb | null;
  hidden?: boolean;
};
/** `rank` : ce qui la désigne auprès de Rust. Il ne change pas quand l'ordre change. */
export type Category = Entry & { rank: number; value: Exclude<Value, null> };

/** Mêmes champs que `Brief`, dans src-tauri/src/categories.rs. */
export type Categories = {
  field: string;
  /** Titre de la légende. `null` : le nom du champ. */
  title: string | null;
  palette: string;
  reversed: boolean;
  /** Les premières, dans l'ordre de la légende. */
  first: Category[];
  count: number;
  /** Change dès que l'une d'elles change : ce que l'on a lu est à relire. */
  turn: number;
  /** Entités sans valeur. */
  empty: Entry;
  /** Le même contour, `outline`, pour toutes les entités. */
  sameOutline: boolean;
  outline: Rgb;
};

export type Sorting = {
  /** Faux : le champ n'existe plus. */
  found: boolean;
  /** Des entités n'ont pas de valeur. */
  empty: boolean;
};

/** Une ligne de la légende. */
export type Line = {
  /** `null` : « Sans valeur », toujours à la fin. */
  rank: number | null;
  entry: Entry;
  /** Son nom, tant que l'utilisateur n'en écrit pas un autre. */
  usual: string;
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

/** Types de représentation d'une couche. Sans `look` : prévu, pas encore fait (docs/M3.md). */
export function looksFor(kind: Layer['kind']): { text: string; look?: Look }[] {
  return [
    { text: m.look_simple(), look: 'simple' },
    { text: m.look_categories(), look: 'categories' },
    { text: m.look_choropleth() },
    ...(kind === 'mixed' ? [] : [{ text: m.look_size() }]),
    ...(kind === 'points' ? [{ text: m.look_heatmap() }, { text: m.look_h3() }] : []),
  ];
}

/** Les catégories que la couche montre, si elle est représentée ainsi et que son champ existe. */
export function shownCategories({ look, categories, sorting }: Layer): Categories | null {
  return look === 'categories' && sorting?.found !== false ? categories : null;
}

export function lineOf(category: Category): Line {
  return { rank: category.rank, entry: category, usual: formatValue(category.value) };
}

/** La ligne « Sans valeur ». Aucune si toutes les entités en ont une. */
export function emptyLine({ categories, sorting }: Layer): Line | null {
  if (!categories || !sorting?.empty) return null;
  return { rank: null, entry: categories.empty, usual: m.category_empty() };
}

/** Contour d'une catégorie sur la carte. Mêmes règles que `Categories::tint`, dans Rust. */
export function outlineOf(entry: Entry, { sameOutline, outline }: Categories): Rgb {
  return sameOutline ? outline : (entry.outline ?? shaded(entry.color));
}

export function setLook(id: number, look: Look) {
  void invoke('set_look', { id, look });
}

export function readFields(id: number): Promise<{ name: string; numeric: boolean }[]> {
  return invoke('layer_fields', { id });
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

export function setCategory(
  id: number,
  rank: number | null,
  { name, color, outline, hidden }: Entry,
) {
  const entry = { name, color, outline, hidden: hidden ?? false };
  void invoke('set_category', { id, rank, entry });
}

/** `from`, `to` : places dans la légende. */
export function moveCategory(id: number, from: number, to: number) {
  void invoke('move_category', { id, from, to });
}

export function setLegendTitle(id: number, title: string | null) {
  void invoke('set_legend_title', { id, title });
}

export function setPalette(id: number, palette: string, reversed: boolean) {
  void invoke('set_palette', { id, palette, reversed });
}

export function setCategoryOutline(id: number, same: boolean, color: Rgb) {
  void invoke('set_category_outline', { id, same, color });
}
