<script lang="ts">
  // Recherche et choix d'un système de coordonnées. Les flèches passent du champ à la liste.
  import { searchCrs, usualSystems, type CrsChoice } from './crs';
  import CrsList from './CrsList.svelte';
  import { m } from './paraglide/messages.js';

  type Props = {
    /** Systèmes proposés en premier. */
    likely: CrsChoice[];
    /** Code du système en cours. */
    current?: number;
    /** Le clavier commence par la recherche. */
    focus?: boolean;
    onpick: (crs: CrsChoice) => void;
  };
  let { likely, current, focus = false, onpick }: Props = $props();

  let query = $state('');
  /** Réponses à la recherche. `null` : rien n'est cherché. */
  let found = $state<CrsChoice[] | null>(null);
  let input = $state<HTMLElement>();
  let list = $state<HTMLElement>();

  const others = $derived(
    usualSystems().filter(({ code }) => !likely.some((crs) => crs.code === code)),
  );

  $effect(() => {
    const text = query.trim();
    if (!text) {
      found = null;
      return;
    }
    // Une réponse qui arrive après une nouvelle frappe ne compte plus.
    let late = false;
    void searchCrs(text).then((systems) => {
      if (!late) found = systems;
    });
    return () => (late = true);
  });

  function keydown(event: KeyboardEvent) {
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    const buttons = [...(list?.querySelectorAll<HTMLElement>('[data-crs]') ?? [])];
    if (step) {
      const rank = buttons.indexOf(document.activeElement as HTMLElement) + step;
      if (rank < 0) input?.focus();
      else buttons[Math.min(rank, buttons.length - 1)]?.focus();
      event.preventDefault();
    } else if (event.key === 'Enter' && event.target === input && found) {
      if (found[0]) onpick(found[0]);
    }
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions (les flèches passent du champ à la liste) -->
<div class="picker" onkeydown={keydown}>
  <input
    type="text"
    bind:this={input}
    bind:value={query}
    placeholder={m.crs_search()}
    aria-label={m.crs_search()}
    autocomplete="off"
    spellcheck="false"
    {@attach (input) => {
      if (focus) input.focus();
    }}
  />
  <div class="list" bind:this={list}>
    {#if found}
      <CrsList systems={found} {current} {onpick} />
      {#if !found.length}
        <p role="status">{m.crs_none()}</p>
      {/if}
    {:else}
      {#if likely.length}
        <CrsList title={m.crs_likely()} systems={likely} {current} {onpick} />
      {/if}
      <CrsList title={m.crs_usual()} systems={others} {current} {onpick} />
    {/if}
  </div>
</div>

<style>
  .picker {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  p {
    padding: 14px 22px;
    font: 400 var(--texte-interface) var(--police-texte);
  }

  input {
    margin: 0 22px 12px;
    padding: 6px 10px;
    border: 1px solid var(--couleur-filet-fort);
    background: var(--couleur-surface);
    color: inherit;
    font: 400 var(--texte-interface) var(--police-texte);
  }

  input::placeholder {
    color: var(--couleur-texte-2);
  }

  .list {
    flex: 1;
    min-height: 0;
    overflow: auto;
    scrollbar-width: thin;
  }
</style>
