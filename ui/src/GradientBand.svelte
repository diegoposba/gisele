<script lang="ts">
  // Un dégradé, et ce qu'il dit juste en dessous : le bas, le milieu, le haut.
  import type { Snippet } from 'svelte';
  import type { Rgb } from './color';

  let { colors, children }: { colors: Rgb[]; children: Snippet } = $props();
  const stops = $derived(colors.map((color) => `rgb(${color.join(' ')})`));
</script>

<div class="band">
  <span class="colors" style:background="linear-gradient(to right, {stops.join(', ')})"></span>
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
