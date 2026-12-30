// Choroplèthe d'une couche : une couleur d'après un nombre, en classes ou en dégradé. Rust place les
// limites et range les entités.
import { invoke } from '@tauri-apps/api/core';
import source from '../../design/palettes.json';
import { fromHex, type Rgb } from './color';
import type { Entry, LegendStyle, Line } from './legend';
import { m } from './paraglide/messages.js';
import { getLocale } from './paraglide/runtime.js';

/** Par quoi diviser un nombre : la surface de l'entité, en km², ou un autre champ. */
export type Divisor = 'area' | { field: string };
export type Measure = { field: string; divisor?: Divisor };

/** Mêmes noms que `Method`, dans src-tauri/src/choropleth.rs. */
export type Method = 'continuous' | 'jenks' | 'quantiles' | 'equal' | 'deviation' | 'manual';
/** `half` : pour la moyenne et l'écart-type, un demi-écart-type par classe. */
export type Plan = { method: Method; classes: number; half?: boolean };

/** Couleurs d'un nombre. Mêmes champs que `ShadesBrief`, dans src-tauri/src/choropleth.rs. */
export type Shades = LegendStyle &
  Plan & {
    /** Les bouts du dégradé ont été choisis. Sinon, ce sont les valeurs extrêmes. */
    byHand: boolean;
    /** Entre les classes. Pour un dégradé : ses bouts, et son milieu si la palette a deux teintes. */
    limits: number[];
    /** Aspect de chaque classe. Vide pour un dégradé. */
    items: Entry[];
  };

export type Choropleth = Shades & Measure;

/** Mêmes champs que `GradingBrief`, dans src-tauri/src/choropleth.rs. */
export type Grading = {
  /** Faux : le champ n'existe plus. */
  found: boolean;
  /** Des entités n'ont pas de valeur. */
  empty: boolean;
  /** Valeurs extrêmes. `null` : aucune entité n'a de valeur. */
  range: [number, number] | null;
  mean: number | null;
  /** Nombre d'entités par barre, du minimum au maximum. */
  histogram: number[] | null;
};

export type Ramp = { id: string; name: string; diverging: boolean; colors: Rgb[] };

const NAMES: Record<string, () => string> = {
  ocre: m.palette_ocre,
  racine: m.palette_racine,
  sauge: m.palette_sauge,
  marne: m.palette_marne,
  braise: m.palette_braise,
  lagune: m.palette_lagune,
  'terre-et-ardoise': m.palette_terre_ardoise,
  'grenat-et-lagon': m.palette_grenat_lagon,
};

const COLORS = source.ramps.map(({ id, diverging, colors }) => ({
  id,
  diverging,
  colors: colors.map(fromHex).filter((color) => color !== null),
}));

export function ramps(): Ramp[] {
  return COLORS.map((ramp) => ({ ...ramp, name: NAMES[ramp.id]?.() ?? ramp.id }));
}

/** Dégradé d'une choroplèthe, du bas vers le haut. */
export function ends({ palette, reversed }: Pick<LegendStyle, 'palette' | 'reversed'>): Rgb[] {
  const { colors } = COLORS.find(({ id }) => id === palette) ?? COLORS[0];
  return reversed ? colors.toReversed() : colors;
}

export function methods(): { method: Method; text: string }[] {
  return [
    { method: 'continuous', text: m.method_continuous() },
    { method: 'jenks', text: m.method_jenks() },
    { method: 'quantiles', text: m.method_quantiles() },
    { method: 'equal', text: m.method_equal() },
    { method: 'deviation', text: m.method_deviation() },
    { method: 'manual', text: m.method_manual() },
  ];
}

/** Ce que l'on représente, en quelques mots : « population / km² ». */
export function measureName({ field, divisor }: Measure): string {
  if (!divisor) return field;
  return `${field} / ${divisor === 'area' ? 'km²' : divisor.field}`;
}

/** Limites des classes et valeurs extrêmes, dans l'ordre. */
export function bounds({ limits, method }: Shades, { range }: Grading): number[] {
  if (!range) return [];
  return method === 'continuous' ? limits : [range[0], ...limits, range[1]];
}

