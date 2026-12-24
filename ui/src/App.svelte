<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { tick } from 'svelte';
  import { fade } from 'svelte/transition';
  import type { LayerError, LayerList } from './layers';
  import LayersPanel from './LayersPanel.svelte';
  import { showLayers } from './map';
  import MapSurface from './MapSurface.svelte';
  import Notices from './Notices.svelte';
  import { m } from './paraglide/messages.js';
  import { getLocale, setLocale, type Locale } from './paraglide/runtime.js';
  import Preferences from './Preferences.svelte';
  import type { LonLat, RenderStats } from './stats';
  import StatusBar from './StatusBar.svelte';
  import TopBar from './TopBar.svelte';
  import ZoomControls from './ZoomControls.svelte';

  type AppInfo = { name: string; version: string };

  let locale = $state(getLocale());
  let stats = $state<RenderStats | null>(null);
  let cursor = $state<LonLat | null>(null);
  let version = $state<string | null>(null);
  let preferencesOpen = $state(false);
  let renderError = $state<string | null>(null);
  let backendError = $state(false);
  let linkError = $state(false);
  let layerList = $state<LayerList>({ layers: [], loading: 0 });
  let layerErrors = $state<LayerError[]>([]);
  /** Des fichiers sont tenus au-dessus de la fenêtre. */
  let filesHovering = $state(false);

  $effect(() => {
    document.documentElement.lang = locale;
  });

  $effect(() => {
    invoke<AppInfo>('app_info').then(
      (info) => (version = info.version),
      () => (backendError = true),
    );
    void invoke<RenderStats>('render_stats').then((s) => (stats ??= s.frames > 0 ? s : null));
    const offStats = listen<RenderStats>('render-stats', (e) => (stats = e.payload));
    const offCursor = listen<LonLat | null>('cursor', (e) => (cursor = e.payload));
    const offError = listen<string>('render-error', (e) => (renderError = e.payload));
    return () => {
      void offStats.then((off) => off());
      void offCursor.then((off) => off());
      void offError.then((off) => off());
    };
  });

  $effect(() => {
    const offs = [
      listen<LayerList>('layers-changed', (e) => (layerList = e.payload)),
      listen<number[]>('layers-added', (e) => showLayers(e.payload)),
      // Les derniers messages seulement : ils ne doivent pas envahir la carte.
      listen<LayerError>(
        'layer-error',
        (e) => (layerErrors = [...layerErrors, e.payload].slice(-3)),
      ),
      listen<boolean>('files-hovering', (e) => (filesHovering = e.payload)),
    ];
    void invoke<LayerList>('layer_list').then((list) => (layerList = list));
    return () => {
      for (const off of offs) void off.then((stop) => stop());
    };
  });

  async function chooseLocale(next: Locale) {
    // Sans rechargement : la page se redessine grâce au bloc {#key}.
    void setLocale(next, { reload: false });
    locale = next;
    // Le bouton utilisé vient d'être remplacé : on rend sa place au clavier.
    await tick();
    document.querySelector<HTMLElement>('#language [aria-pressed="true"]')?.focus();
  }

  function closePreferences() {
    preferencesOpen = false;
    document.getElementById('preferences-button')?.focus();
  }

  function keydown(event: KeyboardEvent) {
    if (event.key === 'Escape' && preferencesOpen) closePreferences();
  }

  async function openCopyright() {
    try {
      await invoke('open_osm_copyright');
      linkError = false;
    } catch {
      linkError = true;
    }
  }
</script>

<svelte:window onkeydown={keydown} />

{#key locale}
  <MapSurface />
  <!-- Sous les panneaux : seule la carte change de teinte. -->
  {#if filesHovering}
    <div class="veil" transition:fade={{ duration: 150 }}></div>
  {/if}
  <TopBar
    is3d={stats?.is3d ?? false}
    {preferencesOpen}
    onpreferences={() => (preferencesOpen = !preferencesOpen)}
  />
  <LayersPanel basemap={stats?.basemap ?? 'osm-original'} list={layerList} />
  <ZoomControls />
  {#if preferencesOpen}
    <Preferences {version} {stats} onlocale={chooseLocale} onclose={closePreferences} />
  {/if}
  <!-- Après les Préférences : un message ne doit jamais être caché. -->
  <Notices
    network={stats?.networkError ?? false}
    backend={backendError}
    link={linkError}
    render={renderError}
    layers={layerErrors}
    onclose={() => (linkError = false)}
    oncloselayer={(error) => (layerErrors = layerErrors.filter((e) => e !== error))}
  />
  {#if filesHovering}
    <p class="drop" transition:fade={{ duration: 150 }}>{m.layers_drop()}</p>
  {/if}
  <StatusBar {stats} {cursor} oncopyright={openCopyright} />
{/key}

<style>
  .veil {
    position: fixed;
    inset: 0;
    background: var(--couleur-surface);
    opacity: 0.35;
    pointer-events: none;
  }

  .drop {
    position: fixed;
    inset: 0;
    width: fit-content;
    height: fit-content;
    margin: auto;
    padding: 56px 48px;
    font: 400 25px/30px var(--police-titre);
    pointer-events: none;
  }

  /* Le cadre respire seul : le texte reste immobile, donc net. */
  .drop::before {
    position: absolute;
    inset: 0;
    z-index: -1;
    border: 2px dashed var(--couleur-accent-texte);
    background: color-mix(in oklch, var(--couleur-surface) 60%, transparent);
    animation: breathe 1.6s ease-in-out infinite alternate;
    content: '';
  }

  @keyframes breathe {
    to {
      transform: scale(1.06);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .drop::before {
      animation: none;
    }
  }
</style>
