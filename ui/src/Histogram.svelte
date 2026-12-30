<script lang="ts">
  // Répartition des valeurs d'une choroplèthe, aux couleurs de la carte. Ses limites sont posées
  // dessus : on les déplace à la souris, ou avec les flèches du clavier.
  import type { Snippet } from 'svelte';
  import { writer } from './choropleth';
  import { formatFeatures } from './layers';
  import { m } from './paraglide/messages.js';

  type Props = {
    /** Couleurs du minimum au maximum, en CSS. */
    background: string;
    /** Les limites sont les bouts d'un dégradé, et son milieu. */
    gradient?: boolean;
    grading: { range: [number, number]; histogram: number[] };
    /** Celles que l'on déplace, avant que Rust ne les rende. */
    limits: number[];
    onlimits: (limits: number[]) => void;
    /** Ce que compte une barre. */
    count?: (count: number) => string;
    /** Ce qui est écrit dessous, au lieu des valeurs extrêmes. */
    children?: Snippet;
  };
  let {
    background,
    gradient = false,
    grading,
    limits,
    onlimits,
    count = formatFeatures,
    children,
  }: Props = $props();

  /** Distance à laquelle une limite se laisse prendre, en pixels. */
  const REACH = 9;
  /** Les barres les plus petites restent visibles. */
  const LEAST = 0.03;

  const min = $derived(grading.range[0]);
  const max = $derived(grading.range[1]);
  const bins = $derived(grading.histogram);
  const heights = $derived.by(() => {
    const most = Math.max(...bins);
    return bins.map((bar) => (bar ? Math.max(LEAST, bar / most) : 0));
  });
  /** Haut des barres, de gauche à droite. */
  const skyline = $derived(
    heights.flatMap((height, i) => [
      [i, 1 - height],
      [i + 1, 1 - height],
    ]),
  );
  const clip = $derived(
    [[0, 1], ...skyline, [bins.length, 1]]
      .map(([x, y]) => `${(100 * x) / bins.length}% ${100 * y}%`)
      .join(', '),
  );

  let plot = $state<HTMLElement>();
  /** Limite tenue, et son écart avec la souris. */
  let held = $state<{ rank: number; offset: number } | null>(null);
  /** Endroit que la souris survole, de 0 à 1. */
  let over = $state<number | null>(null);
  let focused = $state<number | null>(null);

  const placeOf = (value: number) => Math.min(1, Math.max(0, (value - min) / (max - min)));
  const near = $derived(over === null || held ? null : nearest(over));
  const shown = $derived(held?.rank ?? near ?? (over === null ? focused : null));
  /** Ce que l'on lit au-dessus : la limite, ou les entités d'une barre. */
  const note = $derived.by(() => {
    if (shown !== null && shown < limits.length) {
      return { place: placeOf(limits[shown]), text: writer([min, ...limits, max])(limits[shown]) };
    }
    if (over === null) return null;
    const bin = Math.min(bins.length - 1, Math.floor(over * bins.length));
    const width = (max - min) / bins.length;
    const [from, to] = [min + bin * width, min + (bin + 1) * width];
    const write = writer([from, to]);
    const range = m.class_range({ from: write(from), to: write(to) });
    return { place: over, text: `${range} : ${count(bins[bin])}` };
  });

  function across(event: PointerEvent): number {
    const { left, width } = plot!.getBoundingClientRect();
    return Math.min(1, Math.max(0, (event.clientX - left) / width));
  }

  /** La limite la plus proche, si elle est à portée. */
  function nearest(place: number): number | null {
    const reach = REACH / (plot?.clientWidth || 1);
    const far = limits.map((limit) => Math.abs(placeOf(limit) - place));
    const best = far.indexOf(Math.min(...far));
    return best >= 0 && far[best] <= reach ? best : null;
  }

  /** Déplace une limite sans en croiser une autre, sur une valeur ronde. */
  function move(rank: number, value: number) {
    const power = Math.floor(Math.log10((max - min) / 200));
    const step = 10 ** power;
    const round = power < 0 ? Number(value.toFixed(-power)) : Math.round(value / step) * step;
    const low = rank > 0 ? limits[rank - 1] + step : min;
    const high = rank < limits.length - 1 ? limits[rank + 1] - step : max;
    if (low > high) return;
    const next = limits.with(rank, Math.min(high, Math.max(low, round)));
    if (next[rank] !== limits[rank]) onlimits(next);
  }

  function pointerdown(event: PointerEvent) {
    const rank = event.button === 0 ? nearest(across(event)) : null;
    if (rank === null) return;
    plot!.setPointerCapture(event.pointerId);
    held = { rank, offset: placeOf(limits[rank]) - across(event) };
  }

  function pointermove(event: PointerEvent) {
    over = across(event);
    if (held) move(held.rank, min + (over + held.offset) * (max - min));
  }

  function keydown(event: KeyboardEvent, rank: number) {
    const way = { ArrowLeft: -1, ArrowDown: -1, ArrowRight: 1, ArrowUp: 1 }[event.key];
    if (!way) return;
    event.preventDefault();
    move(rank, limits[rank] + (way * (max - min)) / (event.shiftKey ? 20 : 100));
  }

  function nameOf(rank: number): string {
    if (!gradient) return m.histogram_limit({ rank: rank + 1 });
    if (rank === 0) return m.gradient_low();
    return rank === limits.length - 1 ? m.gradient_high() : m.gradient_middle();
  }
