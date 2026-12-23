<script lang="ts">
  import { onDestroy } from 'svelte';
  import { measure } from './measure';
  import { m } from './paraglide/messages.js';
  import { getLocale } from './paraglide/runtime.js';

  type Props = { adapter: string; backend: string; width: number; height: number };
  let { adapter, backend, width, height }: Props = $props();

  let running = $state<AbortController | null>(null);
  let text = $state('');
  let copied = $state(false);
  let failed = $state(false);
  let output = $state<HTMLTextAreaElement>();

  onDestroy(() => running?.abort());

  const number = (value: number, digits = 1) =>
    value.toLocaleString(getLocale(), { maximumFractionDigits: digits });

  async function start() {
    const controller = new AbortController();
    running = controller;
    copied = failed = false;
    text = '';
    try {
      const result = await measure(controller.signal);
      if (!result) return;
      const { summary: s, memory, platform, version, debug } = result.report;
      text = [
        `Gisèle ${version}${debug ? ` (${m.measure_debug()})` : ''}`,
        platform,
        `${adapter} (${backend}), ${width} × ${height} px`,
        m.measure_fps({ fps: number(s.fps), screen: number(result.screenHz, 0) }),
        m.measure_frames({ slow: number(s.slowFrameMs), worst: number(s.worstFrameMs) }),
        m.measure_delay({ delay: number(s.delayMs), slow: number(s.slowDelayMs) }),
        m.measure_work({ ms: number(s.workMs) }),
        memory.webviewMb === null
          ? m.measure_memory_app({ app: number(memory.appMb, 0) })
          : m.measure_memory({ app: number(memory.appMb, 0), web: number(memory.webviewMb, 0) }),
      ].join('\n');
    } catch {
      failed = true;
    } finally {
      running = null;
    }
  }

  async function copy() {
    try {
      await navigator.clipboard.writeText(text);
      copied = true;
    } catch {
      // Copie refusée par le système : le texte reste sélectionné, prêt pour Ctrl + C ou Cmd + C.
      output?.select();
    }
  }
</script>

<section>
  <h3>{m.measure_title()}</h3>
  {#if running}
    <p role="status">{m.measure_running()}</p>
    <button class="button" onclick={() => running?.abort()}>{m.measure_stop()}</button>
  {:else}
    <button class="button" onclick={start}>{m.measure_start()}</button>
  {/if}
  {#if text}
    <textarea bind:this={output} readonly rows="12" aria-label={m.measure_title()} value={text}
    ></textarea>
    <button class="button" onclick={copy}>{copied ? m.measure_copied() : m.measure_copy()}</button>
  {/if}
  {#if failed}
    <p role="alert">{m.error_measure()}</p>
  {/if}
</section>

<style>
  section {
    display: grid;
    justify-items: start;
    gap: 8px;
    margin: 16px 0 4px;
    font: 400 var(--texte-interface) var(--police-texte);
  }

  textarea {
    width: 100%;
    padding: 8px;
    border: 1px solid var(--couleur-filet-fort);
    background: var(--couleur-surface);
    color: inherit;
    font: 400 12px/17px var(--police-mono);
    user-select: text;
  }

  [role='alert'] {
    color: var(--couleur-erreur);
  }
</style>
