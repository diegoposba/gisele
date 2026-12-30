<script lang="ts">
  // Réglages des catégories, dans la symbologie : le champ, la palette, puis chaque catégorie.
  import { tick } from 'svelte';
  import { Ahead } from './ahead.svelte';
  import { moveCategory, palettes, sortBy } from './categories';
  import { CategoryLines } from './categoryLines.svelte';
  import EntryRow, { type Part } from './EntryRow.svelte';
  import { describeFailure } from './feature.svelte';
  import Icon from './Icon.svelte';
  import type { Layer } from './layers';
  import { drawnAs, emptyLine, readFields, setPalette, type Line } from './legend';
  import MenuField from './MenuField.svelte';
  import type { Group } from './menus';
  import NameInput from './NameInput.svelte';
  import PaletteBands from './PaletteBands.svelte';
  import { m } from './paraglide/messages.js';
  import { getLocale } from './paraglide/runtime.js';

  let { layer }: { layer: Layer } = $props();

  const choices = palettes();
  /** Hauteur d'une ligne de la liste. */
  const ROW = 30;
  /** La suite se lit quand il reste moins que cela à faire défiler, en pixels. */
  const AHEAD = 600;

  const categories = $derived(layer.categories);
  const palette = $derived(choices.find((choice) => choice.id === categories?.palette));
  const read = new CategoryLines(() => layer);
  const ahead = new Ahead(() => layer, 'categories');
  const lines = $derived(read.lines.map((line) => ahead.latest(line)));
  const empty = $derived.by(() => {
    const line = emptyLine(layer, 'categories');
    return line && ahead.latest(line);
  });

  let error = $state<string | null>(null);
  /** Ligne dont les couleurs sont dépliées. */
  let open = $state<{ rank: number | null; part: Part } | null>(null);
  let box = $state<HTMLElement>();
  /** Ligne tenue par la souris, et son décalage. */
  let drag = $state<{ from: number; to: number; y: number; offset: number } | null>(null);

  async function choose(field: string) {
    try {
      await sortBy(layer.id, field);
      error = null;
      open = null;
      read.search = '';
      read.fold();
    } catch (code) {
      error = describeFailure(String(code));
    }
  }

  async function fields(): Promise<Group[]> {
    const all = await readFields(layer.id);
    const items = all.map(({ name }) => ({
      text: name,
      checked: name === categories?.field,
      run: () => void choose(name),
    }));
    return [{ items }];
  }

  function fold() {
    read.fold();
    open = null;
  }

  function scroll({ currentTarget: list }: { currentTarget: HTMLElement }) {
    if (list.scrollHeight - list.scrollTop - list.clientHeight < AHEAD) read.more();
  }

  function hold(event: PointerEvent & { currentTarget: HTMLElement }, from: number) {
    if (event.button !== 0) return;
    open = null;
    event.currentTarget.setPointerCapture(event.pointerId);
    drag = { from, to: from, y: event.clientY + (box?.scrollTop ?? 0), offset: 0 };
  }

  function follow(event: PointerEvent) {
    if (!drag) return;
    const last = lines.length - 1;
    const { from, y } = drag;
    const at = event.clientY + (box?.scrollTop ?? 0) - y;
    const offset = Math.max(-from * ROW, Math.min(at, (last - from) * ROW));
    drag = { from, y, offset, to: from + Math.round(offset / ROW) };
  }

  function drop() {
    if (drag && drag.to !== drag.from) moveCategory(layer.id, drag.from, drag.to);
    drag = null;
  }

  /** Décalage d'une ligne pendant un déplacement. */
  function shift(place: number | null): number {
    if (!drag || place === null) return 0;
    const { from, to, offset } = drag;
    if (place === from) return offset;
    if (place > from && place <= to) return -ROW;
    return place < from && place >= to ? ROW : 0;
  }

  async function keydown(event: KeyboardEvent, from: number) {
    const step = { ArrowUp: -1, ArrowDown: 1 }[event.key];
    if (event.key === 'Escape' && drag) {
      event.stopPropagation();
      drag = null;
    }
    if (!step) return;
    event.preventDefault();
    const to = from + step;
    if (to < 0 || to >= lines.length) return;
    const handle = event.currentTarget as HTMLElement | null;
    moveCategory(layer.id, from, to);
    // Déplacer la ligne dans la page lui fait perdre le clavier.
    await tick();
    handle?.focus();
  }
</script>

