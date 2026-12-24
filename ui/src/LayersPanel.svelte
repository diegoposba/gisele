<script lang="ts">
  import { tick } from 'svelte';
  import BasemapPicker from './BasemapPicker.svelte';
  import type { BasemapId } from './basemaps';
  import LayerRow from './LayerRow.svelte';
  import { chooseLayers, renameLayer, type LayerList } from './layers';
  import { PANEL_TOP } from './map';
  import { m } from './paraglide/messages.js';

  type Props = {
    basemap: BasemapId;
    list: LayerList;
    selected: number | null;
    /** Couche dont on saisit le nom. */
    renaming: number | null;
    onmenu: (id: number, x: number, y: number) => void;
  };
  let { basemap, list, selected = $bindable(), renaming = $bindable(), onmenu }: Props = $props();

  // La couche du dessus en premier, comme on les voit sur la carte.
  const layers = $derived([...list.layers].reverse());

  async function renamed(id: number, name: string | null, refocus: boolean) {
    // Retirer le champ lui fait perdre le clavier, ce qui rappelle cette fonction.
    if (renaming !== id) return;
    renaming = null;
    if (name !== null) renameLayer(id, name);
    if (!refocus) return;
    await tick();
    document.getElementById(`layer-${id}`)?.focus();
  }
</script>

<section class="panel" style:top="{PANEL_TOP}px" aria-labelledby="layers-title">
  <header>
    <h2 id="layers-title">{m.layers_title()}</h2>
    <button class="button" onclick={chooseLayers}>{m.layers_add()}</button>
  </header>
  <!-- Seule cette partie défile : le fond de carte reste toujours en bas du panneau. -->
  <div class="layers">
    {#if layers.length}
      <ul>
        {#each layers as layer (layer.id)}
          <LayerRow
            {layer}
            selected={layer.id === selected}
            renaming={layer.id === renaming}
            onselect={() => (selected = layer.id)}
            onmenu={(x, y) => onmenu(layer.id, x, y)}
            onrename={() => (renaming = layer.id)}
            onrenamed={(name, refocus) => renamed(layer.id, name, refocus)}
          />
        {/each}
      </ul>
    {:else if !list.loading}
      <div class="empty">
        <p class="empty-title">{m.layers_empty_title()}</p>
        <p>{m.layers_empty_text()}</p>
      </div>
    {/if}
  </div>
  <p class="loading detail" role="status">{list.loading ? m.layers_loading() : ''}</p>
  <BasemapPicker selected={basemap} />
</section>

<style>
  section {
    left: var(--panneau-marge);
    display: flex;
    flex-direction: column;
    width: var(--panneau-largeur);
    max-height: calc(100% - 129px);
  }

  header {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    padding: 16px 18px 12px;
  }

  .layers {
    min-height: 0;
    overflow: auto;
    font: 400 var(--texte-interface) var(--police-texte);
    scrollbar-width: thin;
  }

  .empty {
    padding: 0 18px 20px;
  }

  .loading {
    flex: none;
    padding: 9px 18px;
    border-top: 1px solid var(--couleur-filet);
  }

  .loading:empty {
    display: none;
  }

  .empty-title {
    margin-bottom: 4px;
    font: 400 18px/24px var(--police-titre);
  }
</style>
