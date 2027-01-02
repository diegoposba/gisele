<script lang="ts">
  // Aperçu d'un service : une de ses images, autour du centre de la carte. Dessinée dans un canevas,
  // car la page n'accepte pas d'images venues d'ailleurs (voir la CSP).
  import { explainTrouble, preview, type Which } from './services.svelte';

  type Props = {
    which: Which;
    /** Change quand ce n'est plus le même service. */
    address: string;
    /** Trop petite pour dire ce qui ne va pas. */
    small?: boolean;
  };
  let { which, address, small = false }: Props = $props();

  let canvas = $state<HTMLCanvasElement>();
  let error = $state<string | null>(null);

  $effect(() => {
    const target = canvas;
    let live = true;
    error = null;
    target?.getContext('2d')?.clearRect(0, 0, target.width, target.height);
    preview(which, address).then(
      (image) => {
        if (!live || !target) return;
        [target.width, target.height] = [image.width, image.height];
        target.getContext('2d')?.drawImage(image, 0, 0);
      },
      (code: unknown) => live && (error = explainTrouble(code)),
    );
    return () => (live = false);
  });
</script>

<span class={['frame', { missing: small && error }]}>
  <canvas bind:this={canvas} width="1" height="1" aria-hidden="true"></canvas>
  {#if error && !small}<span class="error" role="status">{error}</span>{/if}
</span>

<style>
  .frame {
    position: relative;
    display: block;
    background: rgb(233 228 216);
    overflow: hidden;
  }

  /* Laisse voir ce que la page a mis dessous. */
  .missing {
    background: none;
  }

  canvas {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .error {
    position: absolute;
    inset: 0;
    display: grid;
    place-content: center;
    padding: 12px;
    color: rgb(51 32 26);
    font-size: 13px;
    text-align: center;
  }
</style>
