<script lang="ts">
  // Sources des images de la carte. Leurs conditions d'utilisation demandent qu'elles restent
  // visibles, sans clic : ne pas les ranger dans un menu ni dans un panneau.
  import type { Basemap } from './basemaps';
  import type { Layer, LayerGroup } from './layers';
  import { m } from './paraglide/messages.js';
  import { creditOf, hostOf } from './services.svelte';

  type Props = {
    basemap: Basemap;
    layers: Layer[];
    groups: LayerGroup[];
    /** Ouvre la page d'une source fournie d'office. */
    onclick: (source: 'osm' | 'versatiles') => void;
  };
  let { basemap, layers, groups, onclick }: Props = $props();

  const VERSATILES = 'VersaTiles';

  const credits = $derived.by(() => {
    const shown = ({ visible, group }: Layer) =>
      visible && groups.find(({ id }) => id === group)?.visible !== false;
    const own = layers.filter(shown).flatMap(({ images, source, name }) => {
      if (images) return creditOf({ ...images, name });
      return source.remote ? (source.remote.credit ?? hostOf(source.remote)) : [];
    });
    if (typeof basemap === 'object') own.unshift(creditOf(basemap.service));
    if (basemap === 'world') own.unshift(VERSATILES);
    return [...new Set(own)];
  });
  const onOsm = $derived(basemap === 'osm-original' || basemap === 'osm-dark');
</script>

{#if onOsm || credits.length}
  <p>
    {#if onOsm}<button onclick={() => onclick('osm')}>{m.attribution()}</button>{/if}
    {#each credits as credit (credit)}
      {#if credit === VERSATILES}
        <button onclick={() => onclick('versatiles')}>{m.credit_versatiles()}</button>
      {:else}
        <span>{credit}</span>
      {/if}
    {/each}
  </p>
{/if}

<style>
  /* Posées sur la barre du bas, dans la bande de 16 px que les panneaux laissent toujours libre. */
  p {
    position: fixed;
    bottom: 29px;
    left: 0;
    display: flex;
    gap: 10px;
    max-width: 60vw;
    padding: 0 8px 0 12px;
    background: var(--couleur-surface);
    color: var(--couleur-texte-2);
    font: 400 11px/16px var(--police-texte);
    white-space: nowrap;
  }

  span {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  button:hover {
    color: var(--couleur-accent-texte);
    text-decoration: underline;
    text-underline-offset: 2px;
  }

  button:focus-visible {
    outline-offset: -2px;
  }
</style>
