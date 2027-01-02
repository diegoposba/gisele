<script lang="ts">
  import { basemaps, type Basemap, type BasemapId, type Choice } from './basemaps';
  import Icon from './Icon.svelte';
  import { PANEL_TOP, showBasemap } from './map';
  import { m } from './paraglide/messages.js';
  import ServiceImage from './ServiceImage.svelte';
  import {
    describeTrouble,
    imagesOf,
    isSame,
    services,
    showService,
    type Named,
    type Which,
  } from './services.svelte';

  type Props = {
    selected: Basemap;
    /** Ouvre les flux. `locked` : pour saisir la clé de celui-ci. */
    onservices: (locked?: Named) => void;
  };
  let { selected, onservices }: Props = $props();

  let open = $state(false);
  let picker = $state<HTMLElement>();
  let trigger = $state<HTMLButtonElement>();
  /** Service choisi par l'utilisateur. */
  const service = $derived(typeof selected === 'object' ? selected.service : null);
  const current = $derived(basemaps.find(({ id }) => id === selected) ?? basemaps[0]);
  const trouble = $derived(services.base);
  /** Connexions et couches de services que l'utilisateur a épinglées. */
  const pinned = $derived(
    services.connections.flatMap((own): { key: string; named: Named; which: Which }[] => [
      ...(own.pinned ? [{ key: `${own.id}`, named: own, which: { connection: own.id } }] : []),
      ...own.pins.map((pin) => ({
        key: `${own.id} ${pin.layer}`,
        named: pin,
        which: { pin: { connection: own.id, layer: pin.layer } },
      })),
    ]),
  );
  /** Celle des épinglées qui est affichée. Deux connexions au même service se distinguent au nom. */
  const shown = $derived.by(() => {
    if (!service) return undefined;
    const same = pinned.filter(({ named }) => isSame(named, service));
    return same.find(({ named }) => named.name === service.name) ?? same[0];
  });

  function close() {
    open = false;
    trigger?.focus();
  }

  /** Aligné sur le bas du bouton, ou plus bas s'il passerait sous la barre du haut. */
  function place(panel: HTMLElement) {
    const settle = () => {
      const bottom = picker?.getBoundingClientRect().bottom ?? 0;
      panel.style.bottom = `${Math.min(0, bottom - PANEL_TOP - panel.offsetHeight)}px`;
    };
    // Ses images, son contenu ou la liste des couches peuvent changer pendant qu'il est ouvert.
    const observer = new ResizeObserver(settle);
    observer.observe(panel);
    observer.observe(document.body);
    if (picker?.parentElement) observer.observe(picker.parentElement);
    return () => observer.disconnect();
  }

  function choose(id: BasemapId) {
    showBasemap(id);
    close();
  }

  function chooseService(which: Which) {
    void showService(which);
    close();
  }

  function openServices(locked?: Named) {
    open = false;
    onservices(locked);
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

{#snippet thumbnail({ image, dark, cropped }: Choice)}
  <span class={['thumbnail', { dark, empty: !image }]}>
    {#if image}<img class={{ cropped }} src={image} alt="" draggable="false" />{/if}
  </span>
{/snippet}

{#snippet proposed(basemap: Choice)}
  <button aria-pressed={basemap.id === selected} onclick={() => choose(basemap.id)}>
    {@render thumbnail(basemap)}
    <span class="name">{basemap.name()}</span>
    <span class="detail">{basemap.detail()}</span>
  </button>
{/snippet}

{#snippet photo(named: Named, which: Which, locked: boolean)}
  <span class="thumbnail other">
    <!-- Se voit à la place d'une image qui ne vient pas. -->
    <Icon name="flux" />
    {#if !locked}<ServiceImage {which} address={imagesOf(named)} small />{/if}
  </span>
{/snippet}

{#snippet own(named: Named, which: Which, active: boolean)}
  {const locked = $derived(active && trouble === 'service_key')}
  <button
    aria-pressed={active}
    onclick={() => (locked ? openServices(named) : chooseService(which))}
  >
    {@render photo(named, which, locked)}
    <span class="name free" title={named.name}>{named.name}</span>
    <span class="detail">{locked ? m.layer_unlock() : m.basemap_service_detail()}</span>
  </button>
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
    {#if service}
      {@render photo(service, 'basemap', trouble === 'service_key')}
    {:else}
      {@render thumbnail(current)}
    {/if}
    <span class="text">
      <span class={['detail', { trouble }]}>
        {trouble ? describeTrouble(trouble) : m.basemap_title()}
      </span>
      <span class="name">
        <strong>{service?.name ?? current.name()}</strong>
        {#if !service && current.image}<span class="detail">{current.detail()}</span>{/if}
      </span>
    </span>
    <span class="chevron"><Icon name="chevron-bas" /></span>
  </button>

  {#if open}
    <div
      id="basemap-choices"
      class="panel choices"
      role="group"
      aria-label={m.basemap_title()}
      {@attach place}
    >
      {#each basemaps.filter(({ id }) => id !== 'none') as basemap (basemap.id)}
        {@render proposed(basemap)}
      {/each}
      {#each pinned as pin (pin.key)}
        {@render own(pin.named, pin.which, pin === shown)}
      {/each}
      <!-- Affiché sans être épinglé : il ne reste là que tant qu'il est choisi. -->
      {#if service && !shown}{@render own(service, 'basemap', true)}{/if}
      <!-- Après tous les vrais fonds, quel que soit leur nombre. -->
      {#each basemaps.filter(({ id }) => id === 'none') as basemap (basemap.id)}
        {@render proposed(basemap)}
      {/each}
      <button onclick={() => openServices()}>
        <span class="thumbnail other"><Icon name="flux" /></span>
        <span class="name">{m.basemap_other()}</span>
        <span class="detail">{m.basemap_service_detail()}</span>
      </button>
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
    min-width: 0;
  }

  .current .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .trouble {
    color: var(--couleur-alerte);
  }

  strong {
    font-weight: 600;
  }

  .chevron {
    color: var(--couleur-texte-2);
    transform: rotate(-90deg);
  }

  [aria-expanded='true'] .chevron {
    transform: rotate(90deg);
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

  img,
  .thumbnail > :global(.frame) {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }

  .other {
    display: grid;
    place-items: center;
    background: none;
  }

  /* Cadrage sur Avignon : un carré de 150 px, à 20 et 470 px du coin d'une image large de 1536 px. */
  .cropped {
    height: auto;
    top: -313.3%;
    left: -13.3%;
    width: 1024%;
  }

  /* À droite du panneau : rien ne bouge à l'ouverture. Sa place en hauteur : voir `place`. Trois
     rangées sans défiler, si la fenêtre a la place entre ses deux barres. */
  .choices {
    position: absolute;
    bottom: 0;
    left: calc(100% + 8px);
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 14px 8px;
    width: 344px;
    max-height: min(430px, 100vh - 124px);
    padding: 14px;
    overflow: auto;
    scrollbar-width: thin;
  }

  :global([data-theme='sombre']) .empty {
    background: rgb(48 42 37);
  }

  /* Mêmes teintes que le moteur : voir TileFilter, dans gisele-render. */
  .dark img {
    filter: invert(0.9) hue-rotate(180deg) saturate(0.3) brightness(0.92) contrast(0.88);
  }

  .choices button {
    display: grid;
    align-content: start;
    justify-items: center;
    font: 400 var(--texte-legende) var(--police-texte);
    text-align: center;
  }

  .choices .thumbnail {
    margin-bottom: 8px;
  }

  .choices button:hover .thumbnail {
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

  /* Un nom écrit par l'utilisateur ne doit ni élargir sa colonne, ni allonger sa rangée. */
  .choices .free {
    display: -webkit-box;
    max-width: 100%;
    overflow: hidden;
    overflow-wrap: anywhere;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }

  .choices [aria-pressed='true'] .name {
    font-weight: 600;
  }
</style>
