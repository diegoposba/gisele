<script lang="ts">
  // Opacité de la couche choisie. La carte suit le curseur.
  import { untrack } from 'svelte';
  import { formatPercent, setLayerOpacity, type Layer } from './layers';
  import { m } from './paraglide/messages.js';
  import RangeField from './RangeField.svelte';

  let { layer }: { layer: Layer } = $props();

  const edition = $derived(layer.edition);
  // Attendre la réponse de Rust ferait reculer le curseur sous la main : elle ne compte que si
  // l'opacité change autrement, quand on annule par exemple.
  let value = $derived.by(() => {
    void edition;
    return untrack(() => layer.opacity);
  });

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
