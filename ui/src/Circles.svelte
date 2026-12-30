<script lang="ts">
  // Légende d'une taille : trois cercles emboîtés, posés sur la même base, ou trois traits, avec des
  // valeurs rondes. Aussi grands que sur la carte.
  import { writer } from './choropleth';
  import { inkOn } from './color';
  import type { Layer } from './layers';
  import { outlineOf } from './legend';
  import { examples, markOf, neutral, signsOf, type Size, type Sizing } from './size';

  type Props = {
    size: Size;
    sizing: Sizing;
    kind: Layer['kind'];
    /** Les couleurs disent autre chose : elles ont leur propre légende. */
    colored: boolean;
  };
  let { size, sizing, kind, colored }: Props = $props();

  /** Entre deux valeurs écrites, en pixels. */
  const LINE = 15;
  /** Longueur d'un trait. */
  const LONG = 46;

  const mark = $derived(markOf(kind));
  /** Des nombres tous négatifs gardent leur signe et leur couleur. */
  const sign = $derived(signsOf(sizing)[0]);
  const entry = $derived(colored ? neutral(size.items[sign], sign) : size.items[sign]);
  const css = (color: number[]) => `rgb(${color.join(' ')})`;
  const outline = $derived(css(outlineOf(entry, size)));
  const id = $props.id();
  const shown = $derived.by(() => {
    const list = examples(sizing, mark);
    const signed = list.map(({ value }) => (sign ? -value : value));
    const write = writer(signed);
    const most = mark === 'lines' ? size.scale.widest : size.scale.largest;
    return list.map(({ share }, i) => ({ text: write(signed[i]), wide: share * most }));
  });
  /** Hauteur de chaque valeur au-dessus de la base : celle de son cercle, si la place suffit. */
  const heights = $derived.by(() => {
    let below = 7 - LINE;
    const list = shown.toReversed().map(({ wide }) => (below = Math.max(wide, below + LINE)));
    return list.reverse();
  });
  const right = $derived(shown[0]?.wide ?? 0);
  const height = $derived(Math.ceil(Math.max(right + 1, (heights[0] ?? 0) + 8)));
</script>

{#if mark === 'lines'}
  {#each shown as { text, wide }, i (i)}
    <!-- Le filet d'un nombre négatif, aussi large que sur la carte. -->
    {const core = $derived(Math.min(wide / 3, Math.max(1, Math.min(3, wide / 4))))}
    {const edge = $derived((wide - core) / 2)}
    <span class="stroke" style:height="{Math.max(LINE + 3, wide + 4)}px">
      <span
        style:width="{LONG}px"
        style:height="{wide}px"
        style:background={entry.marked
          ? `linear-gradient(${css(entry.color)} ${edge}px, ${css(inkOn(entry.color))} 0 ${edge + core}px, ${css(entry.color)} 0)`
          : css(entry.color)}
      ></span>
      {text}
    </span>
  {/each}
{:else}
  <span class="circles" style:height="{height}px" style:width="{right + 20}px">
    <svg width={right + 17} {height} aria-hidden="true">
      {#if entry.marked}
        <!-- Aussi serrées que sur la carte. -->
        <pattern
          id="{id}-stripes"
          width="6"
          height="6"
          patternUnits="userSpaceOnUse"
          patternTransform="rotate(45)"
        >
          <rect width="6" height="6" fill={css(entry.color)} />
          <rect width="1.5" height="6" fill={outline} />
        </pattern>
      {/if}
      {#each shown as { wide }, i (i)}
        {const ring = $derived(Math.min(size.scale.ringWidth, wide / 6))}
        <circle
          cx={right / 2}
          cy={height - wide / 2}
          r={(wide - ring) / 2}
          fill={entry.marked ? `url(#${id}-stripes)` : css(entry.color)}
          fill-opacity={size.scale.opacity / 100}
          stroke={outline}
          stroke-width={ring}
        />
      {/each}
      {#each shown as { wide }, i (i)}
        <path
          d="M{right / 2} {height - wide} H{right + 4} L{right + 12} {height - heights[i]} h4"
        />
      {/each}
    </svg>
    {#each shown as { text }, i (i)}
      <span class="value" style:left="{right + 20}px" style:top="{height - heights[i] - 8}px">
        {text}
      </span>
    {/each}
  </span>
{/if}

<style>
  .circles {
    position: relative;
    display: block;
  }

  svg {
    display: block;
    overflow: visible;
  }

  path {
    fill: none;
    stroke: var(--couleur-texte-2);
    stroke-width: 1px;
    stroke-dasharray: 1.5 2;
  }

  .value,
  .stroke {
    font: 400 12px/16px var(--police-texte);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .value {
    position: absolute;
  }

  .stroke {
    display: flex;
    align-items: center;
    gap: 9px;
  }
</style>
