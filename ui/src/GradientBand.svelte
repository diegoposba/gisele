<script lang="ts">
  // Le dégradé d'une choroplèthe, et ses valeurs juste en dessous : le bas, le milieu, le haut.
  import type { Snippet } from 'svelte';
  import { ends, type Choropleth } from './choropleth';

  let { choropleth, children }: { choropleth: Choropleth; children: Snippet } = $props();
  const colors = $derived(ends(choropleth).map((color) => `rgb(${color.join(' ')})`));
</script>

<div class="band">
  <span class="colors" style:background="linear-gradient(to right, {colors.join(', ')})"></span>
  <div class="values">{@render children()}</div>
</div>

<style>
  .band {
    padding-bottom: 6px;
  }

  .colors {
    display: block;
    height: 12px;
  }

  .values {
    display: flex;
    justify-content: space-between;
    padding-top: 4px;
    font: 400 12px/16px var(--police-texte);
    font-variant-numeric: tabular-nums;
  }

  .values > :global(*) {
    text-align: center;
  }

  .values > :global(:first-child) {
    text-align: left;
  }

  .values > :global(:last-child) {
    text-align: right;
  }
</style>
