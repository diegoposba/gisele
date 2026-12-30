// Heatmap d'une couche de points : une tache par point, qui s'ajoutent. Rust compte la densité.
import { invoke } from '@tauri-apps/api/core';
import source from '../../design/palettes.json';
import { ramps } from './choropleth';
import { fromHex, type Rgb } from './color';
import type { LegendStyle } from './legend';
import { m } from './paraglide/messages.js';
import type { RenderStats } from './stats';

/** Mêmes champs que `Spreading`, dans src-tauri/src/heat.rs. */
export type Spreading = {
  /** Rayon d'une tache : en mètres, ou en pixels. */
  radius: number;
  metric: boolean;
  /** À 1, seul l'endroit le plus dense prend la dernière couleur. */
  intensity: number;
  /** Les points restent visibles, par-dessus. */
  dots: boolean;
};

/** Mêmes champs que `Brief`, dans src-tauri/src/heat.rs. */
export type Heatmap = LegendStyle & {
  /** Ce que compte chaque point. `null` : un. */
  field: string | null;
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

/** Ce rayon dans l'autre unité, là où se trouve la carte : rien ne bouge à l'écran. */
export async function otherUnit({ radius, metric }: Spreading): Promise<Partial<Spreading>> {
  const { metersPerPixel } = await invoke<RenderStats>('render_stats');
  const [[min, max], value] = metric
    ? [PIXELS, Math.round(radius / metersPerPixel)]
    : [METERS, Number((radius * metersPerPixel).toPrecision(2))];
  return { radius: Math.min(max, Math.max(min, value)), metric: !metric };
}

export function setHeatField(id: number, field: string | null) {
  void invoke('set_heat_field', { id, field });
}

export function setSpreading(id: number, spreading: Spreading) {
  void invoke('set_spreading', { id, spreading });
}
