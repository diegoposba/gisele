<script lang="ts">
  // Légende d'un service : une image toute faite, à sa taille. Sur fond blanc, car ses textes sont
  // presque toujours noirs.
  import { m } from './paraglide/messages.js';
  import { legendImage, type Which } from './services.svelte';

  type Props = {
    which: Which;
    /** Change quand ce n'est plus la même légende. */
    address: string;
  };
  let { which, address }: Props = $props();

  let canvas = $state<HTMLCanvasElement>();
  let missing = $state(false);
  /** Celle d'avant ne doit pas rester sous le nom de la nouvelle. */
  let ready = $state(false);
  /** Un peu trop large : elle se resserre. Bien trop, elle deviendrait illisible, et défile. */
  let fits = $state(true);
  const MOST = 360;

  $effect(() => {
    const target = canvas;
    let live = true;
    missing = false;
    ready = false;
    legendImage(which, address).then(
      (image) => {
        if (!live || !target) return;
        [target.width, target.height] = [image.width, image.height];
        fits = image.width <= MOST;
        ready = true;
        target.getContext('2d')?.drawImage(image, 0, 0);
      },
      () => live && (missing = true),
    );
    return () => (live = false);
  });
</script>

{#if missing}<p class="detail">{m.service_legend_missing()}</p>{/if}
<div class="paper" hidden={!ready}>
  <canvas bind:this={canvas} class={{ fits }} width="1" height="1" aria-label={m.service_legend()}
  ></canvas>
</div>

<style>
  .paper {
    max-height: 320px;
    overflow: auto;
    scrollbar-width: thin;
    background: rgb(255 255 255);
  }

  canvas {
    display: block;
    margin: 6px;
  }

  .fits {
    max-width: calc(100% - 12px);
  }
</style>
