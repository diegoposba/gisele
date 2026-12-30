// Heatmap d'une couche : une tache par point, ou au centre de chaque polygone. Elles s'ajoutent, et
// Rust compte la densité.
import { invoke } from '@tauri-apps/api/core';
import source from '../../design/palettes.json';
import { ramps } from './choropleth';
import { fromHex, type Rgb } from './color';
import type { Layer } from './layers';
import { readFields, type LegendStyle } from './legend';
import type { Group } from './menus';
import { m } from './paraglide/messages.js';
import type { RenderStats } from './stats';

/** Mêmes champs que `Spreading`, dans src-tauri/src/heat.rs. */
export type Spreading = {
  /** Rayon d'une tache : en mètres, ou en pixels. */
  radius: number;
  metric: boolean;
  /** À 1, seul l'endroit le plus dense prend la dernière couleur. */
  intensity: number;
  /** Les entités restent visibles, par-dessus. */
  shown: boolean;
};

/** Ce que compte une entité : sa surface, ou un champ. `null` : un. */
export type Weight = 'area' | { field: string };

/** Mêmes champs que `Brief`, dans src-tauri/src/heat.rs. */
export type Heatmap = LegendStyle & {
  weight: Weight | null;
  spreading: Spreading;
};

/** Mêmes champs que `Weighing`, dans src-tauri/src/heat.rs. `found` est faux si le champ n'existe
 *  plus. */
export type Weighing = { found: boolean };

/** Bornes des réglages. Les mêmes que dans src-tauri/src/heat.rs. */
export const PIXELS = [3, 150];
export const METERS = [1, 1_000_000];
export const INTENSITY = [1, 20];

export type HeatPalette = { id: string; name: string; colors: Rgb[] };

const NAMES: Record<string, () => string> = {
  spectre: m.palette_spectre,
  crepuscule: m.palette_crepuscule,
};

/** Ses palettes, puis celles d'une choroplèthe qui n'ont qu'une teinte. */
export function heatPalettes(): { own: HeatPalette[]; shared: HeatPalette[] } {
  const own = source.heats.map(({ id, colors }) => ({
    id,
    name: NAMES[id]?.() ?? id,
    colors: colors.map(fromHex).filter((color) => color !== null),
  }));
  return { own, shared: ramps().filter(({ diverging }) => !diverging) };
}

/** Dégradé d'une heatmap, du moins dense au plus dense. */
export function heatColors({ palette, reversed }: Pick<LegendStyle, 'palette' | 'reversed'>) {
  const { own, shared } = heatPalettes();
  const { colors } = [...own, ...shared].find(({ id }) => id === palette) ?? own[0];
  return reversed ? colors.toReversed() : colors;
}

/** Ce que contient une couche : à compter, et à montrer par-dessus. */
export function wordsFor(kind: Layer['kind']): { all: string; show: string } {
  if (kind === 'points') return { all: m.heatmap_points(), show: m.heatmap_dots() };
  if (kind === 'polygons') return { all: m.heatmap_polygons(), show: m.size_ground() };
  return { all: m.heatmap_features(), show: m.heatmap_show() };
}

/** Choix de ce que compte une entité : elle-même, sa surface, ou un champ. */
export async function weightChoices(
  { id, kind }: Layer,
  chosen: Weight | null,
  run: (weight: Weight | null) => void,
): Promise<Group[]> {
  const fields = (await readFields(id)).filter(({ numeric }) => numeric);
  const known = typeof chosen === 'object' ? chosen?.field : null;
  const item = (text: string, next: Weight | null, checked: boolean) => ({
    text,
    checked,
    run: () => run(next),
  });
  const area = item(m.heatmap_area(), 'area', chosen === 'area');
  return [
    { items: [item(wordsFor(kind).all, null, !chosen), ...(kind === 'points' ? [] : [area])] },
    { items: fields.map(({ name }) => item(name, { field: name }, name === known)) },
  ].filter(({ items }) => items.length > 0);
}

/** Ce que l'on compte, en un mot. `null` : les entités. */
export function weightName(weight: Weight | null): string | null {
  return weight === 'area' ? m.heatmap_area() : (weight?.field ?? null);
}

/** Ce rayon dans l'autre unité, là où se trouve la carte : rien ne bouge à l'écran. */
export async function otherUnit({ radius, metric }: Spreading): Promise<Partial<Spreading>> {
  const { metersPerPixel } = await invoke<RenderStats>('render_stats');
  const [[min, max], value] = metric
    ? [PIXELS, Math.round(radius / metersPerPixel)]
    : [METERS, Number((radius * metersPerPixel).toPrecision(2))];
  return { radius: Math.min(max, Math.max(min, value)), metric: !metric };
}

export function setHeatWeight(id: number, weight: Weight | null) {
  void invoke('set_heat_weight', { id, weight });
}

export function setSpreading(id: number, spreading: Spreading) {
  void invoke('set_spreading', { id, spreading });
}
