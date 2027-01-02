<script lang="ts">
  import BasemapPicker from './BasemapPicker.svelte';
  import type { Basemap } from './basemaps';
  import Downloads from './Downloads.svelte';
  import Icon from './Icon.svelte';
  import { chooseLayers, type Layer, type LayerList } from './layers';
  import LayerStack from './LayerStack.svelte';
  import { PANEL_TOP } from './map';
  import { m } from './paraglide/messages.js';
  import { services, type Named } from './services.svelte';

  type Props = {
    basemap: Basemap;
    list: LayerList;
    /** Couche active. */
    active: number | null;
    /** Couches sélectionnées, dont l'active. */
    chosen: Layer[];
    /** Couche ou groupe dont on saisit le nom. */
    renaming: number | null;
    /** Panneau Symbologie ouvert. */
    styleOpen: boolean;
    ontogglestyle: () => void;
    /** Ouvre les flux. `locked` : pour saisir la clé de celui-ci. */
    onservices: (locked?: Named) => void;
    /** `more` : l'ajoute à la sélection, ou l'en retire. */
    onselect: (id: number, more: boolean) => void;
    /** Clic sur la couleur d'une couche. */
    onstyle: (id: number) => void;
    onmenu: (id: number, x: number, y: number) => void;
  };
  let {
    basemap,
    list,
    active,
    chosen,
    renaming = $bindable(),
    styleOpen,
    ontogglestyle,
    onservices,
    onselect,
    onstyle,
    onmenu,
  }: Props = $props();
</script>

<section class="panel" style:top="{PANEL_TOP}px" aria-labelledby="layers-title">
  <header>
    <h2 id="layers-title">{m.layers_title()}</h2>
    <div class="actions">
      <button aria-label={m.layer_style()} aria-expanded={styleOpen} onclick={ontogglestyle}>
        <Icon name="style" />
        <span class="tip" aria-hidden="true">{m.layer_style()}</span>
      </button>
      <button aria-label={m.services_open()} onclick={() => onservices()}>
        <Icon name="flux" />
        <span class="tip" aria-hidden="true">{m.services_open()}</span>
      </button>
      <button aria-label={m.layers_add()} onclick={chooseLayers}>
        <Icon name="couche-ajouter" />
        <span class="tip" aria-hidden="true">{m.layers_add()}</span>
      </button>
    </div>
  </header>
  <!-- Seule cette partie défile : le fond de carte reste toujours en bas du panneau. -->
  {#if list.layers.length}
    <LayerStack {list} {active} {chosen} bind:renaming {onselect} {onstyle} {onmenu} />
  {:else if !list.loading && !services.downloads.length}
    <div class="empty">
      <p class="empty-title">{m.layers_empty_title()}</p>
      <p>{m.layers_empty_text()}</p>
    </div>
  {/if}
  <Downloads />
  <p class="loading detail" role="status">{list.loading ? m.layers_loading() : ''}</p>
  <BasemapPicker selected={basemap} {onservices} />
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
    padding: 13px 18px 9px;
  }

  .actions {
    display: flex;
    gap: 2px;
    margin-right: -8px;
  }

  button {
    position: relative;
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
  }

  button:hover,
  [aria-expanded='true'] {
    background: var(--couleur-retrait);
  }

  .tip {
    top: calc(100% + 6px);
    right: 0;
  }

  .empty {
    padding: 0 18px 20px;
    font: 400 var(--texte-interface) var(--police-texte);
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