/** Écrit des nombres avec juste assez de décimales pour les distinguer, les mêmes pour tous. */
export function writer(values: number[]): (value: number) => string {
  const sorted = values.toSorted((a, b) => a - b);
  const gaps = sorted
    .slice(1)
    .map((value, i) => value - sorted[i])
    .filter((gap) => gap > 0)
    .toSorted((a, b) => a - b);
  // L'arrondi reste petit devant l'écart ordinaire, et ne confond pas les plus proches.
  const fine = Math.ceil(1.4 - Math.log10(gaps[gaps.length >> 1] ?? 0.1));
  const apart = Math.ceil(-Math.log10(gaps[0] ?? 1));
  const most = Math.min(15, Math.max(0, fine, apart));
  // Des nombres ronds se passent de décimales.
  const needed = values.map((value) => {
    const [, decimals = ''] = value.toFixed(most).split('.');
    return decimals.replace(/0+$/, '').length;
  });
  const digits = Math.max(0, ...needed);
  const format = new Intl.NumberFormat(getLocale(), {
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
  });
  return (value) => format.format(value).replace(/^-/, '−');
}

/** Ce que contient chaque classe : « 12 à 34 ». Aucune, si aucune entité n'a de valeur. */
export function rangeTexts(limits: number[], range: Grading['range']): string[] {
  if (!range) return [];
  const all = [range[0], ...limits, range[1]];
  const write = writer(all);
  return all.slice(1).map((to, rank) => {
    const from = all[rank];
    const [low, high] = [write(from), write(to)];
    if (from === to) return low;
    // Une limite écrite peut dépasser toutes les valeurs.
    if (from > to) return rank === limits.length ? `> ${low}` : `≤ ${high}`;
    return m.class_range({ from: low, to: high });
  });
}

/** Une ligne par classe. Aucune pour un dégradé, ou si aucune entité n'a de valeur. */
export function classLines({ items, limits }: Shades, { range }: Grading): Line[] {
  if (!range || !items.length) return [];
  const texts = rangeTexts(limits, range);
  return items.map((entry, rank) => ({ rank, entry, usual: texts[rank] }));
}

/** Bouts du dégradé, et son milieu, tels que la légende les écrit. */
export function endTexts({ limits }: Shades, { range }: Grading): string[] {
  if (!range) return [];
  const write = writer(limits);
  return limits.map((limit, i) => {
    if (i === 0 && range[0] < limit) return `≤ ${write(limit)}`;
    if (i > 0 && i === limits.length - 1 && range[1] > limit) return `≥ ${write(limit)}`;
    return write(limit);
  });
}

const css = (color: Rgb) => `rgb(${color.join(' ')})`;

/** Endroit d'une valeur entre le minimum et le maximum, en CSS. */
const placer =
  ([min, max]: [number, number]) =>
  (value: number) =>
    `${((value - min) / (max - min || 1)) * 100}%`;

/** Couleurs des classes du minimum au maximum, en CSS. */
export function steps(colors: Rgb[], limits: number[], range: [number, number]): string {
  const edges = [range[0], ...limits, range[1]].map(placer(range));
  const bands = colors.map((color, i) => `${css(color)} ${edges[i]} ${edges[i + 1]}`);
  return `linear-gradient(to right, ${bands.join(', ')}, transparent 0)`;
}

/** Couleurs de la carte du minimum au maximum, en CSS. `limits` : celles que l'on déplace. */
export function scale(shades: Shades, limits: number[], range: [number, number]): string {
  if (shades.method !== 'continuous') {
    const colors = shades.items.map(({ color }) => color);
    return steps(colors, limits, range);
  }
  const at = placer(range);
  const colors = ends(shades);
  const [low, high] = [limits[0], limits[limits.length - 1]];
  const middle = limits.length === 3 ? limits[1] : (low + high) / 2;
  const stops = colors.map((color, i) => {
    const place = (2 * i) / (colors.length - 1);
    const value = place < 1 ? low + place * (middle - low) : middle + (place - 1) * (high - middle);
    return `${css(color)} ${at(value)}`;
  });
  return `linear-gradient(to right, ${stops.join(', ')})`;
}

export function gradeBy(id: number, measure: Measure): Promise<void> {
  return invoke('grade_by', { id, measure });
}

/** Ce qui a de telles couleurs : une choroplèthe, ou des hexagones. */
export type Shaded = 'choropleth' | 'h3';

export function setClasses(id: number, look: Shaded, plan: Plan): Promise<void> {
  return invoke('set_classes', { id, look, plan });
}

export function setLimits(id: number, look: Shaded, limits: number[]): Promise<void> {
  return invoke('set_limits', { id, look, limits });
}

/** Fait une chose à la fois, et saute les demandes déjà dépassées : un curseur en envoie plus que
 *  Rust n'en calcule, et la dernière doit finir la dernière. */
export function inTurn<T>(run: (value: T) => Promise<unknown>): (value: T) => Promise<void> {
  let next: { value: T } | null = null;
  let busy = false;
  return async (value) => {
    next = { value };
    if (busy) return;
    busy = true;
    try {
      while (next) {
        const { value } = next as { value: T };
        next = null;
        await run(value);
      }
    } finally {
      busy = false;
    }
  };
}
