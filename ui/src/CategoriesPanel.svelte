<script lang="ts">
  // Réglages des catégories, dans la symbologie : le champ, la palette, puis chaque catégorie.
  import { tick, untrack } from 'svelte';
  import {
    linesFor,
    moved,
    palettes,
    readFields,
    setCategories,
    setPalette,
    sortBy,
    withEntry,
    type Categories,
    type Entry,
    type Line,
    type Part,
  } from './categories';
  import { toHex } from './color';
  import ColorCode from './ColorCode.svelte';
  import ColorChooser from './ColorChooser.svelte';
  import ContextMenu from './ContextMenu.svelte';
  import { describeFailure } from './feature.svelte';
  import Icon from './Icon.svelte';
  import type { Layer } from './layers';
  import NameInput from './NameInput.svelte';
  import OtherValues from './OtherValues.svelte';
  import { m } from './paraglide/messages.js';
  import { getLocale } from './paraglide/runtime.js';

  let { layer }: { layer: Layer } = $props();
  const id = $props.id();

  const choices = palettes();
  /** Hauteur d'une ligne de la liste. */
  const ROW = 30;

  /** Ce qui vient d'être envoyé à Rust : attendre sa réponse ferait reculer la couleur que l'on
   *  est en train de choisir. */
  let ahead = $state.raw<Categories | null>(null);
  const categories = $derived(ahead ?? layer.categories);
  const lines = $derived(categories ? linesFor(categories, layer.sorting) : []);
  const palette = $derived(choices.find((choice) => choice.id === categories?.palette));

  let error = $state<string | null>(null);
  let fields = $state.raw<string[]>([]);
  /** Place du menu des champs. */
  let menu = $state.raw<{ x: number; y: number } | null>(null);
  let opener = $state<HTMLElement>();
  /** Ligne dont le choix de couleur est déplié. */
  let open = $state<string | null>(null);
  /** La liste des valeurs d'« Autres » est dépliée. */
  let adding = $state(false);
  /** Ligne tenue par la souris, et son décalage. */
  let drag = $state<{ from: number; to: number; y: number; offset: number } | null>(null);

  $effect(() => {
    const now = JSON.stringify(layer.categories);
    if (now === untrack(() => JSON.stringify(ahead))) ahead = null;
  });
  // Rust a changé autre chose : l'annulation, par exemple.
  $effect(() => {
    void [layer.edition, layer.categories?.field, layer.categories?.items.length];
    ahead = null;
  });

  function send(next: Categories) {
    ahead = next;
    setCategories(layer.id, next);
  }

  function change(part: Part, entry: Partial<Entry>) {
    if (categories) send(withEntry(categories, part, entry));
  }

  function remove(part: number) {
    if (!categories) return;
    send({ ...categories, items: categories.items.filter((_, i) => i !== part) });
  }

  function paint(palette: string, reversed: boolean) {
    ahead = null;
    setPalette(layer.id, palette, reversed);
  }

  async function choose(field: string) {
    try {
      await sortBy(layer.id, field);
      error = null;
    } catch (code) {
      error = describeFailure(String(code));
    }
    ahead = null;
  }

  async function list() {
    const { left, bottom } = opener!.getBoundingClientRect();
    try {
      fields = (await readFields(layer.id)).map(({ name }) => name);
      menu = { x: left, y: bottom + 4 };
    } catch (code) {
      error = describeFailure(String(code));
    }
  }

  function hold(event: PointerEvent & { currentTarget: HTMLElement }, from: number) {
    if (event.button !== 0) return;
    open = null;
    event.currentTarget.setPointerCapture(event.pointerId);
    drag = { from, to: from, y: event.clientY, offset: 0 };
  }

  function follow(event: PointerEvent) {
    if (!drag || !categories) return;
    const last = categories.items.length - 1;
    const { from, y } = drag;
    const offset = Math.max(-from * ROW, Math.min(event.clientY - y, (last - from) * ROW));
    drag = { from, y, offset, to: from + Math.round(offset / ROW) };
  }

  function drop() {
    if (drag && categories && drag.to !== drag.from) send(moved(categories, drag.from, drag.to));
    drag = null;
  }

  /** Décalage d'une ligne pendant un déplacement. */
  function shift(part: Part): number {
    if (!drag || typeof part === 'string') return 0;
    const { from, to, offset } = drag;
    if (part === from) return offset;
    if (part > from && part <= to) return -ROW;
    return part < from && part >= to ? ROW : 0;
  }

  async function keydown(event: KeyboardEvent, line: Line) {
    const step = { ArrowUp: -1, ArrowDown: 1 }[event.key];
    if (event.key === 'Escape' && drag) {
      event.stopPropagation();
      drag = null;
    }
    const from = line.part;
    if (!step || !categories || typeof from === 'string') return;
    event.preventDefault();
    const to = from + step;
    if (to < 0 || to >= categories.items.length) return;
    const { currentTarget } = event;
    send(moved(categories, from, to));
    // Déplacer la ligne dans la page lui fait perdre le clavier.
    await tick();
    (currentTarget as HTMLElement | null)?.focus();
  }
