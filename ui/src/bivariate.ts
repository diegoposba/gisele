// Choroplèthe bivariée : une couleur d'après deux nombres. Rust place les limites et range les
// entités dans les cases où leurs classes se croisent.
import { invoke } from '@tauri-apps/api/core';
import source from '../../design/palettes.json';
import {
  measureName,
  methods,
  rangeTexts,
  steps,
  type Grading,
  type Measure,
  type Method,
} from './choropleth';
import { fromHex, type Rgb } from './color';
import type { Entry, LegendStyle } from './legend';
import { m } from './paraglide/messages.js';

/** Façon de classer un des deux nombres. Mêmes champs que `Manner`, dans
 *  src-tauri/src/bivariate.rs. `half` : à un demi-écart-type de la moyenne, au lieu d'un.
 *  `reversed` : ses valeurs fortes ont les couleurs claires. */
export type Manner = { method: Method; half?: boolean; reversed?: boolean };

/** Un des deux nombres. */
export type Axis = Measure &
  Manner & {
    /** Entre ses classes. */
    limits: number[];
    /** `null` : le nom du champ. */
    title: string | null;
  };

/** Mêmes champs que `Brief`, dans src-tauri/src/bivariate.rs. */
export type Bivariate = LegendStyle & {
  axes: [Axis, Axis];
  /** Classes demandées pour chacun : la grille est carrée, sauf si trop de valeurs sont égales. */
  side: number;
  /** Aspect de chaque case, du faible au fort : le premier nombre d'une case à la suivante, le second
   *  d'une rangée à la suivante. */
  items: Entry[];
};

/** Mêmes champs que `Crossing`, dans src-tauri/src/bivariate.rs. */
export type Crossing = {
  /** Faux : un des champs n'existe plus. */
  found: boolean;
  /** Des entités n'ont pas les deux nombres. */
  empty: boolean;
  axes: [Spread, Spread] | null;
  /** Nombre d'entités par case. */
  counts: number[];
};
type Spread = { range: Grading['range']; histogram: number[] };

export type Grid = { id: string; name: string; colors: Rgb[] };

/** Couleurs sur un côté d'une palette. */
const MOST = 3;
export const SIDES = [3, 2];

const NAMES: Record<string, () => string> = {
  'ocre-et-ardoise': m.palette_ocre_ardoise,
  'or-et-marine': m.palette_or_marine,
  'corail-et-bleu': m.palette_corail_bleu,
  'brique-et-lagon': m.palette_brique_lagon,
  'grenat-et-sapin': m.palette_grenat_sapin,
};

const COLORS = source.grids.map(({ id, colors }) => ({
  id,
  colors: colors.map(fromHex).filter((color) => color !== null),
}));

export function grids(): Grid[] {
  return COLORS.map((grid) => ({ ...grid, name: NAMES[grid.id]?.() ?? grid.id }));
}

/** Méthodes qui font des classes. */
export function classMethods() {
  return methods().filter(({ method }) => method !== 'continuous');
}

/** Nombre de classes de chacun. */
export function shapeOf({ axes }: Pick<Bivariate, 'axes'>): [number, number] {
  return [axes[0].limits.length + 1, axes[1].limits.length + 1];
}

/** Place des classes d'un nombre dans la palette. Même règle que `Axis::place`, dans Rust. */
function places({ limits, reversed }: Axis): number[] {
  const last = MOST - 1;
  return [0, ...limits].map((_, rank) => {
    const place = limits.length ? Math.floor((rank * last) / limits.length) : last >> 1;
    return reversed ? last - place : place;
  });
}

/** Couleurs d'une palette, telles que la carte s'en sert : une par case. */
export function cellColors({ axes }: Pick<Bivariate, 'axes'>, { colors }: Grid): Rgb[] {
  const [across, up] = axes.map(places);
  return up.flatMap((row) => across.map((column) => colors[row * MOST + column]));
}

/** Couleurs d'un seul nombre, quand l'autre est faible. */
export function axisScale(
  { axes }: Bivariate,
  rank: number,
  { colors }: Grid,
  limits: number[],
  range: [number, number],
): string {
  const color = (place: number) => colors[rank === 0 ? place : place * MOST];
  return steps(places(axes[rank]).map(color), limits, range);
}

/** Nom d'un des deux nombres dans la légende. */
export function axisName(axis: Axis): string {
  return axis.title ?? measureName(axis);
}

/** Vrai si des entités ont les deux nombres : sinon, les cases ne disent rien. */
export function hasCells(crossing: Crossing | null): crossing is Crossing {
  return crossing?.axes?.every(({ range }) => range !== null) ?? false;
}

/** Ce que contient chaque classe de chaque nombre : « 12 à 34 ». */
export function axisTexts({ axes }: Bivariate, crossing: Crossing): string[][] {
  return axes.map(({ limits }, i) => rangeTexts(limits, crossing.axes?.[i].range ?? null));
}

export function crossBy(id: number, measures: Measure[]): Promise<void> {
  return invoke('cross_by', { id, measures });
}

export function setGrid(id: number, side: number, manners: Manner[]): Promise<void> {
  return invoke('set_grid', { id, side, manners });
}

/** `axis` : 0 pour le premier nombre, 1 pour le second. */
export function setAxisLimits(id: number, axis: number, limits: number[]): Promise<void> {
  return invoke('set_axis_limits', { id, axis, limits });
}

export function setAxisTitle(id: number, axis: number, title: string | null) {
  void invoke('set_axis_title', { id, axis, title });
}
