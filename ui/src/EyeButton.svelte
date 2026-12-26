<script lang="ts">
  // Montre ou cache une couche ou un groupe, au bout de sa ligne.
  import Icon from './Icon.svelte';
  import { showLayer } from './layers';
  import { m } from './paraglide/messages.js';

  let { id, visible }: { id: number; visible: boolean } = $props();

  const text = $derived(visible ? m.layer_hide() : m.layer_show());
</script>

<button aria-label={text} aria-describedby="layer-{id}" onclick={() => showLayer(id, !visible)}>
  <Icon name={visible ? 'oeil' : 'oeil-barre'} />
  <span class="tip" aria-hidden="true">{text}</span>
</button>

<style>
  /* Aligné sur le bouton d'ajout du panneau, de même taille. */
  button {
    position: absolute;
    top: 10px;
    right: 10px;
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
  }

  button:hover {
    background: var(--couleur-retrait);
  }

  button:focus-visible {
    outline-offset: -2px;
  }

  .tip {
    right: calc(100% + 2px);
  }
</style>
