<script lang="ts">
  // Système de coordonnées d'une couche mal placée, ou d'un fichier qui n'indique pas le sien.
  import { invoke } from '@tauri-apps/api/core';
  import { searchCrs, usualSystems, withUsualName, type CrsChoice, type CrsHints } from './crs';
  import CrsList from './CrsList.svelte';
  import Dialog from './Dialog.svelte';
  import { m } from './paraglide/messages.js';

  type Props = {
    id: number;
    /** Explication, sous le titre. */
    text: string;
    dismissable?: boolean;
    onpick: (code: number) => void;
    onclose: () => void;
  };
  let { id, text, dismissable, onpick, onclose }: Props = $props();

  let hints = $state<CrsHints>({ current: null, suggested: [] });
  let query = $state('');
  /** Réponses à la recherche. `null` : rien n'est cherché. */
  let found = $state<CrsChoice[] | null>(null);
  let list = $state<HTMLElement>();

  const current = $derived(hints.current?.code);
  // Le système en cours en premier : on voit d'où l'on part.
  const likely = $derived(
    [hints.current, ...hints.suggested]
      .filter((crs, i, all) => crs && all.findIndex((other) => other?.code === crs.code) === i)
      .map((crs) => withUsualName(crs!)),
  );
  const others = $derived(
    usualSystems().filter(({ code }) => !likely.some((crs) => crs.code === code)),
  );

  $effect(() => {
    void invoke<CrsHints>('crs_hints', { id }).then((next) => (hints = next));
  });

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
      if (rank < 0) document.getElementById('crs-search')?.focus();
      else buttons[Math.min(rank, buttons.length - 1)]?.focus();
      event.preventDefault();
    } else if (event.key === 'Enter' && event.target instanceof HTMLInputElement && found) {
      if (found[0]) onpick(found[0].code);
    }
  }
</script>

<Dialog title={m.crs_title()} {dismissable} {onclose}>
  <!-- svelte-ignore a11y_no_static_element_interactions (les flèches passent du champ à la liste) -->
  <div class="content" onkeydown={keydown}>
    <p>{text}</p>
    <input
      id="crs-search"
      type="text"
      bind:value={query}
      placeholder={m.crs_search()}
      aria-label={m.crs_search()}
      autocomplete="off"
      spellcheck="false"
      {@attach (input) => input.focus()}
    />
    <div class="list" bind:this={list}>
      {#if found}
        <CrsList systems={found} {current} {onpick} />
        {#if !found.length}
          <p class="none" role="status">{m.crs_none()}</p>
        {/if}
      {:else}
        {#if likely.length}
          <CrsList title={m.crs_likely()} systems={likely} {current} {onpick} />
        {/if}
        <CrsList title={m.crs_usual()} systems={others} {current} {onpick} />
      {/if}
    </div>
  </div>
</Dialog>

<style>
  .content {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  p {
    padding: 0 22px 14px;
    font: 400 var(--texte-interface) var(--police-texte);
    overflow-wrap: anywhere;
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

  /* Hauteur fixe : la fenêtre ne saute pas pendant la recherche. */
  .list {
    height: 380px;
    min-height: 0;
    overflow: auto;
    scrollbar-width: thin;
  }

  .none {
    padding-top: 14px;
  }
</style>
