<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import MapSurface from './MapSurface.svelte';
  import { m } from './paraglide/messages.js';
  import { getLocale, locales, setLocale, type Locale } from './paraglide/runtime.js';

  type AppInfo = { name: string; version: string };
  type RenderStats = {
    adapter: string;
    backend: string;
    width: number;
    height: number;
    frameMs: number;
    frames: number;
    zoom: number;
    pendingTiles: number;
    networkError: boolean;
  };

  let locale = $state(getLocale());
  let stats = $state<RenderStats | null>(null);
  let renderError = $state<string | null>(null);
  let linkError = $state(false);
  const info = invoke<AppInfo>('app_info');

  $effect(() => {
    document.documentElement.lang = locale;
  });

  $effect(() => {
    void invoke<RenderStats>('render_stats').then((s) => (stats ??= s.frames > 0 ? s : null));
    const offStats = listen<RenderStats>('render-stats', (e) => (stats = e.payload));
    const offError = listen<string>('render-error', (e) => (renderError = e.payload));
    return () => {
      void offStats.then((off) => off());
      void offError.then((off) => off());
    };
  });

  function choose(next: Locale) {
    // Sans rechargement : la page se redessine grâce au bloc {#key}.
    void setLocale(next, { reload: false });
    locale = next;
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

{#key locale}
  <MapSurface />

  <aside>
    <h1>Gisèle</h1>
    <p>{m.app_tagline()}</p>

    {#await info then { version }}
      <p>{m.app_version({ version })}</p>
    {:catch}
      <p role="alert">{m.error_backend()}</p>
    {/await}

    <div role="group" aria-label={m.language_label()}>
      {#each locales as code (code)}
        <button
          aria-pressed={code === locale}
          disabled={code === locale}
          onclick={() => choose(code)}
        >
          {code.toUpperCase()}
        </button>
      {/each}
    </div>

    {#if stats}
      <section>
        <h2>{m.stats_title()}</h2>
        <p>{m.stats_zoom({ zoom: stats.zoom.toFixed(1) })}</p>
        <p>{m.stats_tiles({ count: stats.pendingTiles })}</p>
        <p>{m.stats_adapter({ name: stats.adapter, backend: stats.backend })}</p>
        <p>{m.stats_size({ width: stats.width, height: stats.height })}</p>
        <p>{m.stats_frame({ ms: stats.frameMs.toFixed(2) })}</p>
        <p>{m.stats_frames({ count: stats.frames })}</p>
      </section>
    {/if}

    <div role="status">
      {#if stats?.networkError}
        <p>{m.error_network()}</p>
      {/if}
    </div>
    {#if renderError}
      <p role="alert">{m.error_render({ code: renderError })}</p>
    {/if}
    {#if linkError}
      <p role="alert">{m.error_open_link()}</p>
    {/if}
  </aside>

  <!-- Toujours visible : condition d'utilisation des données OpenStreetMap. -->
  <button class="attribution" onclick={openCopyright}>{m.attribution()}</button>
{/key}

<style>
  /* Style provisoire (M0) : la direction artistique arrive en M1. */
  :global(html),
  :global(body) {
    margin: 0;
    height: 100%;
    overflow: hidden;
    background: transparent;
    font-family: system-ui, sans-serif;
  }

  aside {
    position: fixed;
    inset: 0 auto 0 0;
    box-sizing: border-box;
    width: 300px;
    padding: 1rem;
    overflow: auto;
    background: Canvas;
    color: CanvasText;
    border-right: 1px solid GrayText;
  }

  [aria-pressed='true'] {
    font-weight: bold;
  }

  .attribution {
    position: fixed;
    right: 0;
    bottom: 0;
    padding: 0.2rem 0.5rem;
    border: 0;
    background: Canvas;
    color: LinkText;
    font: inherit;
    font-size: 0.75rem;
    text-decoration: underline;
    cursor: pointer;
  }
</style>
