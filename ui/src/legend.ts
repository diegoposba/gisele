// Légende d'une couche, quelle que soit sa représentation : types proposés, aspect d'une ligne, et ce
// qui se règle pour toutes.
import { invoke } from '@tauri-apps/api/core';
import { axisName, type Bivariate } from './bivariate';
import type { Categories } from './categories';
import { ends, measureName, type Choropleth, type Grading } from './choropleth';
import { shaded, type Rgb } from './color';
import { heatColors, weightName, type Heatmap } from './heatmap';
import { valueName, type Hexagons } from './hexagons';
import type { Layer } from './layers';
import { m } from './paraglide/messages.js';
import { markOf, signsOf, type Size } from './size';

/** Types de représentation. Mêmes noms que `Look`, dans src-tauri/src/legend.rs. */
export type Look =
  | 'simple'
  | 'categories'
  | 'choropleth'
  | 'bivariate'
  | 'size'
  | 'heatmap'
  /** Entités regroupées par hexagone. */
  | 'h3';

/** Réglages d'un type de représentation, sauf `simple`. */
export type AnyLegend = Categories | Choropleth | Bivariate | Size | Heatmap | Hexagons;

/** Aspect d'une ligne. `name` : écrit à la main. `outline` : absent s'il suit la couleur. `hatched` :
 *  des hachures, de la couleur du contour, sur l'intérieur des polygones. `marked` : la
 *  marque d'un nombre négatif. Rust ne connaît pas cette dernière. */
export type Entry = {
  name?: string | null;
  color: Rgb;
  outline?: Rgb | null;
  hidden?: boolean;
  hatched?: boolean;
  marked?: boolean;
};

/** Mêmes champs que `Legend`, dans src-tauri/src/legend.rs. */
export type LegendStyle = {
  /** `null` : le nom du champ. */
  title: string | null;
  palette: string;
  reversed: boolean;
  /** Entités sans valeur. */
  empty: Entry;
  /** Le même contour, `outline`, pour toutes les entités. */
  sameOutline: boolean;
  outline: Rgb;
};

/** Une ligne de la légende. */
export type Line = {
  /** Celui d'une valeur ou d'une classe. `null` : « Sans valeur », toujours à la fin. */
  rank: number | null;
  entry: Entry;
  /** Son nom, tant que l'utilisateur n'en écrit pas un autre. */
  usual: string;
};

/** Types de représentation d'une couche. */
export function looksFor(kind: Layer['kind']): { text: string; look: Look }[] {
  const flat = kind === 'polygons' || kind === 'mixed';
  // Ni une densité ni des hexagones ne comptent des lignes.
  const counted = flat || kind === 'points';
  return [
    { text: m.look_simple(), look: 'simple' },
    { text: m.look_categories(), look: 'categories' },
    { text: m.look_choropleth(), look: 'choropleth' },
    ...(flat ? [{ text: m.look_bivariate(), look: 'bivariate' as const }] : []),
    { text: m.look_size(), look: 'size' },
    ...(counted ? [{ text: m.look_heatmap(), look: 'heatmap' as const }] : []),
    ...(counted ? [{ text: m.look_h3(), look: 'h3' as const }] : []),
  ];
}

/** Réglages d'un type, le sien au départ. `null` : la couche n'a qu'un aspect, ou son champ reste à
 *  choisir. */
export function legendOf(layer: Layer, look = layer.look): AnyLegend | null {
  return look === 'simple' ? null : layer[look];
}

/** Ce que Rust a trouvé en rangeant les entités. `null` : il les range encore. */
function foundIn(layer: Layer, look: Look) {
  const { sorting, grading, crossing, sizing, weighing, locating, gathered } = layer;
  if (look === 'h3') return locating?.found === false ? locating : gathered;
  if (look === 'categories') return sorting;
  if (look === 'choropleth') return grading;
  if (look === 'bivariate') return crossing;
  if (look === 'size') return sizing;
  return look === 'heatmap' ? weighing : null;
}

/** Répartition des nombres qui donnent les couleurs d'une choroplèthe, ou d'hexagones. */
export function gradingOf({ grading, gathered }: Layer, look: Look): Grading | null {
  return look === 'h3' ? gathered : grading;
}

/** Légende que la couche montre. `null` aussi si son champ n'existe plus. */
export function shownLegend(layer: Layer, look = layer.look): AnyLegend | null {
  return foundIn(layer, look)?.found === false ? null : legendOf(layer, look);
}

