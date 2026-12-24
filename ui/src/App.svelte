<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { tick } from 'svelte';
  import LayersPanel from './LayersPanel.svelte';
  import MapSurface from './MapSurface.svelte';
  import Notices from './Notices.svelte';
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
  <TopBar
    is3d={stats?.is3d ?? false}
    {preferencesOpen}
    onpreferences={() => (preferencesOpen = !preferencesOpen)}
  />
  <LayersPanel basemap={stats?.basemap ?? 'osm-original'} />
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
    onclose={() => (linkError = false)}
  />
  <StatusBar {stats} {cursor} oncopyright={openCopyright} />
{/key}
