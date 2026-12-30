// Tableaux dont les lignes deviennent des points de la carte, d'après deux de leurs colonnes.
import { invoke } from '@tauri-apps/api/core';
import type { CrsInfo } from './crs';

/** Colonnes : est et nord, ou longitude et latitude. Mêmes champs que `Points`, dans
    crates/gisele-io/src/points.rs. */
export type Points = { x: string; y: string };

/** Mêmes champs que `Choices`, dans src-tauri/src/points.rs. */
export type PointColumns = {
  columns: string[];
  /** Celles de la couche ou, pour un tableau, les plus probables. */
  points: Points | null;
};

/** Mêmes champs que `Trial`, au même endroit. Ce sont des nombres de lignes. */
export type PointTrial = {
  count: number;
  placed: number;
  /** Il y manque une coordonnée. */
  empty: number;
  /** Une coordonnée n'y est pas un nombre : ces lignes, et des exemples de ces valeurs. */
  odd: number;
  examples: string[];
  suggested: CrsInfo[];
  /** Aucun ne va, sauf en échangeant les deux colonnes. */
  swapped: boolean;
};

export function pointColumns(id: number): Promise<PointColumns> {
  return invoke('point_columns', { id });
}

export function tryPoints(id: number, points: Points): Promise<PointTrial> {
  return invoke('try_points', { id, points });
}

/** `points` : `null` en refait un tableau. `code` : système de coordonnées. */
export function setPoints(id: number, points: Points | null, code: number) {
  void invoke('set_points', { id, points, code });
}
