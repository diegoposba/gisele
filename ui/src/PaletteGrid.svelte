<script lang="ts">
  // Une palette de choroplèthe bivariée, en petit, dans le même sens que sa légende.
  import type { Rgb } from './color';

  type Props = { colors: Rgb[]; columns: number; size: number };
  let { colors, columns, size }: Props = $props();

  const rows = $derived(colors.length / columns);
  const width = $derived((columns + rows) * Math.SQRT1_2);
</script>

<svg width={size} height={size} viewBox="0 0 {width} {width}" aria-hidden="true">
  <g transform="translate({rows * Math.SQRT1_2} {width}) rotate(-45)">
    {#each colors as color, i (i)}
      <!-- Un peu plus grandes que leur case : aucun trait clair ne passe entre deux. -->
      <rect
        x={i % columns}
        y={-1 - Math.floor(i / columns)}
        width="1.02"
        height="1.02"
        fill="rgb({color.join(' ')})"
      />
    {/each}
    <rect class="edge" y={-rows} width={columns} height={rows} />
  </g>
</svg>

<style>
  svg {
    flex: none;
    overflow: visible;
  }

  /* La case la plus claire, ou la plus foncée, se perdrait dans le panneau. */
  .edge {
    fill: none;
    stroke: var(--couleur-filet-fort);
    stroke-width: 1px;
    vector-effect: non-scaling-stroke;
  }
</style>
