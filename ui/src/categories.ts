// Catégories d'une couche : une couleur par valeur d'un champ. Rust les garde, et range les
// entités.
import { invoke } from '@tauri-apps/api/core';
import source from '../../design/palettes.json';
import { fromHex, type Rgb } from './color';
import { formatValue, type Value } from './feature.svelte';
import type { ColumnSummary } from './filters';
import type { Layer } from './layers';
import { m } from './paraglide/messages.js';

/** Types de représentation. Mêmes noms que `Look`, dans src-tauri/src/categories.rs. */
export type Look = 'simple' | 'categories';

/** Une ligne de la légende. `name` : écrit à la main, ou `null` si c'est la valeur elle-même. */
export type Entry = { name: string | null; color: Rgb; hidden: boolean };
export type Category = Entry & { value: Exclude<Value, null> };

/** Mêmes champs que `Categories`, dans src-tauri/src/categories.rs. */
export type Categories = {
  field: string;
  /** Titre de la légende. `null` : le nom du champ. */
  title: string | null;
  palette: string;
  reversed: boolean;
  /** Dans l'ordre de la légende. */
  items: Category[];
  /** Valeurs qui ne sont pas dans la liste. */
  other: Entry;
  /** Cases vides. */
  empty: Entry;
};

export type Sorting = {
  /** Faux : le champ n'existe plus. */
  found: boolean;
  /** Valeurs différentes rangées dans « Autres ». */
  others: number;
  /** Des entités n'ont pas de valeur. */
  empty: boolean;
};

/** Rang d'une catégorie, ou une des deux lignes toujours à la fin. */
export type Part = number | 'other' | 'empty';

export type Line = {
  /** Ne change pas quand l'ordre change. */
  key: string;
  part: Part;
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

/** Les catégories que la couche montre, si elle est représentée ainsi et que son champ existe. */
export function shownCategories({ look, categories, sorting }: Layer): Categories | null {
  return look === 'categories' && sorting?.found !== false ? categories : null;
}

/** Lignes de la légende. « Autres » et « Sans valeur » n'y sont que s'il y en a. */
export function linesFor({ items, other, empty }: Categories, sorting: Sorting | null): Line[] {
  const lines: Line[] = items.map((entry, part) => ({
    key: JSON.stringify(entry.value),
    part,
    entry,
    usual: formatValue(entry.value),
  }));
  if (sorting?.others) {
    lines.push({ key: 'other', part: 'other', entry: other, usual: m.category_other() });
  }
  if (sorting?.empty) {
    lines.push({ key: 'empty', part: 'empty', entry: empty, usual: m.category_empty() });
  }
  return lines;
}

/** Les mêmes catégories, une ligne changée. */
export function withEntry(categories: Categories, part: Part, change: Partial<Entry>): Categories {
  if (typeof part === 'string') {
    return { ...categories, [part]: { ...categories[part], ...change } };
  }
  const items = categories.items.map((item, i) => (i === part ? { ...item, ...change } : item));
  return { ...categories, items };
}

/** Les mêmes catégories, l'une à une autre place. */
export function moved(categories: Categories, from: number, to: number): Categories {
  const items = [...categories.items];
  items.splice(to, 0, ...items.splice(from, 1));
  return { ...categories, items };
}

export function setLook(id: number, look: Look) {
  void invoke('set_look', { id, look });
}

export function readFields(id: number): Promise<{ name: string; numeric: boolean }[]> {
  return invoke('layer_fields', { id });
}

/** Sur le même champ, reprend les valeurs les plus fréquentes parmi les entités filtrées. */
export function sortBy(id: number, field: string): Promise<void> {
  return invoke('sort_by', { id, field });
}

export function setCategories(id: number, categories: Categories) {
  void invoke('set_categories', { id, categories });
}

export function setPalette(id: number, palette: string, reversed: boolean) {
  void invoke('set_palette', { id, palette, reversed });
}

/** Valeurs d'« Autres », les plus fréquentes d'abord. Voir `readColumn`. */
export function readOthers(layer: number, search: string, skip = 0): Promise<ColumnSummary> {
  return invoke('other_values', { layer, search, skip });
}

/** Sort une valeur d'« Autres ». */
export function addCategory(id: number, value: Value) {
  void invoke('add_category', { id, value });
}