</script>

<!-- Au clavier, chaque limite se règle à part. -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  bind:this={plot}
  class={['plot', { held: held || near !== null }]}
  onpointerdown={pointerdown}
  onpointermove={pointermove}
  onpointerup={() => (held = null)}
  onpointercancel={() => (held = null)}
  onpointerleave={() => (over = null)}
>
  <div
    class="bars"
    role="img"
    aria-label={m.histogram()}
    style:clip-path="polygon({clip})"
    style:background
  ></div>
  <svg viewBox="0 0 {bins.length} 1" preserveAspectRatio="none" aria-hidden="true">
    <path d="M0 1 {skyline.map(([x, y]) => `L${x} ${y}`).join(' ')} L{bins.length} 1" />
  </svg>
  {#each limits as limit, rank (rank)}
    <span
      class={['limit', { shown: rank === shown }]}
      role="slider"
      tabindex="0"
      aria-label={nameOf(rank)}
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={limit}
      style:left="{100 * placeOf(limit)}%"
      onkeydown={(event) => keydown(event, rank)}
      onfocus={() => (focused = rank)}
      onblur={() => (focused = null)}
    ></span>
  {/each}
  {#if note}
    <!-- Au bord, le texte reste dans le panneau. -->
    <span class="note" style:left="{100 * note.place}%" style:--recul="{-100 * note.place}%">
      {note.text}
    </span>
  {/if}
</div>
{#if children}
  {@render children()}
{:else if !gradient}
  <div class="ends" aria-hidden="true">
    {#each [min, max] as value (value)}<span>{writer([min, max])(value)}</span>{/each}
  </div>
{/if}

<style>
  .plot {
    position: relative;
    height: 86px;
    padding-top: 22px;
    touch-action: none;
  }

  .plot.held {
    cursor: ew-resize;
  }

  .bars {
    height: 100%;
  }

  /* Le contour garde visibles les classes les plus claires. */
  svg {
    position: absolute;
    inset: 22px 0 0;
    width: 100%;
    height: 64px;
    overflow: visible;
    pointer-events: none;
  }

  path {
    fill: none;
    stroke: var(--couleur-texte-2);
    stroke-width: 1px;
    vector-effect: non-scaling-stroke;
  }

  .limit {
    position: absolute;
    top: 18px;
    bottom: -4px;
    width: 1px;
    background: var(--couleur-texte);
    pointer-events: none;
  }

  /* Une poignée, pour montrer que le trait se prend. */
  .limit::after {
    position: absolute;
    bottom: -3px;
    left: -3px;
    width: 7px;
    height: 7px;
    background: var(--couleur-texte);
    content: '';
  }

  .limit.shown::after {
    background: var(--couleur-accent);
  }

  .limit:focus-visible {
    outline: none;
  }

  .limit:focus-visible::after {
    outline: 2px solid var(--couleur-accent-texte);
    outline-offset: 1px;
  }

  .note {
    position: absolute;
    top: 0;
    padding: 0 1px;
    transform: translateX(var(--recul));
    font: 400 12px/16px var(--police-texte);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    pointer-events: none;
  }

  .ends {
    display: flex;
    justify-content: space-between;
    padding-top: 8px;
    color: var(--couleur-texte-2);
    font: 400 12px/16px var(--police-texte);
    font-variant-numeric: tabular-nums;
  }
</style>
