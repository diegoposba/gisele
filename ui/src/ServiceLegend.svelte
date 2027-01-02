<script lang="ts">
  // Légende que donne un service pour une couche d'images, à déplier sous son nom.
  import Icon from './Icon.svelte';
  import { openGroup, type Layer } from './layers';
  import LegendImage from './LegendImage.svelte';
  import { m } from './paraglide/messages.js';
  import { legendOf } from './services.svelte';

  type Props = { layer: Layer };
  let { layer }: Props = $props();
  const address = $derived(layer.images && legendOf(layer.images));
</script>

{#if address}
  <button
    class={{ open: layer.open }}
    aria-expanded={layer.open}
    onclick={() => openGroup(layer.id, !layer.open)}
  >
    <Icon name="chevron-bas" size={14} />
    {m.service_legend()}
  </button>
  {#if layer.open}<LegendImage which={{ layer: layer.id }} {address} />{/if}
{/if}

<style>
  button {
    display: flex;
    gap: 6px;
    align-items: center;
    padding: 3px 0 4px;
    color: var(--couleur-texte-2);
    font: 400 var(--texte-legende) var(--police-texte);
  }

  button:hover {
    color: var(--couleur-texte);
  }

  button :global(svg) {
    transform: rotate(-90deg);
  }

  .open :global(svg) {
    transform: none;
  }
</style>
