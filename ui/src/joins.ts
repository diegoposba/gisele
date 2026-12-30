// Tableaux reliés à des couches : leurs colonnes s'ajoutent à la table, aux filtres et à la fiche.
import { invoke } from '@tauri-apps/api/core';
import type { Value } from './feature.svelte';

/** Mêmes champs que `Junction`, dans src-tauri/src/joins.rs. */
export type Junction = {
  /** Colonne de la couche, et colonne du tableau qui lui correspond. */
  field: string;
  key: string;
  /** Colonnes à ajouter. `null` : toutes, sauf `key`. */
  columns: string[] | null;
};

/** Mêmes champs que `Join`, au même endroit. `table` : identifiant du tableau. */
export type Join = Junction & { table: number };

type Column = { name: string; numeric: boolean };

/** Mêmes champs que `Fields`, au même endroit. */
export type JoinFields = {
  /** De la couche, puis du tableau. */
  fields: Column[];
  keys: Column[];
  /** Les deux qui se correspondent sans doute. */
  likely: [string, string] | null;
};

/** Mêmes champs que `Trial`, au même endroit. Ce sont des nombres d'entités, sauf `absent`. */
export type Trial = {
  count: number;
  linked: number;
  /** Leur champ est vide. */
  empty: number;
  /** Elles ont plusieurs lignes : la première est gardée. */
  repeated: number;
  /** Valeurs qui ne sont pas dans le tableau : leur nombre, et les premières. */
  absent: number;
  alone: Exclude<Value, null>[];
};

export function joinFields(id: number, table: number): Promise<JoinFields> {
  return invoke('join_fields', { id, table });
}

export function tryJoin(id: number, table: number, field: string, key: string): Promise<Trial> {
  return invoke('try_join', { id, table, field, key });
}

/** `how` : `null` délie le tableau. */
export function setJoin(id: number, table: number, how: Junction | null) {
  void invoke('set_join', { id, table, how });
}
