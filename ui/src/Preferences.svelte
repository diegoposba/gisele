<script lang="ts">
  // Sans « no-inline », Vite les écrirait dans le code, ce que la sécurité de la page refuse.
  import en from 'flag-icons/flags/4x3/gb.svg?no-inline';
  import fr from 'flag-icons/flags/4x3/fr.svg?no-inline';
  import MeasurePanel from './MeasurePanel.svelte';
  import { PANEL_TOP, showDemo } from './map';
  import { m } from './paraglide/messages.js';
  import { getLocale, locales, type Locale } from './paraglide/runtime.js';
  import Segment from './Segment.svelte';
  import type { RenderStats } from './stats';
  import { getTheme, setTheme, type Theme } from './theme';

  type Props = {
    version: string | null;
    stats: RenderStats | null;
    onlocale: (locale: Locale) => void;
    onclose: () => void;
  };
  let { version, stats, onlocale, onclose }: Props = $props();

  let theme = $state(getTheme());

  function chooseTheme(next: Theme) {
    setTheme(next);
    theme = next;
  }
</script>

<section
  id="preferences"
  class="panel"
  style:top="{PANEL_TOP}px"
  aria-labelledby="preferences-title"
>
  <header>
    <h2 id="preferences-title">{m.preferences_title()}</h2>
    <button class="close" onclick={onclose}>{m.close()}</button>
  </header>

  <div class="field">
    <h3>{m.theme_label()}</h3>
    <Segment
      label={m.theme_label()}
      options={[
        { value: 'system', text: m.theme_system() },
        { value: 'light', text: m.theme_light() },
        { value: 'dark', text: m.theme_dark() },
      ]}
      value={theme}
      onchoose={chooseTheme}
    />
  </div>

  <div class="field">
    <h3>{m.language_label()}</h3>
    <!-- Chaque langue s'écrit dans sa propre langue : on la retrouve même si l'interface est dans une autre. -->
    <Segment
      id="language"
      label={m.language_label()}
      options={locales.map((code) => ({
        value: code,
        text: { fr: 'Français', en: 'English' }[code],
        image: { fr, en }[code],
      }))}
      value={getLocale()}
      onchoose={onlocale}
    />
  </div>

  <details>
    <summary>{m.diagnostic_title()}</summary>
    {#if stats}
      <ul class="detail">
        <li>{m.stats_adapter({ name: stats.adapter, backend: stats.backend })}</li>
        <li>{m.stats_size({ width: stats.width, height: stats.height })}</li>
        <li>
          {m.stats_frame({
            ms: stats.frameMs.toLocaleString(getLocale(), { maximumFractionDigits: 2 }),
          })}
        </li>
        <li>{m.stats_frames({ count: stats.frames })}</li>
        <li>{m.stats_tiles({ count: stats.pendingTiles })}</li>
        <li>{m.stats_pitch({ degrees: Math.round(stats.pitch) })}</li>
      </ul>
      <button class="button" onclick={showDemo}>{m.demo_show()}</button>
      <MeasurePanel
        adapter={stats.adapter}
        backend={stats.backend}
        width={stats.width}
        height={stats.height}
      />
    {/if}
  </details>

  <p class="detail about">
    {m.app_tagline()}{#if version}<br />{m.app_version({ version })}{/if}
  </p>
</section>

<style>
  section {
    right: var(--panneau-marge);
    width: var(--panneau-largeur);
    max-height: calc(100% - 129px);
    padding: 16px 18px;
    overflow: auto;
    scrollbar-width: thin;
  }

  header {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    margin-bottom: 14px;
  }

  .close {
    color: var(--couleur-accent-texte);
    font-size: 13px;
    font-weight: 600;
  }

  .close:hover {
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .field {
    display: grid;
    justify-items: start;
    gap: 6px;
    margin-bottom: 18px;
  }

  details {
    padding: 10px 0;
    border-block: 1px solid var(--couleur-filet);
  }

  summary {
    font-weight: 600;
    cursor: pointer;
  }

  ul {
    margin: 8px 0 12px;
    user-select: text;
  }

  .about {
    margin-top: 12px;
  }
</style>
