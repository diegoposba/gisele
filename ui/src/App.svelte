<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import MapSurface from './MapSurface.svelte';
  import MeasurePanel from './MeasurePanel.svelte';
  import { PANEL_WIDTH, resetView, show3d, showBasemap, showDemo, zoomCenter } from './map';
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
    basemap: boolean;
    pitch: number;
    is3d: boolean;
  };
  type LonLat = { lon: number; lat: number };

  let locale = $state(getLocale());
  let stats = $state<RenderStats | null>(null);
  let cursor = $state<LonLat | null>(null);
  let renderError = $state<string | null>(null);
  let linkError = $state(false);
  const info = invoke<AppInfo>('app_info');

  $effect(() => {
    document.documentElement.lang = locale;
  });

  $effect(() => {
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

  function choose(next: Locale) {
    // Sans rechargement : la page se redessine grâce au bloc {#key}.
    void setLocale(next, { reload: false });
    locale = next;
  }

  /** Cinq décimales : environ un mètre. */
  function degrees(value: number | undefined): string {
    if (value === undefined) return '–';
    const format = { minimumFractionDigits: 5, maximumFractionDigits: 5 };
    return `${value.toLocaleString(locale, format)}°`;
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

  <aside style:width="{PANEL_WIDTH}px">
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

    <section>
      <button onclick={() => zoomCenter(1)}>{m.zoom_in()}</button>
      <button onclick={() => zoomCenter(-1)}>{m.zoom_out()}</button>
      <button onclick={resetView}>{m.view_reset()}</button>
      <p>
        <button onclick={() => show3d(!stats?.is3d)}>
          {stats?.is3d ? m.view_2d() : m.view_3d()}
        </button>
        <button onclick={showDemo}>{m.demo_show()}</button>
      </p>
      <p>{m.turn_hint()}</p>
      <p>
        <label>
          <input
            type="checkbox"
            checked={stats?.basemap ?? true}
            onchange={(e) => showBasemap(e.currentTarget.checked)}
          />
          {m.basemap_label()}
        </label>
      </p>
    </section>

    <section>
      <h2>{m.cursor_title()}</h2>
      <p>{m.cursor_lon({ value: degrees(cursor?.lon) })}</p>
      <p>{m.cursor_lat({ value: degrees(cursor?.lat) })}</p>
    </section>

    {#if stats}
      <section>
        <h2>{m.stats_title()}</h2>
        <p>{m.stats_zoom({ zoom: stats.zoom.toFixed(1) })}</p>
        <p>{m.stats_pitch({ degrees: Math.round(stats.pitch) })}</p>
        <p>{m.stats_tiles({ count: stats.pendingTiles })}</p>
        <p>{m.stats_adapter({ name: stats.adapter, backend: stats.backend })}</p>
        <p>{m.stats_size({ width: stats.width, height: stats.height })}</p>
        <p>{m.stats_frame({ ms: stats.frameMs.toFixed(2) })}</p>
        <p>{m.stats_frames({ count: stats.frames })}</p>
      </section>
    {/if}

    {#if stats}
      <MeasurePanel
        adapter={stats.adapter}
        backend={stats.backend}
        width={stats.width}
        height={stats.height}
      />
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

  <!-- Visible dès que le fond l'est : condition d'utilisation des données OpenStreetMap. -->
  {#if stats?.basemap ?? true}
    <button class="attribution" onclick={openCopyright}>{m.attribution()}</button>
  {/if}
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
