<script lang="ts">
  // Requête de la couche, au-dessus de la table. Un champ transparent, posé sur le même texte en
  // couleurs, et une liste de ce qui peut venir ensuite.
  import { untrack } from 'svelte';
  import { describeFailure } from './feature.svelte';
  import { readColumn, type ColumnSummary } from './filters';
  import Icon from './Icon.svelte';
  import type { Layer } from './layers';
  import { m } from './paraglide/messages.js';
  import {
    describeQueryError,
    drafts,
    locate,
    paint,
    propose,
    setQuery,
    type Proposal,
    type QueryError,
  } from './query';
  import QueryHelp from './QueryHelp.svelte';
  import type { Column } from './rows.svelte';

  type Props = {
    layer: Layer;
    columns: Column[];
    /** Haut de la place disponible dans la fenêtre. */
    ceiling: number;
  };
  let { layer, columns, ceiling }: Props = $props();

  const listId = $props.id();
  const TALLEST = 264;
  /** Vide gardé au bord de la fenêtre, et entre la liste et le texte. */
  const [MARGIN, GAP] = [8, 6];
  /** Le temps de finir d'écrire une valeur. */
  const TYPING = 80;
  /** Sans largeur : la dernière ligne garde sa hauteur même vide. */
  const NOTHING = '\u200b';

  let bar = $state<HTMLElement>();
  let mirror = $state<HTMLElement>();
  let area = $state<HTMLTextAreaElement>();
  let text = $state(untrack(() => drafts.get(layer.id) ?? layer.query ?? ''));
  let caret = $state(0);
  let error = $state.raw<QueryError | string | null>(null);
  /** La liste se montre pendant que l'on écrit, jusqu'à Échap ou Entrée. */
  let helping = $state(false);
  /** La fenêtre des opérateurs est ouverte. */
  let explaining = $state(false);
  /** Proposition choisie avec les flèches. */
  let chosen = $state<number | null>(null);
  /** Ce que contient la dernière colonne lue. */
  let found = $state.raw<{ column: string; summary: ColumnSummary } | null>(null);
  /** Dernière requête connue de la couche, et celle que l'on vient d'envoyer. */
  let known = untrack(() => layer.query);
  let sent: string | null | undefined;

  const written = $derived(text.trim() || null);
  const wrong = $derived(typeof error === 'object' ? error : null);
  const pieces = $derived([
    ...paint(text, columns),
    { text: NOTHING, start: text.length, kind: undefined },
  ]);
  const spot = $derived(helping ? locate(text, caret, columns) : null);
  /** Colonne dont il faut proposer les valeurs, et ce qu'elles doivent contenir. */
  const wanted = $derived.by(() => {
    if (spot?.expects !== 'value' || !spot.column) return null;
    const { name, numeric } = spot.column;
    // Des oui et des non : deux valeurs, que Rust ne connaît pas sous ces noms.
    const all = found?.column === name && typeof found.summary.values[0]?.value === 'boolean';
    return JSON.stringify([layer.edition, name, numeric || all ? '' : spot.typed]);
  });
  const summary = $derived(found?.column === spot?.column?.name ? found?.summary : null);
  const proposals = $derived(spot ? propose(spot, columns, summary) : []);
  const range = $derived(spot?.expects === 'value' && !proposals.length ? summary?.range : null);
  /** Sans flèche, Entrée finit le mot commencé ; s'il est déjà entier, elle applique la requête. */
  const active = $derived.by(() => {
    if (chosen !== null) return Math.min(chosen, proposals.length - 1);
    if (!spot?.begun || !proposals.length) return -1;
    const already = text.slice(spot.start, spot.end).toLowerCase();
    return proposals[0].insert.trim().toLowerCase() === already ? -1 : 0;
  });

  // Un changement venu d'ailleurs, comme « Annuler », se voit ici aussi.
  $effect(() => {
    const now = layer.query;
    if (now === known) return;
    known = now;
    const echo = now === sent;
    sent = undefined;
    if (!echo) untrack(() => replace(now ?? ''));
  });

  $effect(() => {
    if (!wanted) return;
    const [, column, search] = JSON.parse(wanted) as [number, string, string];
    let stale = false;
    const delay = setTimeout(
      () => {
        readColumn(layer.id, column, search, 0, true).then(
          (summary) => {
            if (!stale) found = { column, summary };
          },
          // Sans ses valeurs, la requête s'écrit quand même.
          () => {},
        );
      },
      search ? TYPING : 0,
    );
    return () => {
      stale = true;
      clearTimeout(delay);
    };
  });

  function replace(next: string) {
    text = next;
    error = null;
    helping = false;
    drafts.delete(layer.id);
  }

  function follow() {
    caret = area?.selectionStart ?? 0;
    chosen = null;
    helping = area?.selectionEnd === caret;
  }

  function input() {
    error = null;
    drafts.set(layer.id, text);
    follow();
  }

  async function send(query: string | null) {
    helping = false;
    error = null;
    if (query === layer.query) return;
    sent = query;
    const before = text;
    try {
      await setQuery(layer.id, query);
      if (text === before) drafts.delete(layer.id);
    } catch (refusal) {
      sent = undefined;
      if (text !== before) return;
      if (typeof refusal === 'string') error = refusal;
      else {
        // Rust a reçu la requête sans les espaces du début.
        const { start, end, ...rest } = refusal as QueryError;
        const shift = text.length - text.trimStart().length;
        error = { ...rest, start: start + shift, end: end + shift };
      }
    }
  }

  function clear() {
    replace('');
    void send(null);
    area?.focus();
  }

  /** Écrit une proposition. Passer par le navigateur garde « Annuler » dans le champ. */
  function accept({ insert, back = 0 }: Proposal) {
    if (!area || !spot) return;
    let { start, end } = spot;
    const glued = start === caret && /[^\s(]$/.test(text.slice(0, start)) && !/^[,)]/.test(insert);
    if (insert.endsWith(' ') && text[end] === ' ') end++;
    area.focus();
    area.setSelectionRange(start, end);
    document.execCommand('insertText', false, glued ? ` ${insert}` : insert);
    const at = area.selectionStart - back;
    area.setSelectionRange(at, at);
    follow();
  }

  function keydown(event: KeyboardEvent) {
    if (event.isComposing) return;
    const open = proposals.length > 0;
    const proposal = proposals[active];
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (step && open) {
      const count = proposals.length;
      chosen = active < 0 && step < 0 ? count - 1 : (active + step + count) % count;
    } else if (event.key === 'Tab' && !event.shiftKey && proposal) accept(proposal);
    else if (event.key === 'Enter' && !event.shiftKey) {
      if (proposal) accept(proposal);
      else void send(written);
    } else if (event.key === 'Escape' && (open || range)) {
      // Échap ferme la liste, et elle seule.
      event.stopPropagation();
      helping = false;
    } else return;
    event.preventDefault();
  }

  /** Place d'un caractère dans la fenêtre. */
  function boxAt(offset: number): DOMRect {
    const range = document.createRange();
    const walker = document.createTreeWalker(mirror!, NodeFilter.SHOW_TEXT);
    let left = offset;
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const { length } = node as Text;
      if (left < length) {
        range.setStart(node, left);
        range.setEnd(node, left + 1);
        return range.getClientRects()[0] ?? range.getBoundingClientRect();
      }
      left -= length;
    }
    return mirror!.getBoundingClientRect();
  }

  /** Pose la liste sous ce que l'on écrit, ou au-dessus s'il y a plus de place. */
  function settle(list: HTMLElement) {
    void proposals;
    const at = boxAt(spot?.start ?? 0);
    const around = bar!.getBoundingClientRect();
    const [above, below] = [at.top - GAP - ceiling, window.innerHeight - MARGIN - at.bottom - GAP];
    const up = above > below;
    list.style.maxHeight = `${Math.min(up ? above : below, TALLEST)}px`;
    list.style.top = up ? '' : `${at.bottom + GAP - around.top}px`;
    list.style.bottom = up ? `${around.bottom - at.top + GAP}px` : '';
    const widest = around.width - list.offsetWidth - MARGIN;
    list.style.left = `${Math.max(MARGIN, Math.min(at.left - around.left - 12, widest))}px`;
  }

  function reveal(option: HTMLElement) {
    if (option.ariaSelected === 'true') option.scrollIntoView({ block: 'nearest' });
  }
