<script lang="ts">
  import { basemaps, type Basemap, type BasemapId } from './basemaps';
  import { showBasemap } from './map';
  import { m } from './paraglide/messages.js';

  let { selected, oncopyright }: { selected: BasemapId; oncopyright: () => void } = $props();

  let open = $state(false);
  let picker = $state<HTMLElement>();
  let trigger = $state<HTMLButtonElement>();
  const current = $derived(basemaps.find(({ id }) => id === selected) ?? basemaps[0]);

  function close() {
    open = false;
    trigger?.focus();
  }

  function choose(id: BasemapId) {
    showBasemap(id);
    close();
  }

  /** Un clic ailleurs, sur la carte par exemple, referme le choix. */
  function pointerdown(event: PointerEvent) {
    if (open && !picker?.contains(event.target as Node)) open = false;
  }

  function keydown(event: KeyboardEvent) {
    if (event.key !== 'Escape' || !open) return;
    // Échap ferme le choix du fond, sans fermer aussi les Préférences.
    event.stopPropagation();
    close();
  }
</script>

{#snippet thumbnail({ image, soft }: Basemap)}
  <span class={['thumbnail', { soft }]}>
    {#if image}<img src={image} alt="" draggable="false" />{/if}
  </span>
{/snippet}

<svelte:window onpointerdown={pointerdown} />

<!-- svelte-ignore a11y_no_static_element_interactions (Échap seulement, les boutons font le reste) -->
<div bind:this={picker} class="picker" onkeydown={keydown}>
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
      <span>
        <strong>{current.name()}</strong>
        {#if current.image}<span class="detail">{current.detail()}</span>{/if}
      </span>
    </span>
    <span class="chevron" aria-hidden="true"></span>
  </button>

  {#if open}
    <div id="basemap-choices" class="panel choices" role="group" aria-label={m.basemap_title()}>
      {#each basemaps as basemap (basemap.id)}
        <button
          class="choice"
          aria-pressed={basemap.id === selected}
          onclick={() => choose(basemap.id)}
        >
          {@render thumbnail(basemap)}
          <span class="name">{basemap.name()}</span>
          <span class="detail">{basemap.detail()}</span>
        </button>
      {/each}
      <button class="copyright" onclick={oncopyright}>{m.attribution()}</button>
    </div>
  {/if}
</div>

<style>
  .picker {
    position: relative;
    flex: none;
    border-top: 1px solid var(--couleur-filet);
  }

  .current {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    padding: 10px 18px 10px 14px;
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
    transform: rotate(-45deg);
  }

  [aria-expanded='true'] .chevron {
    transform: rotate(135deg);
  }

  /* Double contour : un vide de la couleur du panneau, puis un trait.
     Couleurs de la carte vide : BACKGROUND et DARK_BACKGROUND, dans gisele-render. */
  .thumbnail {
    position: relative;
    display: block;
    flex: none;
    width: 64px;
    aspect-ratio: 1;
    margin: 4px;
    background: rgb(233 228 216);
    box-shadow:
      0 0 0 2px var(--couleur-surface),
      0 0 0 3px var(--couleur-filet-fort);
    overflow: hidden;
  }

  .current .thumbnail {
    width: 36px;
  }

  /* Cadrage sur Avignon : un carré de 150 px, à 20 et 470 px du coin d'une image large de 1536 px. */
  img {
    position: absolute;
    top: -313.3%;
    left: -13.3%;
    width: 1024%;
  }

  /* À droite du panneau, aligné sur le bas du bouton : rien ne bouge à l'ouverture.
     La hauteur s'arrête sous la barre, même quand le panneau est court. */
  .choices {
    position: absolute;
    bottom: 0;
    left: calc(100% + 8px);
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 14px 8px;
    width: 320px;
    max-height: 230px;
    padding: 14px;
    overflow: auto;
    scrollbar-width: thin;
  }

  :global([data-theme='sombre']) .soft {
    background: rgb(48 42 37);
  }

  /* Mêmes teintes que le moteur : voir TileFilter, dans gisele-render. */
  .soft img {
    filter: saturate(0.38) brightness(1.06) contrast(0.92);
  }

  :global([data-theme='sombre']) .soft img {
    filter: invert(0.9) hue-rotate(180deg) saturate(0.3) brightness(0.92) contrast(0.88);
  }

  .choice {
    display: grid;
    align-content: start;
    justify-items: center;
    font: 400 var(--texte-legende) var(--police-texte);
    text-align: center;
  }

  .choices .thumbnail {
    margin-bottom: 8px;
  }

  .choice:hover .thumbnail {
    box-shadow:
      0 0 0 2px var(--couleur-surface),
      0 0 0 4px var(--couleur-filet-fort);
  }

  .choices [aria-pressed='true'] .thumbnail,
  .choices [aria-pressed='true']:hover .thumbnail {
    box-shadow:
      0 0 0 2px var(--couleur-surface),
      0 0 0 4px var(--couleur-accent);
  }

  [aria-pressed='true'] .name {
    font-weight: 600;
  }

  /* Sous les trois choix, sur toute la largeur. */
  .copyright {
    grid-column: 1 / -1;
    justify-self: center;
    font: 400 var(--texte-legende) var(--police-texte);
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .copyright:hover {
    color: var(--couleur-accent-texte);
  }
</style>
