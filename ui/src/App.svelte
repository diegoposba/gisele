<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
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
  };

  const colorNames = [m.color_0, m.color_1, m.color_2];

  let locale = $state(getLocale());
  let stats = $state<RenderStats | null>(null);
  let color = $state(0);
  let error = $state<string | null>(null);
  const info = invoke<AppInfo>('app_info');

  $effect(() => {
    document.documentElement.lang = locale;
  });

  $effect(() => {
    invoke<RenderStats>('render_stats').then((s) => (stats ??= s.frames > 0 ? s : null));
    const offStats = listen<RenderStats>('render-stats', (e) => (stats = e.payload));
    const offError = listen<string>(
      'render-error',
      (e) => (error = m.error_render({ code: e.payload })),
    );
    return () => {
      offStats.then((off) => off());
      offError.then((off) => off());
    };
  });

  function choose(next: Locale) {
    // Sans rechargement : la page se redessine grâce au bloc {#key}.
    void setLocale(next, { reload: false });
    locale = next;
  }

  async function pickColor(index: number) {
    try {
      await invoke('set_triangle_color', { index });
      color = index;
    } catch {
      error = m.error_invalid_color();
    }
  }
</script>

{#key locale}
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

    <fieldset>
      <legend>{m.color_label()}</legend>
      {#each colorNames as name, index (index)}
        <button aria-pressed={index === color} onclick={() => pickColor(index)}>{name()}</button>
      {/each}
    </fieldset>

    <section>
      <h2>{m.stats_title()}</h2>
      {#if stats}
        <p>{m.stats_adapter({ name: stats.adapter, backend: stats.backend })}</p>
        <p>{m.stats_size({ width: stats.width, height: stats.height })}</p>
        <p>{m.stats_frame({ ms: stats.frameMs.toFixed(2) })}</p>
        <p>{m.stats_frames({ count: stats.frames })}</p>
      {/if}
    </section>

    {#if error}
      <p role="alert">{error}</p>
    {/if}
  </aside>
{/key}

<style>
  /* Style provisoire (M0) : la direction artistique arrive en M1. */
  :global(html),
  :global(body) {
    margin: 0;
    height: 100%;
    background: transparent;
    font-family: system-ui, sans-serif;
  }

  aside {
    box-sizing: border-box;
    width: 300px;
    height: 100vh;
    padding: 1rem;
    overflow: auto;
    background: Canvas;
    color: CanvasText;
    border-right: 1px solid GrayText;
  }

  fieldset {
    margin: 1rem 0;
  }

  [aria-pressed='true'] {
    font-weight: bold;
  }
</style>
