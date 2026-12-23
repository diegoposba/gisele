<script lang="ts">
  import { PANEL_TOP, showBasemap } from './map';
  import { m } from './paraglide/messages.js';

  let { basemap }: { basemap: boolean } = $props();
</script>

<section class="panel" style:top="{PANEL_TOP}px" aria-labelledby="layers-title">
  <h2 id="layers-title">{m.layers_title()}</h2>
  <ul>
    <li>
      <span class="stratum" aria-hidden="true"></span>
      <label class={{ off: !basemap }}>
        <input
          type="checkbox"
          checked={basemap}
          onchange={(event) => showBasemap(event.currentTarget.checked)}
        />
        {m.basemap_label()}
      </label>
      <p class="detail">{m.basemap_detail()}</p>
    </li>
  </ul>
  <div class="empty">
    <p class="empty-title">{m.layers_empty_title()}</p>
    <p>{m.layers_empty_text()}</p>
  </div>
</section>

<style>
  section {
    left: var(--panneau-marge);
    width: var(--panneau-largeur);
    max-height: calc(100% - 129px);
    overflow: auto;
    scrollbar-width: thin;
  }

  h2 {
    padding: 16px 18px 12px;
  }

  li {
    position: relative;
    padding: 9px 18px 11px 44px;
    border-block: 1px solid var(--couleur-filet);
  }

  li:hover {
    background: var(--couleur-retrait);
  }

  /* Colonne de couleur : la légende de chaque couche, comme une coupe géologique. */
  .stratum {
    position: absolute;
    inset: 0 auto 0 0;
    width: var(--strate-largeur);
    background: oklch(0.8 0.03 130);
  }

  label {
    display: flex;
    align-items: center;
    gap: 9px;
    font-weight: 600;
    cursor: pointer;
  }

  .off {
    color: var(--couleur-texte-2);
    font-weight: 400;
  }

  .detail {
    padding-left: 25px;
  }

  .empty {
    padding: 16px 18px 20px;
    font: 400 var(--texte-interface) var(--police-texte);
  }

  .empty-title {
    margin-bottom: 4px;
    font: 400 18px/24px var(--police-titre);
  }
</style>
