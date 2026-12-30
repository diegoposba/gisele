<script lang="ts">
  // Une palette, en bandes.
  import type { Rgb } from './color';

  let { colors }: { colors: Rgb[] } = $props();
</script>

<span class="bands">
  {#each colors as color, i (i)}
    <span style:background="rgb({color.join(' ')})"></span>
  {/each}
</span>

<style>
  .bands {
    display: flex;
    flex: 1;
    height: 16px;
  }

  .bands span {
    flex: 1;
  }
</style>