</script>

<div class="bar" bind:this={bar}>
  <!-- Un clic laisse le clavier dans le champ : il y revient quand la fenêtre se ferme. -->
  <button
    class="help"
    aria-label={m.query_help()}
    aria-haspopup="dialog"
    onpointerdown={(event) => event.preventDefault()}
    onclick={() => (explaining = true)}
  >
    <Icon name="information" />
    <span class="tip" aria-hidden="true">{m.query_help()}</span>
  </button>
  <div class="field">
    <div class="sheet">
      <div class="mirror mono" aria-hidden="true" bind:this={mirror}>
        {#each pieces as { text, start, kind } (start)}
          <span
            class={[
              kind,
              { wrong: wrong && start < wrong.end && start + text.length > wrong.start },
            ]}
          >
            {text}
          </span>
        {/each}
      </div>
      <textarea
        class="mono"
        rows="1"
        autocomplete="off"
        autocapitalize="off"
        spellcheck="false"
        placeholder={m.query_placeholder()}
        aria-label={m.query()}
        aria-invalid={error !== null}
        aria-autocomplete="list"
        aria-controls={proposals.length ? listId : undefined}
        aria-activedescendant={active >= 0 ? `${listId}-${active}` : undefined}
        bind:this={area}
        bind:value={text}
        oninput={input}
        onclick={follow}
        onselect={follow}
        onfocus={follow}
        onblur={() => (helping = false)}
        onkeydown={keydown}
        onkeyup={({ key }) => /^(Arrow(Left|Right)|Home|End)$/.test(key) && follow()}></textarea>
    </div>
  </div>
  <button class="button" disabled={!text && !layer.query} onclick={clear}>
    {m.filter_clear()}
  </button>
  <button
    class="button main"
    disabled={written === layer.query}
    onclick={() => {
      void send(written);
      area?.focus();
    }}
  >
    {m.query_apply()}
  </button>
  {#if error}
    <p role="alert">
      {typeof error === 'string' ? describeFailure(error) : describeQueryError(error)}
    </p>
  {/if}
  {#if proposals.length}
    <ul id={listId} class="panel" role="listbox" aria-label={m.query_proposals()} {@attach settle}>
      {#each proposals as proposal, i (`${proposal.kind} ${proposal.text} ${proposal.detail}`)}
        {const isActive = $derived(i === active)}
        <!-- svelte-ignore a11y_click_events_have_key_events (le clavier reste dans le champ) -->
        <li
          id="{listId}-{i}"
          role="option"
          aria-selected={isActive}
          onpointerdown={(event) => event.preventDefault()}
          onclick={() => accept(proposal)}
          {@attach isActive ? reveal : undefined}
        >
          <span class={['mono', proposal.kind]}>{proposal.text}</span>
          {#if proposal.detail}
            <span
              class={['detail', { mono: proposal.kind === 'value' && spot?.expects === 'value' }]}
            >
              {proposal.detail}
            </span>
          {/if}
        </li>
      {/each}
    </ul>
  {:else if range}
    <p class="panel hint" {@attach settle}>
      {m.query_range({ min: String(range[0]), max: String(range[1]) })}
    </p>
  {/if}
</div>

{#if explaining}
  <QueryHelp onclose={() => (explaining = false)} />
{/if}

<style>
  .bar {
    position: relative;
    display: flex;
    flex: none;
    flex-wrap: wrap;
    gap: 8px;
    align-items: flex-start;
    /* La table agrandie a des marges plus larges. */
    padding: 8px var(--side, 16px);
    border-bottom: 1px solid var(--couleur-filet);
    font-size: 13px;
    line-height: 18px;
  }

  .help {
    position: relative;
    display: grid;
    flex: none;
    place-items: center;
    width: 30px;
    height: 30px;
    margin: 0 -4px 0 -5px;
    color: var(--couleur-texte-2);
  }

  .help:hover {
    background: var(--couleur-retrait);
    color: var(--couleur-texte);
  }

  .help .tip {
    top: calc(100% + 4px);
    left: 0;
  }

  .field {
    flex: 1 1 200px;
    max-height: 84px;
    overflow: auto;
    border: 1px solid var(--couleur-filet-fort);
    scrollbar-width: thin;
  }

  .field:focus-within {
    outline: 2px solid var(--couleur-accent-texte);
    outline-offset: -1px;
  }

  .sheet {
    position: relative;
  }

  /* Les deux textes se superposent : tout ce qui les place doit être identique. */
  .mirror,
  textarea {
    padding: 5px 8px;
    font-size: 12.1px;
    line-height: 18px;
    white-space: pre-wrap;
    overflow-wrap: break-word;
  }

  textarea {
    position: absolute;
    inset: 0;
    display: block;
    width: 100%;
    height: 100%;
    overflow: hidden;
    border: 0;
    outline: 0;
    background: none;
    color: transparent;
    caret-color: var(--couleur-texte);
    resize: none;
    user-select: text;
  }

  textarea::placeholder {
    color: var(--couleur-texte-2);
    font: 400 var(--texte-interface) var(--police-texte);
  }

  .column {
    color: var(--couleur-accent-texte);
  }

  .value {
    color: var(--couleur-succes);
  }

  .command {
    color: var(--couleur-texte-2);
  }

  .wrong {
    text-decoration: underline 2px var(--couleur-erreur);
    text-underline-offset: 3px;
  }

  .bar > p[role='alert'] {
    flex: 1 0 100%;
    color: var(--couleur-erreur);
  }

  ul,
  .hint {
    position: absolute;
    z-index: 3;
    max-width: calc(100% - 16px);
  }

  ul {
    min-width: 140px;
    overflow: auto;
    scrollbar-width: thin;
  }

  li {
    display: flex;
    gap: 18px;
    align-items: baseline;
    justify-content: space-between;
    padding: 5px 12px;
    cursor: pointer;
  }

  li:hover {
    background: var(--couleur-retrait);
  }

  li[aria-selected='true'] {
    background: var(--couleur-choix);
  }

  li span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: pre;
  }

  li .detail {
    flex: none;
  }

  .hint {
    padding: 6px 12px;
    color: var(--couleur-texte-2);
  }
</style>
