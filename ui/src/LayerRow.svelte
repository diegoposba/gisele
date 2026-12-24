<script lang="ts">
  import { describeLayer, type Layer } from './layers';

  let { layer }: { layer: Layer } = $props();
</script>

<li>
  <span class={['stratum', layer.kind]} style:--layer="rgb({layer.color.join(' ')})"></span>
  <!-- Un nom long est coupé : l'infobulle le donne en entier. -->
  <strong title={layer.name}>{layer.name}</strong>
  <span class="detail">{describeLayer(layer)}</span>
</li>

<style>
  li {
    position: relative;
    display: grid;
    padding: 9px 18px 11px 44px;
    border-top: 1px solid var(--couleur-filet);
  }

  strong {
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* Colonne de couleur : les couches s'empilent comme des strates (docs/DA.md). */
  .stratum {
    position: absolute;
    inset: 0 auto 0 0;
    width: var(--strate-largeur);
    border-right: 1px solid var(--couleur-filet);
    background: var(--layer);
  }

  .lines {
    background: linear-gradient(var(--layer), var(--layer)) center / 4px 100% no-repeat;
  }

  .points {
    background: radial-gradient(circle at center, var(--layer) 6px, transparent 6.5px);
  }
</style>
