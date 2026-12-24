<script lang="ts">
  import { basemaps, type Basemap, type BasemapId } from './basemaps';
  import { showBasemap } from './map';
  import { m } from './paraglide/messages.js';

  let { selected }: { selected: BasemapId } = $props();

  let open = $state(false);
  let trigger = $state<HTMLButtonElement>();
  const current = $derived(basemaps.find(({ id }) => id === selected) ?? basemaps[0]);

  function close() {
    open = false;
    trigger?.focus();
  }

  function choose(id: BasemapId) {
    showBasemap(id !== 'none');
    close();
  }

  function keydown(event: KeyboardEvent) {
    if (event.key !== 'Escape' || !open) return;
    // Échap ferme le choix du fond, sans fermer aussi les Préférences.
    event.stopPropagation();
    close();
  }
</script>

{#snippet thumbnail({ image }: Basemap)}
  <span class="thumbnail">
    {#if image}<img src={image} alt="" draggable="false" />{/if}
  </span>
{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions (Échap seulement, les boutons font le reste) -->
<div class="picker" onkeydown={keydown}>
  <button
    bind:this={trigger}
    class="current"
    aria-expanded={open}
    aria-controls="basemap-choices"
    onclick={() => (open = !open)}
  >
    {@render thumbnail(current)}
    <span class="text">
      <span class="detail">{m.basemap_title()}</span>
      <strong>{current.name()}</strong>
    </span>
    <span class="chevron" aria-hidden="true"></span>
  </button>

  {#if open}
    <div id="basemap-choices" class="choices" role="group" aria-label={m.basemap_title()}>
      {#each basemaps as basemap (basemap.id)}
        <button aria-pressed={basemap.id === selected} onclick={() => choose(basemap.id)}>
          {@render thumbnail(basemap)}
          <span class="name">{basemap.name()}</span>
          <span class="detail">{basemap.detail()}</span>
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .picker {
    flex: none;
    border-top: 1px solid var(--couleur-filet);
  }

  .current {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    padding: 10px 18px 10px 10px;
    text-align: left;
  }

  .current:hover {
    background: var(--couleur-retrait);
  }

  .current:focus-visible {
    outline-offset: -2px;
  }

  .text {
    display: grid;
    flex: 1;
  }

  strong {
    font-weight: 600;
  }

  .chevron {
    width: 8px;
    height: 8px;
    border: solid var(--couleur-texte-2);
    border-width: 0 2px 2px 0;
    transform: translateY(-2px) rotate(45deg);
  }

  [aria-expanded='true'] .chevron {
    transform: translateY(2px) rotate(225deg);
  }

  /* Couleur de la carte sans fond : BACKGROUND, dans gisele-render. */
  .thumbnail {
    position: relative;
    display: block;
    flex: none;
    overflow: hidden;
    aspect-ratio: 3 / 2;
    background: rgb(233 228 216);
  }

  .current .thumbnail {
    width: 66px;
  }

  /* Cadrage sur Avignon : 360 × 240 px, à 440 px du haut d'une image large de 1536 px. */
  img {
    position: absolute;
    top: -183.3%;
    left: 0;
    width: 426.7%;
  }

  .choices {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 14px 12px;
    padding: 10px 18px 16px;
  }

  .choices button {
    display: grid;
    align-content: start;
    text-align: left;
  }

  .choices .thumbnail {
    margin-bottom: 6px;
    box-shadow: 0 0 0 1px var(--couleur-filet);
  }

  .choices button:hover .thumbnail {
    box-shadow: 0 0 0 2px var(--couleur-filet-fort);
  }

  .choices [aria-pressed='true'] .thumbnail,
  .choices [aria-pressed='true']:hover .thumbnail {
    box-shadow: 0 0 0 3px var(--couleur-accent);
  }

  [aria-pressed='true'] .name {
    font-weight: 600;
  }
</style>
