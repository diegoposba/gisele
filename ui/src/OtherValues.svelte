<script lang="ts">
  // Valeurs rangées dans « Autres », pour donner sa propre couleur à l'une d'elles.
  import { addCategory, readOthers } from './categories';
  import { describeFailure, formatValue, type Value } from './feature.svelte';
  import type { ColumnSummary } from './filters';
  import type { Layer } from './layers';
  import { m } from './paraglide/messages.js';
  import { getLocale } from './paraglide/runtime.js';

  type Props = { layer: Layer; onclose: () => void };
  let { layer, onclose }: Props = $props();

  /** La suite se lit quand il reste moins que cela à faire défiler, en pixels. */
  const AHEAD = 400;

  let search = $state('');
  let found = $state.raw<ColumnSummary | null>(null);
  let error = $state<string | null>(null);
  let continuing = false;

  /** Ce dont dépend la liste. */
  const source = $derived(
    JSON.stringify([
      layer.edition,
      layer.kept?.turn,
      layer.categories?.items.map(({ value }) => value),
    ]),
  );

  $effect(() => {
    void source;
    const wanted = search;
    let stale = false;
    const delay = setTimeout(
      () => {
        readOthers(layer.id, wanted).then(
          (list) => {
            if (!stale) [found, error] = [list, null];
          },
          (code) => {
            if (!stale) error = describeFailure(String(code));
          },
        );
      },
      wanted ? 120 : 0,
    );
    return () => {
      stale = true;
      clearTimeout(delay);
    };
  });

  async function follow({ currentTarget: list }: { currentTarget: HTMLElement }) {
    const start = found;
    const left = list.scrollHeight - list.scrollTop - list.clientHeight;
    if (continuing || !start?.more || left > AHEAD) return;
    continuing = true;
    try {
      const next = await readOthers(layer.id, search, start.values.length);
      // Une autre liste a pu arriver entre-temps.
      if (found === start) found = { ...next, values: [...start.values, ...next.values] };
    } catch (code) {
      error = describeFailure(String(code));
    }
    continuing = false;
  }

  function add(value: Value) {
    // Sans attendre : un second clic ne doit pas tomber sur la même valeur.
    if (found) found = { ...found, values: found.values.filter((other) => other.value !== value) };
    addCategory(layer.id, value);
  }

  /** Échap ferme cette liste, et elle seule. */
  function keydown(event: KeyboardEvent) {
    if (event.key !== 'Escape') return;
    event.stopPropagation();
    onclose();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions (Échap seulement) -->
<div class="values" role="group" aria-label={m.category_add_hint()} onkeydown={keydown}>
  <input
    type="text"
    autocomplete="off"
    spellcheck="false"
    placeholder={m.filter_search()}
    aria-label={m.filter_search()}
    bind:value={search}
    {@attach (input) => input.focus()}
  />
  {#if error}
    <p>{error}</p>
  {:else}
    <div class="list" onscroll={follow}>
      {#each found?.values ?? [] as { value, count } (JSON.stringify(value))}
        <button onclick={() => add(value)}>
          <span class="text">{value === null ? '' : formatValue(value)}</span>
          <span class="mono count">{count.toLocaleString(getLocale())}</span>
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .values {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
    margin-top: 6px;
    padding: 10px;
    background: var(--couleur-retrait);
  }

  input {
    height: 28px;
    padding: 0 9px;
    border: 1px solid var(--couleur-filet-fort);
    background: var(--couleur-surface);
    color: inherit;
    font: 400 13px var(--police-texte);
    user-select: text;
  }

  .list {
    max-height: 190px;
    overflow: auto;
    scrollbar-width: thin;
  }

  button {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 10px;
    width: 100%;
    padding: 5px 8px;
    font-size: 13px;
    text-align: left;
  }

  button:hover {
    background: var(--couleur-surface);
  }

  button:focus-visible {
    outline-offset: -2px;
  }

  .text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .count {
    color: var(--couleur-texte-2);
  }
</style>