/** Type dont ses tailles prennent les couleurs. `simple` : elles ont les leurs, ou le champ manque. */
export function sizeColors(layer: Layer): Look {
  const look = (layer.look === 'size' && layer.size?.color) || 'simple';
  return shownLegend(layer, look) ? look : 'simple';
}

/** Ce qui se dessine sur la carte, et la légende dont viennent les contours : ceux d'une taille ne
 *  suivent pas ses couleurs. */
export function drawnAs(layer: Layer, legend: LegendStyle) {
  const { look, kind, size } = layer;
  return look === 'size' && size
    ? { kind: markOf(kind), outlines: size }
    : { kind: look === 'h3' ? ('polygons' as const) : kind, outlines: legend };
}

/** Son titre, tant que l'utilisateur n'en écrit pas un autre. */
export function usualTitle(legend: AnyLegend, layer: Layer): string {
  if ('grid' in legend) return valueName(layer);
  if ('axes' in legend) return legend.axes.map(axisName).join(' × ');
  if ('spreading' in legend) return weightName(legend.weight) ?? m.heatmap_title();
  return 'first' in legend ? legend.field : measureName(legend);
}

/** La ligne « Sans valeur ». Aucune si toutes les entités en ont une. */
export function emptyLine(layer: Layer, look = layer.look): Line | null {
  const legend = legendOf(layer, look);
  const found = foundIn(layer, look);
  // Une densité ne montre pas ce qui ne compte pas.
  if (!legend || !found || !('empty' in found) || !found.empty) return null;
  return { rank: null, entry: legend.empty, usual: m.category_empty() };
}

/** Contour d'une ligne sur la carte. Mêmes règles que `Legend::tint`, dans Rust. */
export function outlineOf(entry: Entry, { sameOutline, outline }: LegendStyle): Rgb {
  return sameOutline ? outline : (entry.outline ?? shaded(entry.color));
}

/** Ce que l'on voit de la couche, en CSS : sa couleur, ou celles de sa légende. */
export function paintOf(layer: Layer): string {
  const colors = sizeColors(layer);
  const legend = shownLegend(layer, colors === 'simple' ? layer.look : colors);
  // Un disque se partage mieux en parts qu'en bandes.
  const shape = layer.kind === 'points' ? 'conic-gradient(' : 'linear-gradient(';
  const css = (color: Rgb) => `rgb(${color.join(' ')})`;
  const gradient = (all: Rgb[]) => `${shape}${all.map(css).join(', ')})`;
  if (legend && 'spreading' in legend) return gradient(heatColors(legend));
  if (legend && 'limits' in legend && legend.method === 'continuous') return gradient(ends(legend));
  const entries =
    legend && 'scale' in legend
      ? signsOf(layer.sizing).map((rank) => legend.items[rank])
      : ((legend && ('items' in legend ? legend.items : legend.first)) ?? []);
  const shown = entries.filter(({ hidden }) => !hidden);
  if (!shown.length) return css(layer.style.color);
  const bands = shown.map(({ color }, i) => {
    const [from, to] = [i, i + 1].map((rank) => `${(100 * rank) / shown.length}%`);
    return `${css(color)} ${from} ${to}`;
  });
  return `${shape}${bands.join(', ')})`;
}

export function setLook(id: number, look: Look) {
  void invoke('set_look', { id, look });
}

export function readFields(id: number): Promise<{ name: string; numeric: boolean }[]> {
  return invoke('layer_fields', { id });
}

// `look` : la légende à changer. Une taille en a une seconde, celle de ses couleurs.

export function setEntry(
  id: number,
  look: Look,
  rank: number | null,
  { name, color, outline, hidden = false, hatched = false }: Entry,
) {
  const entry = { name, color, outline, hidden, hatched };
  void invoke('set_entry', { id, look, rank, entry });
}

export function setLegendTitle(id: number, look: Look, title: string | null) {
  void invoke('set_legend_title', { id, look, title });
}

export function setPalette(id: number, look: Look, palette: string, reversed: boolean) {
  void invoke('set_palette', { id, look, palette, reversed });
}

export function setLegendOutline(id: number, look: Look, same: boolean, color: Rgb) {
  void invoke('set_legend_outline', { id, look, same, color });
}
