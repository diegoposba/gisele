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
  <h2>{m.measure_title()}</h2>
  {#if running}
    <p role="status">{m.measure_running()}</p>
    <button onclick={() => running?.abort()}>{m.measure_stop()}</button>
  {:else}
    <button onclick={start}>{m.measure_start()}</button>
  {/if}
  {#if text}
    <textarea bind:this={output} readonly rows="12" aria-label={m.measure_title()} value={text}
    ></textarea>
    <button onclick={copy}>{copied ? m.measure_copied() : m.measure_copy()}</button>
  {/if}
  {#if failed}
    <p role="alert">{m.error_measure()}</p>
  {/if}
</section>

<style>
  textarea {
    display: block;
    box-sizing: border-box;
    width: 100%;
    margin: 0.5rem 0;
    font: inherit;
    font-size: 0.85rem;
  }
</style>