<section aria-label={m.look_categories()}>
  <MenuField
    label={m.category_field()}
    read={fields}
    onerror={(code) => (error = describeFailure(code))}
  >
    <span class={{ detail: !categories }} title={categories?.field}>
      {categories?.field ?? m.join_choose()}
    </span>
  </MenuField>
  {#if error || layer.sorting?.found === false}
    <p class="error">{error ?? m.category_lost()}</p>
  {/if}
  {#if categories && palette}
    <MenuField
      label={m.category_palette()}
      read={() => {
        const items = choices.map(({ id, name, colors }) => ({
          text: name,
          bands: colors,
          checked: id === palette.id,
          run: () => setPalette(layer.id, 'categories', id, categories.reversed),
        }));
        return [{ items }];
      }}
    >
      <span class="palette" title={palette.name}>
        <PaletteBands colors={categories.reversed ? palette.colors.toReversed() : palette.colors} />
      </span>
    </MenuField>
    <label class="reverse">
      <input
        type="checkbox"
        checked={categories.reversed}
        onchange={({ currentTarget }) =>
          setPalette(layer.id, 'categories', palette.id, currentTarget.checked)}
      />
      {m.palette_reverse()}
    </label>
  {/if}
</section>

{#snippet row(line: Line, place: number | null)}
  {const name = $derived(line.entry.name ?? line.usual)}
  {const offset = $derived(shift(place))}
  {const { kind, outlines } = $derived(drawnAs(layer, categories!))}
  <div
    class={['place', { moving: drag, held: place !== null && drag?.from === place }]}
    style:transform={offset ? `translateY(${offset}px)` : undefined}
  >
    {#if place !== null && !read.searching}
      <button
        class="handle"
        aria-label={m.category_move({ name })}
        aria-keyshortcuts="ArrowUp ArrowDown"
        onpointerdown={(event) => hold(event, place)}
        onpointermove={follow}
        onpointerup={drop}
        onpointercancel={() => (drag = null)}
        onkeydown={(event) => keydown(event, place)}
      >
        <Icon name="poignee" size={16} />
      </button>
    {/if}
    <EntryRow
      {line}
      legend={outlines}
      {kind}
      ready={palette!.colors}
      part={open?.rank === line.rank ? open.part : undefined}
      onpart={(part) => (open = part === undefined ? null : { rank: line.rank, part })}
      onchange={(part) => ahead.change(line, part)}
    >
      <NameInput
        label={m.category_name({ name: line.usual })}
        name={line.entry.name ?? null}
        usual={line.usual}
        onname={(name) => ahead.change(line, { name })}
      />
    </EntryRow>
  </div>
{/snippet}

{#if categories && palette && layer.sorting?.found !== false}
  {const total = $derived(categories.count)}
  {const more = $derived(total - categories.first.length)}
  <section class="list" aria-label={m.category_list()}>
    {#if more > 0}
      <input
        class="search"
        type="text"
        autocomplete="off"
        spellcheck="false"
        placeholder={m.category_search({ count: total.toLocaleString(getLocale()) })}
        aria-label={m.category_search({ count: total.toLocaleString(getLocale()) })}
        bind:value={read.search}
        onkeydown={(event) => {
          if (event.key !== 'Escape' || !read.search) return;
          // Échap vide la recherche, sans fermer aussi le panneau.
          event.stopPropagation();
          read.search = '';
        }}
      />
    {/if}
    <div
      bind:this={box}
      class={['lines', { long: read.whole || read.searching }]}
      onscroll={scroll}
    >
      {#each lines as line, place (line.rank)}
        {@render row(line, place)}
      {:else}
        <p class="detail none">{m.category_none()}</p>
      {/each}
    </div>
    {#if empty && !read.searching}{@render row(empty, null)}{/if}
    {#if more > 0 && !read.searching}
      <button
        class={['fold', { open: read.whole }]}
        aria-expanded={read.whole}
        onclick={() => (read.whole ? fold() : (read.whole = true))}
      >
        <Icon name="chevron-bas" size={14} />
        {read.whole
          ? m.category_less()
          : m.category_more({ count: more.toLocaleString(getLocale()) })}
      </button>
    {/if}
  </section>
{/if}

<style>
  section {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 9px;
    padding: 9px 0 12px;
    font: 400 var(--texte-legende) var(--police-texte);
  }

  .error {
    color: var(--couleur-alerte);
  }

  .palette {
    display: flex;
    flex: 1;
  }

  .reverse {
    display: flex;
    align-items: center;
    justify-self: start;
    gap: 8px;
    margin-left: calc(var(--nom-largeur) + 10px);
    cursor: pointer;
  }

  .list {
    gap: 0;
    padding-top: 10px;
    border-top: 1px solid var(--couleur-filet);
  }

  .search {
    height: 28px;
    margin-bottom: 6px;
    padding: 0 9px;
    border: 1px solid var(--couleur-filet-fort);
    background: none;
    color: inherit;
    font: 400 13px var(--police-texte);
    user-select: text;
  }

  /* Dépliée, la liste défile à part : le reste des réglages ne part pas au loin. */
  .long {
    max-height: 390px;
    overflow: auto;
    scrollbar-width: thin;
  }

  .none {
    padding: 6px 0;
  }

  .place {
    position: relative;
    padding-left: 20px;
    background: var(--couleur-surface);
  }

  .moving {
    transition: transform 120ms ease-out;
  }

  .held {
    z-index: 1;
    box-shadow: var(--ombre-panneau);
    transition: none;
  }

  .handle {
    position: absolute;
    left: -3px;
    display: grid;
    place-items: center;
    width: 20px;
    height: 30px;
    color: var(--couleur-texte-2);
    cursor: grab;
    touch-action: none;
  }

  .held .handle {
    cursor: grabbing;
  }

  .fold {
    display: flex;
    align-items: center;
    justify-self: start;
    gap: 6px;
    height: 28px;
    color: var(--couleur-accent-texte);
  }

  .fold:hover {
    text-decoration: underline;
  }

  .fold.open :global(svg) {
    transform: rotate(180deg);
  }

  @media (prefers-reduced-motion: reduce) {
    .moving {
      transition: none;
    }
  }
</style>
