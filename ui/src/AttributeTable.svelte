<script lang="ts">
  // Table d'attributs de la couche choisie : entre les panneaux, en bas de la carte, ou en grand au
  // milieu de la fenêtre. C'est le même élément dans les deux cas : il garde sa place et ses rangées.
  import { listen } from '@tauri-apps/api/event';
  import { untrack, type ComponentProps } from 'svelte';
  import { prefersReducedMotion } from 'svelte/motion';
  import { fly } from 'svelte/transition';
  import { chooseRow, describeFailure, feature, unselect } from './feature.svelte';
  import Icon from './Icon.svelte';
  import { describeContent, describeState, type Layer } from './layers';
  import { PANEL_TOP, type Zone } from './map';
  import Menu from './Menu.svelte';
  import type { Group } from './menus';
  import { m } from './paraglide/messages.js';
  import { getLocale } from './paraglide/runtime.js';
  import { Rows, surveyRows } from './rows.svelte';
  import Segment from './Segment.svelte';
  import { heightLimits, resize, table } from './table.svelte';
  import TableGrid from './TableGrid.svelte';

  type Props = {
    layer: Layer | undefined;
    /** Couches dont on peut montrer la table à la place. */
    choices: Group[];
    /** Sa place quand elle est en bas de la carte. */
    place: Zone;
    onclose: () => void;
  };
  let { layer, choices, place, onclose }: Props = $props();

  const title = $props.id();
  /** Le relevé des entités visibles attend que la carte s'arrête. */
  const SETTLE = 150;
  /** Vide gardé entre la liste des couches et le bord de la fenêtre, et entre elle et le titre. */
  const [MARGIN, GAP] = [12, 4];
  /** Pas du clavier pour la hauteur. */
  const STEP = 28;

  let windowHeight = $state(window.innerHeight);
  let dialog = $state<HTMLDialogElement>();
  let rows = $state.raw<Rows | null>(null);
  /** Largeurs des colonnes, couche par couche. */
  let widths = $state<Record<number, ComponentProps<typeof TableGrid>['widths']>>({});
  /** Place dans la table de l'entité choisie. */
  let found = $state.raw<{ position: number | null } | null>(null);
  let picker = $state<HTMLButtonElement>();
  /** Liste des couches ouverte : de quel côté du titre, avec quelle hauteur libre. */
  let picking = $state<{ up: boolean; room: number; focus?: 'current' } | null>(null);
  let turn = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;

  const [left, top, right, bottom] = $derived(place);
  const layerId = $derived(layer?.id);
  /** Où en est la lecture de la couche : la table se remplit quand elle finit. */
  const reading = $derived(layer?.state);
  /** Le fichier a été relu : ses entités ont pu changer. */
  const edition = $derived(layer?.edition);
  /** Une seule couche, déjà montrée : il n'y a rien à choisir. */
  const pickable = $derived(choices.some(({ items }) => items.some((item) => !item.checked)));
  const chosen = $derived(
    feature.hit?.layer === rows?.layer ? (feature.hit?.feature ?? null) : null,
  );
  const total = $derived.by(() => {
    if (layer?.state !== 'ready') return '';
    if (!table.onlySeen || rows?.layer !== layer.id) return describeContent(null, layer.features);
    const [seen, all] = [rows.count, layer.features].map((n) => n.toLocaleString(getLocale()));
    return m.table_seen_count({ seen, all });
  });

  /** Relit la table. L'ancienne reste affichée tant que la nouvelle n'est pas prête. */
  async function refresh() {
    clearTimeout(timer);
    const mine = ++turn;
    if (layer?.state !== 'ready') {
      rows = null;
      return;
    }
    const { id, features } = layer;
    widths[id] ??= {};
    const next = table.onlySeen ? await surveyRows(id) : new Rows(id, null, features);
    if (mine !== turn || !next) return;
    await next.need(0, 0);
    if (mine !== turn) return;
    // Une fois choisies, les largeurs ne changent plus quand la carte bouge.
    if (next.count) {
      next.columns.forEach(({ name }, rank) => (widths[id][name] ??= { whole: next.fit(rank) }));
    }
    rows = next;
  }

  function later() {
    clearTimeout(timer);
    timer = setTimeout(refresh, SETTLE);
  }

  $effect(() => {
    void [layerId, reading, edition, table.onlySeen];
    untrack(() => void refresh());
  });

  // Tout ce qui change la partie visible de la carte ou de la couche.
  $effect(() => {
    void [layer, left, top, right, bottom];
    untrack(() => table.onlySeen && later());
  });

  $effect(() => {
    if (!table.onlySeen) return;
    const off = listen('view-moved', later);
    return () => {
      clearTimeout(timer);
      void off.then((stop) => stop());
    };
  });

  $effect(() => {
    const [current, hit] = [rows, feature.hit];
    if (!current || !hit || hit.layer !== current.layer) {
      found = null;
      return;
    }
    let stale = false;
    void current.find(hit.feature).then((position) => {
      if (!stale) found = { position };
    });
    return () => (stale = true);
  });

  // Au milieu de la fenêtre, le reste attend, comme pour les autres fenêtres.
  $effect(() => {
    if (!dialog) return;
    const enlarged = table.enlarged;
    dialog.close();
    if (enlarged) dialog.showModal();
    else dialog.show();
    dialog.querySelector<HTMLElement>('[role="grid"]')?.focus({ preventScroll: true });
  });

  /** La liste s'ouvre du côté où il y a le plus de place : vers le haut quand la table est en bas. */
  function pick({ detail }: MouseEvent) {
    if (picking || !picker) {
      picking = null;
      return;
    }
    const { top, bottom } = picker.getBoundingClientRect();
    // En grand, la table passe devant la barre du haut.
    const above = top - GAP - (table.enlarged ? MARGIN : PANEL_TOP);
    const below = windowHeight - MARGIN - bottom - GAP;
    picking = {
      up: above > below,
      room: Math.max(above, below),
      focus: detail === 0 ? 'current' : undefined,
    };
  }

  function choose(feature: number, zoom: boolean) {
    if (!rows) return;
    void chooseRow({ layer: rows.layer, feature }, zoom);
    // En grand, la table cacherait l'entité sur laquelle on vient de zoomer.
    if (zoom) table.enlarged = false;
  }

  function close() {
    table.enlarged = false;
    onclose();
  }

  function keydown(event: KeyboardEvent) {
    if (event.key !== 'Escape') return;
    event.preventDefault();
    event.stopPropagation();
    if (table.enlarged) table.enlarged = false;
    else if (feature.chosen) unselect();
    else close();
  }

  function drag(event: PointerEvent) {
    const handle = event.currentTarget as HTMLElement;
    const from = event.clientY + bottom - top;
    handle.setPointerCapture(event.pointerId);
    handle.onpointermove = ({ clientY }) => resize(from - clientY, windowHeight);
    handle.onlostpointercapture = () => (handle.onpointermove = null);
  }

  function keyResize(event: KeyboardEvent) {
    const step = { ArrowUp: STEP, ArrowDown: -STEP }[event.key];
    if (!step) return;
    event.preventDefault();
    resize(bottom - top + step, windowHeight);
  }
