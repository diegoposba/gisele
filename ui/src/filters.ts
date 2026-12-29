// Filtres d'une couche. Rust choisit les entités, puis refait la table et la carte.
import { invoke } from '@tauri-apps/api/core';
import type { Value } from './feature.svelte';

/** Mêmes champs que `Rule`, dans crates/gisele-io/src/filter.rs. */
export type ValuesRule = { kind: 'values'; values: Value[]; exclude: boolean };
export type RangeRule = { kind: 'range'; min: number | null; max: number | null; empty: boolean };
export type Rule = ValuesRule | RangeRule;
export type Filter = Rule & { column: string };

/** Mêmes champs que `ColumnSummary`, dans crates/gisele-io/src/column.rs. */
export type ColumnSummary = {
  numeric: boolean;
  /** Entités dont la case est vide. */
  empty: number;
  range: [number, number] | null;
  values: { value: Value; count: number }[];
  /** D'autres valeurs viennent après celles-là. */
  more: boolean;
};

/** Une condition qui garde tout, ou rien, retire le filtre. */
export function setFilter(id: number, column: string, rule: Rule | null) {
  void invoke('set_filter', { id, column, rule });
}

/** Retire aussi la requête. */
export function clearFilters(id: number) {
  void invoke('clear_filters', { id });
}

/** `search` : ce que les valeurs doivent contenir. `skip` : nombre de valeurs déjà lues. `whole` :
    toutes les valeurs du fichier, sans tenir compte des filtres ni de la requête. */
export function readColumn(
  layer: number,
  column: string,
  search: string,
  skip = 0,
  whole = false,
): Promise<ColumnSummary> {
  return invoke('column_summary', { layer, column, search, skip, whole });
}
