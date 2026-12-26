<script lang="ts">
  // Opacité de la couche choisie. La carte suit le curseur.
  import { untrack } from 'svelte';
  import { setLayerOpacity, type Layer } from './layers';
  import { m } from './paraglide/messages.js';
  import { getLocale } from './paraglide/runtime.js';

  let { layer }: { layer: Layer } = $props();

  // Seul ce curseur change l'opacité : attendre la réponse de Rust le ferait reculer sous la main.
  let value = $state(untrack(() => layer.opacity));
  const text = $derived((value / 100).toLocaleString(getLocale(), { style: 'percent' }));
</script>

<label>
  <span>{m.layer_opacity()}</span>
  <input
    type="range"
    min="0"
    max="100"
    bind:value
    aria-valuetext={text}
    oninput={() => setLayerOpacity(layer.id, value)}
  />
  <span class="mono" aria-hidden="true">{text}</span>
</label>

<style>
  label {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 18px 10px 44px;
    background: var(--couleur-choix);
    font: 400 var(--texte-legende) var(--police-texte);
  }

  .mono {
    width: 44px;
    text-align: right;
    white-space: nowrap;
  }

  input {
    flex: 1;
    min-width: 0;
    height: 18px;
    margin: 0;
    appearance: none;
    background: none;
    cursor: pointer;
  }

  input::-webkit-slider-runnable-track {
    height: 3px;
    background: var(--couleur-filet-fort);
  }

  input::-webkit-slider-thumb {
    width: 12px;
    height: 16px;
    margin-top: -6.5px;
    appearance: none;
    border: 2px solid var(--couleur-surface);
    outline: 1px solid var(--couleur-accent-texte);
    background: var(--couleur-accent);
  }
</style>
