<script lang="ts">
  // Une ligne de légende telle qu'elle est sur la carte : surface et contour, trait, ou point.
  import type { Layer } from './layers';
  import { outlineOf, type Entry, type LegendStyle } from './legend';

  type Props = { entry: Entry; legend: LegendStyle; kind: Layer['kind'] };
  let { entry, legend, kind }: Props = $props();
</script>

<span
  class={[kind, { hidden: entry.hidden, hatched: entry.hatched, hollow: entry.hollow }]}
  style:--fond="rgb({entry.color.join(' ')})"
  style:--contour="rgb({outlineOf(entry, legend).join(' ')})"
></span>

<style>
  span {
    display: block;
    width: 100%;
    height: 100%;
    border: 2px solid var(--contour);
    background: var(--fond);
  }

  .hidden {
    opacity: 0.3;
  }

  /* Aussi serrées que sur la carte. */
  .hatched:is(.polygons, .mixed) {
    background: repeating-linear-gradient(135deg, var(--fond) 0 4px, var(--contour) 0 5.5px);
  }

  .lines {
    height: 4px;
    border: none;
  }

  .points {
    width: 14px;
    height: 14px;
    border-radius: 50%;
  }

  /* Il dit le signe d'un nombre, pas sa couleur. */
  .hollow {
    border-color: var(--couleur-texte-2);
    background: none;
  }

  .hollow.lines {
    height: 6px;
    border: solid var(--couleur-texte-2);
    border-width: 2px 0;
  }
</style>
