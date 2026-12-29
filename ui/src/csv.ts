// Lecture d'un tableau CSV : ce que Gisèle a reconnu, et ce que l'utilisateur corrige.
import { invoke } from '@tauri-apps/api/core';
import type { Value } from './feature.svelte';
import type { Points } from './points';

/** Mêmes valeurs que dans crates/gisele-io : `csv.rs` et `encoding.rs`. */
export type Separator = 'semicolon' | 'comma' | 'tab' | 'pipe';
export type Encoding = 'utf8' | 'windows' | 'dos';
/** Texte, nombre à point décimal ou nombre à virgule. */
export type Kind = 'text' | 'point' | 'comma';

/** Ce qui est corrigé. Le reste est reconnu à chaque lecture. */
export type CsvSettings = {
  separator?: Separator;
  encoding?: Encoding;
  /** Par nom de colonne. */
  kinds?: Record<string, Kind>;
  /** Se choisit ailleurs : voir points.ts. */
  points?: Points;
};

/** Mêmes champs que `Preview`, dans src-tauri/src/csv.rs. */
export type Preview = {
  settings: CsvSettings;
  separator: Separator;
  encoding: Encoding;
  columns: { name: string; kind: Kind }[];
  /** Premières lignes. */
  rows: Value[][];
};

/** Début du tableau, lu avec ces réglages. `null` : les siens. */
export function previewCsv(id: number, settings: CsvSettings | null): Promise<Preview> {
  return invoke('csv_preview', { id, settings });
}

export function setCsv(id: number, settings: CsvSettings) {
  void invoke('set_csv', { id, settings });
}
