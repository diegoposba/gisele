<script lang="ts">
  import BasemapPicker from './BasemapPicker.svelte';
  import type { BasemapId } from './basemaps';
  import { PANEL_TOP } from './map';
  import { m } from './paraglide/messages.js';

  let { basemap }: { basemap: BasemapId } = $props();
</script>

<section class="panel" style:top="{PANEL_TOP}px" aria-labelledby="layers-title">
  <h2 id="layers-title">{m.layers_title()}</h2>
  <!-- Seule cette partie défile : le fond de carte reste toujours en bas du panneau. -->
  <div class="layers">
    <p class="empty-title">{m.layers_empty_title()}</p>
    <p>{m.layers_empty_text()}</p>
  </div>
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

  h2 {
    flex: none;
    padding: 16px 18px 12px;
  }

  .layers {
    min-height: 0;
    padding: 0 18px 20px;
    overflow: auto;
    font: 400 var(--texte-interface) var(--police-texte);
    scrollbar-width: thin;
  }

  .empty-title {
    margin-bottom: 4px;
    font: 400 18px/24px var(--police-titre);
  }
</style>
