<script lang="ts">
  // Légende d'une choroplèthe bivariée : sa grille posée sur la pointe. Les deux valeurs fortes sont
  // en haut, les deux faibles en bas. Survoler une case dit ce qu'elle contient.
  import type { Snippet } from 'svelte';
  import { axisTexts, shapeOf, type Bivariate, type Crossing } from './bivariate';
  import { formatFeatures } from './layers';
  import type { Entry } from './legend';
  import { m } from './paraglide/messages.js';

  type Props = {
    bivariate: Bivariate;
    crossing: Crossing;
    /** Celles de ses cases, parfois en avance sur Rust. */
    entries: Entry[];
    /** Côté de la grille, en pixels. */
    size: number;
    /** Case choisie. */
    picked?: number | null;
    onpick: (rank: number) => void;
    /** Nom d'un des deux nombres, d'après son rang. */
    name: Snippet<[number]>;
  };
  let { bivariate, crossing, entries, size, picked = null, onpick, name }: Props = $props();

  /** Écart entre les flèches et la grille. */
  const AWAY = 6;

  const shape = $derived(shapeOf(bivariate));
  const cell = $derived(size / Math.max(...shape));
  const texts = $derived(axisTexts(bivariate, crossing));
  const cells = $derived(
    entries.map((entry, rank) => ({
      entry,
      first: texts[0][rank % shape[0]],
      second: texts[1][Math.floor(rank / shape[0])],
      count: formatFeatures(crossing.counts[rank] ?? 0),
    })),
  );
  /** Rangées de haut en bas, comme la page les écrit. */
  const order = $derived(
    Array.from({ length: shape[1] }, (_, i) => shape[1] - 1 - i).flatMap((row) =>
      Array.from({ length: shape[0] }, (_, column) => row * shape[0] + column),
    ),
  );
  /** Longueur de chaque côté, vue de face. */
  const [right, left] = $derived(shape.map((count) => count * cell * Math.SQRT1_2));
  const width = $derived(left + right);
  /** Case que l'on survole, ou que le clavier désigne. */
  let over = $state<number | null>(null);
  const shown = $derived(over === null ? undefined : cells[over]);

  const arrow = (x: number, y: number, way: number) =>
    `M${left + way * AWAY} ${width + AWAY} L${x + way * AWAY} ${y + AWAY}` +
    ` m${-way * 5} 0 l${way * 5} 0 l0 5`;
</script>

<div class="diamond">
  <p class="count" aria-hidden="true">{shown?.count}</p>
  <!-- La pointe du bas reste au milieu, entre les deux noms. -->
  <div
    class="box"
    style:width="{width}px"
    style:height="{width}px"
    style:left="{(right - left) / 2}px"
  >
    <div
      class="grid"
      style:width="{shape[0] * cell}px"
      style:height="{shape[1] * cell}px"
      style:grid-template-columns="repeat({shape[0]}, 1fr)"
    >
      {#each order as rank (rank)}
        {const { entry, first, second, count } = $derived(cells[rank] ?? cells[0])}
        <button
          class={{ picked: rank === picked, hidden: entry.hidden }}
          style:--fond="rgb({entry.color.join(' ')})"
          aria-label={m.bivariate_cell({ first, second, count })}
          aria-pressed={picked === null ? undefined : rank === picked}
          onclick={() => onpick(rank)}
          onpointerenter={() => (over = rank)}
          onpointerleave={() => (over = null)}
          onfocus={() => (over = rank)}
          onblur={() => (over = null)}
        ></button>
      {/each}
    </div>
    <svg viewBox="0 0 {width} {width}" aria-hidden="true">
      <path d={arrow(width, width - right, 1)} />
      <path d={arrow(0, width - left, -1)} />
    </svg>
  </div>
  <div class="names">
    {#each [1, 0] as axis (axis)}
      <div class={{ covered: shown }}>
        {@render name(axis)}
        {#if shown}<span aria-hidden="true">{axis === 0 ? shown.first : shown.second}</span>{/if}
      </div>
    {/each}
  </div>
</div>

<style>
  .diamond {
    position: relative;
    padding: 4px 0 2px;
    font: 400 12px/16px var(--police-texte);
    font-variant-numeric: tabular-nums;
  }

  .count {
    position: absolute;
    top: 4px;
    right: 0;
    color: var(--couleur-texte-2);
  }

  .box {
    position: relative;
    margin: 0 auto;
  }

  .grid {
    position: absolute;
    top: 50%;
    left: 50%;
    display: grid;
    gap: 1px;
    outline: 1px solid var(--couleur-filet-fort);
    transform: translate(-50%, -50%) rotate(-45deg);
  }

  button {
    background: var(--fond);
  }

  /* Cachée sur la carte, elle garde sa place, barrée : pâlie, elle ressemblerait à une autre. */
  .hidden {
    background: linear-gradient(
      45deg,
      transparent calc(50% - 0.5px),
      var(--couleur-texte-2) 0 calc(50% + 0.5px),
      transparent 0
    );
    box-shadow: inset 0 0 0 1px var(--couleur-filet-fort);
  }

  button:is(:hover, :focus-visible, .picked) {
    z-index: 1;
    outline: 2px solid var(--couleur-texte);
  }

  svg {
    position: absolute;
    inset: 0;
    overflow: visible;
    pointer-events: none;
  }

  path {
    fill: none;
    stroke: var(--couleur-texte-2);
    stroke-width: 1px;
  }

  /* Chaque nom est sous sa flèche. */
  .names {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: 14px;
    margin-top: 2px;
  }

  .names > div {
    position: relative;
    text-align: right;
  }

  .names > div + div {
    text-align: left;
  }

  .names span {
    position: absolute;
    inset: 0;
    line-height: 22px;
    white-space: nowrap;
  }

  .covered > :global(:first-child) {
    visibility: hidden;
  }
</style>