</script>

<section aria-label={m.look_categories()}>
  <div class="row">
    <span class="label" id="{id}-field">{m.category_field()}</span>
    <button
      bind:this={opener}
      class="field"
      id="{id}-value"
      aria-labelledby="{id}-field {id}-value"
      aria-haspopup="menu"
      aria-expanded={menu !== null}
      onclick={list}
    >
      <span class={['text', { detail: !categories }]} title={categories?.field}>
        {categories?.field ?? m.join_choose()}
      </span>
      <Icon name="chevron-bas" size={14} />
    </button>
  </div>
  {#if error || layer.sorting?.found === false}
    <p class="error">{error ?? m.category_lost()}</p>
  {/if}
  {#if categories && palette}
    <div class="row">
      <span class="label" id="{id}-palette">{m.category_palette()}</span>
      <div class="palettes" role="group" aria-labelledby="{id}-palette">
        {#each choices as choice (choice.id)}
          <button
            class="palette"
            aria-label={choice.name}
            title={choice.name}
            aria-pressed={choice === palette}
            onclick={() => paint(choice.id, categories.reversed)}
          >
            {#each choice.colors as color, i (i)}
              <span style:background="rgb({color.join(' ')})"></span>
            {/each}
          </button>
        {/each}
      </div>
    </div>
    <label class="reverse">
      <input
        type="checkbox"
        checked={categories.reversed}
        onchange={(event) => paint(categories.palette, event.currentTarget.checked)}
      />
      {m.palette_reverse()}
    </label>
  {/if}
</section>

{#if categories && palette && layer.sorting?.found !== false}
  <section class="list" aria-label={m.category_list()}>
    {#each lines as line (line.key)}
      {const name = $derived(line.entry.name ?? line.usual)}
      {const ranked = $derived(typeof line.part === 'number' ? line.part : null)}
      <div
        class={[
          'line',
          {
            hidden: line.entry.hidden,
            moving: drag,
            held: ranked !== null && drag?.from === ranked,
          },
        ]}
        style:transform={shift(line.part) ? `translateY(${shift(line.part)}px)` : undefined}
      >
        {#if ranked !== null}
          <button
            class="handle"
            aria-label={m.category_move({ name })}
            aria-keyshortcuts="ArrowUp ArrowDown"
            onpointerdown={(event) => hold(event, ranked)}
            onpointermove={follow}
            onpointerup={drop}
            onpointercancel={() => (drag = null)}
            onkeydown={(event) => keydown(event, line)}
          >
            <Icon name="poignee" size={16} />
          </button>
        {/if}
        <button
          class="swatch"
          aria-label={m.color_of({ section: name, code: toHex(line.entry.color) })}
          aria-expanded={open === line.key}
          aria-controls="{id}-chooser"
          style:background="rgb({line.entry.color.join(' ')})"
          onclick={() => (open = open === line.key ? null : line.key)}
        ></button>
        <div class="name">
          <NameInput
            label={m.category_name({ name: line.usual })}
            name={line.entry.name}
            usual={line.usual}
            onname={(name) => change(line.part, { name })}
          />
        </div>
        {#if line.part === 'other' && layer.sorting}
          <span class="detail count">{layer.sorting.others.toLocaleString(getLocale())}</span>
        {/if}
        <button
          class="action eye"
          aria-label={line.entry.hidden ? m.category_show({ name }) : m.category_hide({ name })}
          title={line.entry.hidden ? m.layer_show() : m.layer_hide()}
          onclick={() => change(line.part, { hidden: !line.entry.hidden })}
        >
          <Icon name={line.entry.hidden ? 'oeil-barre' : 'oeil'} size={18} />
        </button>
        {#if ranked !== null}
          <button
            class="action"
            aria-label={m.category_remove({ name })}
            title={m.category_to_other()}
            onclick={() => remove(ranked)}
          >
            <Icon name="fermer" size={16} />
          </button>
        {/if}
      </div>
      {#if open === line.key}
        <ColorChooser
          id="{id}-chooser"
          label={name}
          color={line.entry.color}
          ready={palette.colors}
          oncolor={(color) => change(line.part, { color })}
        >
          <div class="code">
            <ColorCode
              label={m.color_code({ section: name })}
              color={line.entry.color}
              oncolor={(color) => change(line.part, { color })}
            />
          </div>
        </ColorChooser>
      {/if}
    {/each}
    {#if adding && layer.sorting?.others}
      <OtherValues {layer} onclose={() => (adding = false)} />
    {/if}
    <div class="buttons">
      {#if layer.sorting?.others}
        <button
          class="button"
          title={m.category_add_hint()}
          aria-expanded={adding}
          onclick={() => (adding = !adding)}
        >
          {m.category_add()}
        </button>
      {/if}
      <button
        class="button"
        title={m.category_redo_hint()}
        onclick={() => choose(categories.field)}
      >
        {m.category_redo()}
      </button>
    </div>
  </section>
{/if}

{#if menu}
  <ContextMenu
    label={m.category_field()}
    groups={[
      {
        items: fields.map((name) => ({
          text: name,
          checked: name === categories?.field,
          run: () => choose(name),
        })),
      },
    ]}
    {...menu}
    onclose={(refocus) => {
      menu = null;
      if (refocus) opener?.focus();
    }}
  />
{/if}

<style>
  section {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 9px;
    padding: 2px 0 12px;
    font: 400 var(--texte-legende) var(--police-texte);
  }

  .row {
    display: flex;
    gap: 10px;
  }

  .label {
    width: 62px;
    padding-top: 5px;
  }

  .field {
    display: flex;
    flex: 1;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-width: 0;
    height: 28px;
    padding: 0 7px 0 9px;
    border: 1px solid var(--couleur-filet-fort);
    font-size: 13px;
    text-align: left;
  }

  .field:hover {
    background: var(--couleur-retrait);
  }

  .text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .error {
    color: var(--couleur-alerte);
  }

  .palettes {
    display: grid;
    flex: 1;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }

  .palette {
    display: flex;
    height: 20px;
  }

  .palette span {
    flex: 1;
  }

  .palette:hover {
    outline: 1px solid var(--couleur-texte);
    outline-offset: 1px;
  }

  .palette[aria-pressed='true'] {
    outline: 2px solid var(--couleur-texte);
    outline-offset: 1px;
  }

  .palette:focus-visible {
    outline: 2px solid var(--couleur-accent-texte);
    outline-offset: 1px;
  }

  .reverse {
    display: flex;
    align-items: center;
    justify-self: start;
    gap: 8px;
    margin-left: 72px;
    cursor: pointer;
  }

  .list {
    gap: 0;
    padding-top: 8px;
    border-top: 1px solid var(--couleur-filet);
  }

  .line {
    position: relative;
    display: flex;
    align-items: center;
    height: 30px;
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

  .swatch {
    flex: none;
    width: 28px;
    height: 20px;
    box-shadow: inset 0 0 0 1px rgb(0 0 0 / 0.18);
  }

  .swatch:hover {
    outline: 1px solid var(--couleur-texte);
  }

  .name {
    flex: 1;
    min-width: 0;
    padding: 0 6px 0 10px;
    font-size: 13px;
  }

  .hidden .name {
    color: var(--couleur-texte-2);
  }

  .hidden .swatch {
    opacity: 0.3;
  }

  .count {
    padding-right: 4px;
  }

  .code {
    display: grid;
    height: 26px;
    border: 1px solid var(--couleur-filet-fort);
    background: var(--couleur-surface);
  }

  /* Au repos, la liste ne montre que ses couleurs et ses noms. */
  .action {
    display: grid;
    flex: none;
    place-items: center;
    width: 26px;
    height: 26px;
    color: var(--couleur-texte-2);
    opacity: 0;
  }

  .line:is(:hover, :focus-within) .action,
  .hidden .eye {
    opacity: 1;
  }

  .action:hover {
    background: var(--couleur-retrait);
    color: var(--couleur-texte);
  }

  .buttons {
    display: flex;
    gap: 8px;
    padding-top: 10px;
  }

  @media (prefers-reduced-motion: reduce) {
    .moving {
      transition: none;
    }
  }
</style>