</script>

<svelte:window bind:innerHeight={windowHeight} />

<!-- svelte-ignore a11y_no_noninteractive_element_interactions (un clic à côté la réduit, comme Échap) -->
<dialog
  class={['panel', { enlarged: table.enlarged }]}
  data-passing
  aria-labelledby={title}
  bind:this={dialog}
  style:left={table.enlarged ? null : `${left}px`}
  style:top={table.enlarged ? null : `${top}px`}
  style:width={table.enlarged ? null : `${right - left}px`}
  style:height={table.enlarged ? null : `${bottom - top}px`}
  onkeydown={keydown}
  oncancel={(event) => {
    event.preventDefault();
    table.enlarged = false;
  }}
  onclick={(event) => event.target === dialog && table.enlarged && (table.enlarged = false)}
  in:fly={{ y: prefersReducedMotion.current ? 0 : 24, duration: 160 }}
>
  <div class="content">
    {#if !table.enlarged}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (une séparation qui se déplace) -->
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <div
        class="handle"
        role="separator"
        tabindex="0"
        aria-orientation="horizontal"
        aria-label={m.table_height()}
        aria-valuemin={heightLimits(windowHeight)[0]}
        aria-valuemax={heightLimits(windowHeight)[1]}
        aria-valuenow={bottom - top}
        onpointerdown={drag}
        onkeydown={keyResize}
      ></div>
    {/if}
    <header>
      {#if layer}
        <span class="color" style:background="rgb({layer.style.color.join(' ')})"></span>
      {/if}
      <div class="name">
        <h2 id={title}>
          {#if pickable}
            <button
              bind:this={picker}
              title={m.table_change_layer()}
              aria-haspopup="menu"
              aria-expanded={picking !== null}
              onclick={pick}
            >
              <span class="text">{layer?.name ?? m.tool_table()}</span>
              <Icon name="chevron-bas" size={14} />
            </button>
          {:else}
            <span class="text" title={layer?.name}>{layer?.name ?? m.tool_table()}</span>
          {/if}
        </h2>
        {#if picking}
          <div class={['layers', { up: picking.up }]} style:--place="{picking.room}px">
            <Menu
              label={m.table_change_layer()}
              groups={choices}
              focus={picking.focus}
              opener={picker}
              onclose={(refocus) => {
                picking = null;
                if (refocus) picker?.focus();
              }}
            />
          </div>
        {/if}
      </div>
      <span class="detail" role="status">{total}</span>
      <span class="space"></span>
      {#if layer}
        <Segment
          label={m.table_scope()}
          options={[
            { value: 'all', text: m.table_all() },
            { value: 'seen', text: m.table_seen() },
          ]}
          value={table.onlySeen ? 'seen' : 'all'}
          hint={m.table_scope_hint()}
          onchoose={(scope) => (table.onlySeen = scope === 'seen')}
        />
      {/if}
      <button
        class="square"
        aria-label={table.enlarged ? m.table_reduce() : m.table_enlarge()}
        onclick={() => (table.enlarged = !table.enlarged)}
      >
        <Icon name={table.enlarged ? 'reduire' : 'agrandir'} />
        <span class="tip" aria-hidden="true">
          {table.enlarged ? m.table_reduce() : m.table_enlarge()}
        </span>
      </button>
      <button class="square" aria-label={m.close()} onclick={close}>
        <Icon name="fermer" />
        <span class="tip" aria-hidden="true">{m.close()}</span>
      </button>
    </header>
    {#if !layer}
      <p>{m.table_no_layer()}</p>
    {:else if layer.state !== 'ready'}
      <p>{describeState(layer.state)}</p>
    {:else if rows?.error}
      <p>{describeFailure(rows.error)}</p>
    {:else if rows && rows.layer === layer.id}
      {#if rows.count && !rows.columns.length}
        <p>{m.table_no_fields()}</p>
      {:else}
        {#key rows.layer}
          <TableGrid
            label={m.table_label({ layer: layer.name })}
            {rows}
            total={layer.features}
            widths={widths[layer.id]}
            {chosen}
            {found}
            onchoose={choose}
          />
        {/key}
      {/if}
    {/if}
  </div>
</dialog>

<style>
  dialog {
    margin: 0;
    padding: 0;
    border: 0;
    overflow: visible;
    color: inherit;
  }

  /* On voit encore un peu la carte tout autour. */
  .enlarged {
    inset: 0;
    width: calc(100vw - 112px);
    max-width: none;
    height: calc(100vh - 112px);
    max-height: none;
    margin: auto;
  }

  dialog::backdrop {
    background: oklch(0.25 0.035 45 / 0.28);
  }

  .content {
    position: relative;
    display: flex;
    flex-direction: column;
    height: 100%;
    container-type: inline-size;
  }

  .handle {
    position: absolute;
    top: -4px;
    right: 0;
    left: 0;
    height: 14px;
    cursor: ns-resize;
    touch-action: none;
  }

  .handle::after {
    position: absolute;
    top: 8px;
    left: calc(50% - 14px);
    width: 28px;
    height: 2px;
    background: var(--couleur-filet-fort);
    content: '';
  }

  .handle:focus-visible {
    outline-offset: -4px;
  }

  header {
    display: flex;
    flex: none;
    gap: 9px;
    align-items: center;
    padding: 14px 8px 8px 16px;
    border-bottom: 1px solid var(--couleur-filet);
  }

  .enlarged header {
    padding: 14px 12px 12px 22px;
  }

  .color {
    flex: none;
    width: 4px;
    height: 18px;
  }

  .name {
    position: relative;
    min-width: 60px;
  }

  h2 {
    display: flex;
    font-size: 20px;
    line-height: 25px;
  }

  h2 button {
    display: flex;
    gap: 7px;
    align-items: center;
    min-width: 0;
    margin: 0 -6px;
    padding: 2px 6px;
  }

  h2 button:is(:hover, [aria-expanded='true']) {
    background: var(--couleur-retrait);
  }

  .text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .layers {
    position: absolute;
    top: calc(100% + 4px);
    left: -6px;
    z-index: 2;
  }

  .up {
    top: auto;
    bottom: calc(100% + 4px);
  }

  .detail {
    flex: none;
    padding: 4px 0 0 4px;
  }

  .space {
    flex: 1;
  }

  .square {
    position: relative;
    display: grid;
    flex: none;
    place-items: center;
    width: 32px;
    height: 32px;
  }

  .square:hover {
    background: var(--couleur-retrait);
  }

  .square + .square {
    margin-left: -7px;
  }

  .tip {
    top: calc(100% + 4px);
    right: 0;
  }

  p {
    padding: 14px 16px;
    font-size: 13px;
  }

  @container (max-width: 470px) {
    .detail {
      display: none;
    }
  }
</style>
