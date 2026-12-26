<script lang="ts">
  // Opacité de la couche choisie. La carte suit le curseur.
  import { untrack } from 'svelte';
  import { formatPercent, setLayerOpacity, type Layer } from './layers';
  import { m } from './paraglide/messages.js';
  import RangeField from './RangeField.svelte';

  let { layer }: { layer: Layer } = $props();

  // Seul ce curseur change l'opacité : attendre la réponse de Rust le ferait reculer sous la main.
  let value = $state(untrack(() => layer.opacity));

  function set(next: number) {
    value = next;
    setLayerOpacity(layer.id, next);
  }
</script>

<div>
  <RangeField
    label={m.layer_opacity()}
    {value}
    max={100}
    text={formatPercent(value)}
    onvalue={set}
  />
</div>

<style>
  div {
    padding: 0 18px 10px 44px;
    background: var(--couleur-choix);
  }
</style>
