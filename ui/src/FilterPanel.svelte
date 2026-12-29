<script lang="ts">
  // Filtre d'une colonne, ouvert depuis son titre dans la table. Chaque choix s'applique aussitôt.
  import { untrack } from 'svelte';
  import CloseButton from './CloseButton.svelte';
  import { describeFailure, formatValue, type Value } from './feature.svelte';
  import { readColumn, setFilter, type ColumnSummary, type Rule } from './filters';
  import type { Layer } from './layers';
  import { PANEL_TOP } from './map';
  import { readNumber } from './numbers';
  import { m } from './paraglide/messages.js';
  import { getLocale } from './paraglide/runtime.js';
  import Segment from './Segment.svelte';

  type Props = {
    layer: Layer;
    column: string;
    /** Bouton qui l'ouvre : il décide lui-même quoi faire d'un clic. */
    opener: HTMLElement;
    /** Haut de la place disponible dans la fenêtre. */
    ceiling?: number;
    /** `refocus` : rendre le clavier au bouton. */
    onclose: (refocus: boolean) => void;
  };
  let { layer, column, opener, ceiling = PANEL_TOP, onclose }: Props = $props();

  const title = $props.id();
  const WIDTH = 288;
  const TALLEST = 420;
  /** Vide gardé au bord de la fenêtre, et entre le panneau et le bouton. */
  const [MARGIN, GAP] = [8, 6];
  /** Le temps de finir d'écrire. */
  const TYPING = 350;
  /** Hauteur d'une ligne de la liste, filet compris. */
  const ROW = 29;
  /** Lignes dessinées de part et d'autre de ce qui se voit. */
  const SPARE = 8;
  /** La suite de la liste se lit quand il en reste moins que cela à voir, en lignes. */
  const AHEAD = 100;

  /** Il s'ouvre du côté où il y a le plus de place : vers le haut quand la table est en bas. */
  const place = untrack(() => {
    const { left, top, bottom } = opener.getBoundingClientRect();
    const [above, below] = [top - GAP - ceiling, window.innerHeight - MARGIN - bottom - GAP];
    const up = above > below;
    return {
      left: Math.max(MARGIN, Math.min(left - MARGIN, window.innerWidth - WIDTH - MARGIN)),
      top: up ? null : bottom + GAP,
      bottom: up ? window.innerHeight - top + GAP : null,
      height: Math.min(up ? above : below, TALLEST),
    };
  });

  let box = $state<HTMLElement>();
  let list = $state<HTMLElement>();
  /** Partie visible de la liste : seules ces lignes sont dessinées. */
  let view = $state({ top: 0, height: 0 });
  /** Plus grande hauteur prise : il ne rétrécit pas pendant une recherche, sinon le champ se
   *  déroberait sous la souris. */
  let tallest = $state(0);
  let summary = $state.raw<ColumnSummary | null>(null);
  let error = $state<string | null>(null);
  let search = $state('');
  let ticked = $state.raw<Value[]>([]);
  /** Écarter les valeurs cochées, au lieu de les garder. */
  let exclude = $state(false);
  let bounds = $state({ min: '', max: '' });
  /** Choix pour les cases vides. `null` : gardées tant qu'il n'y a pas de limite. */
  let empty = $state<boolean | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;
  /** Recherche dont vient la liste. */
  let searched = '';
  /** La suite de la liste est demandée. */
  let continuing = false;

  const numbers = $derived({ min: readNumber(bounds.min), max: readNumber(bounds.max) });
  const bounded = $derived(numbers.min !== null || numbers.max !== null);
  const keepsEmpty = $derived(empty ?? !bounded);
  const filters = $derived(layer.filters);
  const applied = $derived(filters.find((filter) => filter.column === column) ?? null);
  /** Ce dont dépend la liste. Une case cochée ici n'y change rien : elle ne se relit pas. */
  const source = $derived(
    JSON.stringify([
      layer.id,
      layer.edition,
      layer.query,
      filters.filter((filter) => filter.column !== column),
    ]),
  );

  /** Valeurs cochées absentes de la liste, trop longue ou limitée par un autre filtre. */
  const extra = $derived.by(() => {
    if (search.trim() || !ticked.length) return [];
    const listed = new Set(summary?.values.map(({ value }) => key(value)));
    return ticked.filter((value) => value !== null && !listed.has(key(value)));
  });
  const entries = $derived.by(() => {
    if (!summary) return [];
    const blank = !search.trim() && (summary.empty > 0 || ticked.includes(null));
    return [
      ...(blank ? [{ value: null, count: summary.empty }] : []),
      ...extra.map((value) => ({ value, count: null })),
      ...summary.values,
    ];
  });

  const first = $derived(Math.max(0, Math.floor(view.top / ROW) - SPARE));
  const drawn = $derived(entries.slice(first, Math.ceil((view.top + view.height) / ROW) + SPARE));

  function key(value: Value): string {
    return JSON.stringify(value);
  }

  /** Écriture d'une condition, la même qu'elle vienne d'ici ou de Rust. */
  function written(rule: Rule | null): string {
    if (rule?.kind === 'values') return JSON.stringify([rule.values, rule.exclude]);
    return JSON.stringify(rule && [rule.min, rule.max, rule.empty]);
  }

  /** Conditions envoyées à Rust, qui les renvoie une à une. */
  let sent: string[] = [];

  function send(rule: Rule | null) {
    const text = written(rule);
    if (text === (sent.at(-1) ?? current)) return;
    sent.push(text);
    setFilter(layer.id, column, rule);
  }

  /** La couche change souvent sans que sa condition change : ce qui s'écrit ici doit alors rester. */
  const current = $derived(written(applied));

  // Un changement venu d'ailleurs, comme « Annuler », se voit ici aussi.
  $effect(() => {
    const echo = sent.indexOf(current);
    sent = echo < 0 ? [] : sent.slice(echo + 1);
    if (echo < 0) untrack(() => take(applied));
  });

  function take(rule: Rule | null) {
    ticked = rule?.kind === 'values' ? rule.values : [];
    if (rule?.kind === 'values') exclude = rule.exclude;
    const { min, max } = rule?.kind === 'range' ? rule : { min: null, max: null };
    bounds = {
      min: min === null ? '' : formatValue(min),
      max: max === null ? '' : formatValue(max),
    };
    const usual = min === null && max === null;
    empty = rule?.kind === 'range' && rule.empty !== usual ? rule.empty : null;
  }

  $effect(() => {
    void source;
    const wanted = search;
    let stale = false;
    const delay = setTimeout(
      () => {
        readColumn(layer.id, column, wanted).then(
          (found) => {
            if (!stale) [summary, error, searched] = [found, null, wanted];
          },
          (code) => {
            if (!stale) error = String(code);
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

  /** Ajoute la suite de la liste quand son bout approche. */
  async function follow() {
    const start = summary;
    const left = entries.length - (view.top + view.height) / ROW;
    if (continuing || !start?.more || left > AHEAD) return;
    continuing = true;
    try {
      const next = await readColumn(layer.id, column, searched, start.values.length);
      // Une autre liste a pu arriver entre-temps.
      if (summary === start) summary = { ...next, values: [...start.values, ...next.values] };
    } catch (code) {
      error = String(code);
    }
    continuing = false;
  }

  const nothing = $derived(!entries.length);
  // Une nouvelle recherche, ou une liste qui revient, se lit depuis le début.
  $effect(() => {
    void [search, nothing];
    list?.scrollTo(0, 0);
    view.top = 0;
  });

  // Ce qui vient d'être écrit s'applique même si le panneau se ferme aussitôt.
  $effect(() => () => {
    if (timer) limit();
  });

  const ready = $derived(summary !== null);
  $effect(() => {
    if (ready) untrack(() => box?.querySelector<HTMLElement>('input')?.focus());
  });

  function sendValues() {
    send(ticked.length ? { kind: 'values', values: ticked, exclude } : null);
  }

  function tick(value: Value, checked: boolean) {
    const rest = ticked.filter((other) => key(other) !== key(value));
    ticked = checked ? [...rest, value] : rest;
    sendValues();
  }

  function limit() {
    clearTimeout(timer);
    timer = undefined;
    const idle = !bounded && keepsEmpty;
    send(idle ? null : { kind: 'range', ...numbers, empty: keepsEmpty });
  }

  function isWrong(text: string): boolean {
    return text.trim() !== '' && readNumber(text) === null;
  }

  function type() {
    clearTimeout(timer);
    timer = setTimeout(limit, TYPING);
  }

  function clear() {
    clearTimeout(timer);
    timer = undefined;
    search = '';
    exclude = false;
    take(null);
    send(null);
  }

  /** Échap ferme ce panneau, et lui seul. */
  function escape(event: KeyboardEvent) {
    if (event.key !== 'Escape') return;
    event.preventDefault();
    event.stopPropagation();
    onclose(true);
  }

  function pointerdown({ target }: PointerEvent) {
    if (!box?.contains(target as Node) && !opener.contains(target as Node)) onclose(false);
  }
</script>

<svelte:window
  onkeydowncapture={escape}
  onpointerdowncapture={pointerdown}
  onresize={() => onclose(false)}
/>

<section
  class="panel"
  aria-labelledby={title}
  bind:this={box}
  bind:offsetHeight={null, (height) => (tallest = Math.max(tallest, height ?? 0))}
  style:width="{WIDTH}px"
  style:left="{place.left}px"
  style:top={place.top === null ? null : `${place.top}px`}
  style:bottom={place.bottom === null ? null : `${place.bottom}px`}
  style:min-height="{tallest}px"
  style:max-height="{place.height}px"
>
  <header>
    <h3 id={title} title={column}>{column}</h3>
    <CloseButton onclose={() => onclose(true)} />
  </header>
  {#if error}
    <p>{describeFailure(error)}</p>
  {:else if !summary}
    <p class="detail">{m.filter_reading()}</p>
  {:else if summary.numeric}
    <div class="bounds">
      {#each ['min', 'max'] as const as side, i (side)}
        <label>
          {side === 'min' ? m.filter_min() : m.filter_max()}
          <input
            class="mono"
            type="text"
            inputmode="decimal"
            autocomplete="off"
            spellcheck="false"
            placeholder={summary.range ? formatValue(summary.range[i]) : ''}
            aria-invalid={isWrong(bounds[side])}
            bind:value={bounds[side]}
            oninput={type}
            onchange={limit}
          />
        </label>
      {/each}
    </div>
    {#if summary.empty || !keepsEmpty}
      <label class="entry alone">
        <input
          type="checkbox"
          checked={keepsEmpty}
          onchange={({ currentTarget: { checked } }) => {
            empty = checked === !bounded ? null : checked;
            limit();
          }}
        />
        <span>{m.filter_keep_empty()}</span>
        <span class="mono count">{summary.empty.toLocaleString(getLocale())}</span>
      </label>
    {/if}
  {:else}
    <div class="tools">
      <input
        class="search"
        type="text"
        autocomplete="off"
        spellcheck="false"
        placeholder={m.filter_search()}
        aria-label={m.filter_search()}
        bind:value={search}
      />
    </div>
    <div
      class="list"
      hidden={!entries.length}
      bind:this={list}
      bind:clientHeight={view.height}
      onscroll={({ currentTarget }) => {
        view.top = currentTarget.scrollTop;
        void follow();
      }}
    >
      <ul
        aria-label={column}
        style:height="{entries.length * ROW}px"
        style:padding-top="{first * ROW}px"
      >
        {#each drawn as { value, count }, i (key(value))}
          <li
            aria-posinset={first + i + 1}
            aria-setsize={summary.more ? -1 : entries.length}
            style:height="{ROW}px"
          >
            <label class="entry">
              <input
                type="checkbox"
                checked={ticked.some((other) => key(other) === key(value))}
                onchange={({ currentTarget: { checked } }) => tick(value, checked)}
              />
              {#if value === null}
                <span class="blank">{m.filter_empty()}</span>
              {:else}
                <span title={formatValue(value)}>{formatValue(value)}</span>
              {/if}
              {#if count !== null}
                <span class="mono count">{count.toLocaleString(getLocale())}</span>
              {/if}
            </label>
          </li>
        {/each}
      </ul>
    </div>
    {#if !entries.length}
      <p class="detail" role="status">{m.filter_none()}</p>
    {/if}
  {/if}
  <footer>
    {#if summary && !summary.numeric}
      <Segment
        label={m.filter_mode()}
        options={[
          { value: 'keep', text: m.filter_keep() },
          { value: 'exclude', text: m.filter_exclude() },
        ]}
        value={exclude ? 'exclude' : 'keep'}
        hint={m.filter_mode_hint()}
        onchoose={(mode) => {
          exclude = mode === 'exclude';
          sendValues();
        }}
      />
    {/if}
    <button class="button" disabled={!applied} onclick={clear}>{m.filter_clear()}</button>
  </footer>
</section>

<style>
  section {
    z-index: 3;
    display: flex;
    flex-direction: column;
    font-size: 13px;
    line-height: 18px;
  }

  header {
    display: flex;
    flex: none;
    gap: 8px;
    align-items: center;
    justify-content: space-between;
    padding: 8px 8px 6px 14px;
  }

  h3 {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  p {
    padding: 4px 14px 8px;
  }

  .bounds {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
    padding: 2px 14px 10px;
  }

  .bounds label {
    display: grid;
    gap: 3px;
    color: var(--couleur-texte-2);
  }

  .bounds input,
  .search {
    min-width: 0;
    padding: 5px 8px;
    border: 1px solid var(--couleur-filet-fort);
    background: var(--couleur-surface);
    color: var(--couleur-texte);
    font-size: 13px;
    line-height: 18px;
    user-select: text;
  }

  .bounds input {
    width: 100%;
    font-family: var(--police-mono);
  }

  .bounds input[aria-invalid='true'] {
    border-color: var(--couleur-erreur);
  }

  .search {
    font-family: var(--police-texte);
  }

  input::placeholder {
    color: var(--couleur-texte-2);
  }

  .tools {
    display: flex;
    flex: none;
    padding: 2px 14px 8px;
  }

  .search {
    width: 100%;
  }

  .list {
    flex: 1 1 auto;
    min-height: 56px;
    overflow: auto;
    border-top: 1px solid var(--couleur-filet);
    scrollbar-width: thin;
  }

  li {
    border-bottom: 1px solid var(--couleur-filet);
  }

  .entry {
    display: flex;
    gap: 9px;
    align-items: center;
    padding: 5px 14px;
    cursor: pointer;
  }

  .entry:hover {
    background: var(--couleur-retrait);
  }

  .alone {
    border-top: 1px solid var(--couleur-filet);
  }

  .entry > span:not(.count) {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .blank,
  .count {
    color: var(--couleur-texte-2);
  }

  p.detail {
    padding-top: 8px;
  }

  footer {
    display: flex;
    flex: none;
    align-items: center;
    margin-top: auto;
    padding: 10px 14px 14px;
    border-top: 1px solid var(--couleur-filet);
  }

  footer .button {
    margin-left: auto;
  }
</style>
