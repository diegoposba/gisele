<script lang="ts">
  // Une palette, en bandes. Très nombreuses, elles font un dégradé.
  import type { Rgb } from './color';

  let { colors }: { colors: Rgb[] } = $props();

  const bands = $derived(
    colors.map((color, i) => {
      const [from, to] = [i, i + 1].map((rank) => `${(100 * rank) / colors.length}%`);
      return `rgb(${color.join(' ')}) ${from} ${to}`;
    }),
  );
</script>

<span style:background="linear-gradient(to right, {bands.join(', ')})"></span>

<style>
  span {
    display: block;
    flex: 1;
    height: 16px;
  }
</style>
