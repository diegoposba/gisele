<script lang="ts">
  // À droite de la fenêtre Flux : ce que l'on a choisi, avec une de ses images.
  import type { Snippet } from 'svelte';
  import ServiceImage from './ServiceImage.svelte';
  import type { Which } from './services.svelte';

  type Props = {
    which: Which;
    /** Change quand ce n'est plus la même image. */
    address: string;
    name: string;
    /** Pas d'image à montrer. */
    blank?: boolean;
    children: Snippet;
  };
  let { which, address, name, blank = false, children }: Props = $props();
</script>

<div class="about">
  {#if !blank}<ServiceImage {which} {address} />{/if}
  <strong>{name}</strong>
  {@render children()}
</div>

<style>
  .about {
    display: grid;
    align-content: start;
    gap: 6px;
    min-width: 0;
    padding: 16px 22px;
    border-left: 1px solid var(--couleur-filet);
    overflow: auto;
    scrollbar-width: thin;
  }

  .about > :global(.frame) {
    height: 220px;
    margin-bottom: 4px;
  }

  strong {
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .about :global(p) {
    font-size: 13px;
    line-height: 18px;
    overflow-wrap: anywhere;
  }
</style>
