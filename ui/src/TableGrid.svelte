<script lang="ts">
  // Rangées de la table d'attributs. Seules celles qui se voient existent dans la page, posées sur
  // une feuille qui ne bouge pas : rien ne clignote, même en faisant défiler très vite.
  import { untrack } from 'svelte';
  import { formatValue } from './feature.svelte';
  import Icon from './Icon.svelte';
  import { m } from './paraglide/messages.js';
  import { getLocale } from './paraglide/runtime.js';
  import {
    GUTTER,
    NARROWEST,
    PADDING,
    textWidth,
    WIDEST,
    type Rows,
    type Sort,
  } from './rows.svelte';

  type Props = {
    label: string;
    rows: Rows;
    /** Nombre d'entités de la couche, pour la place des numéros. */
    total: number;
    /** Largeur de chaque colonne, par son nom : celle qui montre tout, et celle choisie à la main. */
    widths: Record<string, { whole: number; chosen?: number }>;
    /** Entité choisie, par son rang dans la couche. */
    chosen: number | null;
    /** Sa place dans la table. Une nouvelle réponse la ramène sous les yeux. */
    found: { position: number | null } | null;
    /** Ce que dit la table quand elle n'a aucune rangée. */
    empty: string;
    sort: Sort | undefined;
    /** Colonnes qui ont un filtre, et celle dont le filtre est ouvert. */
    filtered: string[];
    filtering: string | null;
    onchoose: (feature: number, zoom: boolean) => void;
    onsort: (column: string) => void;
    /** `opener` : bouton du filtre, dans le titre de la colonne. */
    onfilter: (column: string, opener: HTMLElement) => void;
  };
  let {
    label,
    rows,
    total,
    widths,
    chosen,
    found,
    empty,
    sort,
    filtered,
    filtering,
    onchoose,
    onsort,
    onfilter,
  }: Props = $props();

  const id = $props.id();
  const ROW = 28;
  const HEAD = 30;
  /** Les navigateurs ne savent pas dessiner beaucoup plus haut. Au-delà, le défilement saute des
      rangées, que les flèches du clavier atteignent toujours. */
  const TALLEST = 30_000_000;
  /** Largeur d'une grande lettre : un texte plus court tient sûrement dans sa cellule. */
  const LETTER = 9;
  /** Rangées lues d'avance, de chaque côté. */
  const AHEAD = 60;
  /** Une colonne plus large ne prend que la place laissée par les autres. */
  const WIDE = 300;

  let scroller = $state<HTMLElement>();
  let width = $state(0);
  let height = $state(0);
  let left = $state(0);
  let top = $state(0);

  const room = $derived(Math.max(height - HEAD, 0));
  const tall = $derived(rows.count * ROW);
  const sheet = $derived(Math.min(tall, TALLEST));
  /** Pixels de rangées par pixel de défilement. */
  const pace = $derived(sheet > room ? (tall - room) / (sheet - room) : 1);
  const offset = $derived(top * pace);
  const first = $derived(Math.max(Math.floor(offset / ROW), 0));
  const positions = $derived.by(() => {
    const last = Math.min(Math.ceil((offset + room) / ROW), rows.count);
    return Array.from({ length: Math.max(last - first, 0) }, (_, i) => first + i);
  });

  const numberWidth = $derived(Math.ceil(textWidth(formatRank(total), 'mono')) + PADDING);
  /** Place de chaque colonne. */
  const columns = $derived.by(() => {
    const sizes = rows.columns.map(({ name }, rank) => {
      const { whole, chosen } = widths[name] ?? { whole: rows.fit(rank) };
      const size = chosen ?? Math.min(whole, WIDE);
      return { size, cut: chosen === undefined && whole > size ? whole - size : 0 };
    });
    // La place libre va aux colonnes coupées.
    const free = width - numberWidth - sizes.reduce((sum, { size }) => sum + size, 0);
    const share = Math.max(free / sizes.filter(({ cut }) => cut).length, 0);
    let start = 0;
    return rows.columns.map((column, rank) => {
      const size = sizes[rank].size + Math.min(sizes[rank].cut, Math.floor(share));
      start += size;
      return { ...column, rank, start: start - size, size };
    });
  });
  const wide = $derived(columns.reduce((sum, { size }) => sum + size, 0));
  /** Une couche peut avoir des centaines de colonnes : seules celles qui se voient comptent. */
  const seen = $derived(
    columns.filter(
      ({ start, size }) => start + size > left && start < left + Math.max(width - numberWidth, 0),
    ),
  );

  $effect(() => {
    void rows.need(first - AHEAD, first + positions.length + AHEAD);
  });

  // Rangées ou filtrées autrement, les rangées reprennent du début.
  const order = $derived(rows.order);
  $effect(() => {
    void order;
    untrack(() => scroller?.scrollTo({ top: 0 }));
  });

  $effect(() => {
    const position = found?.position ?? null;
    if (position !== null) untrack(() => reveal(position));
  });

  /** `bind:clientWidth` ne voit pas une barre de défilement apparaître : la feuille dépasserait. */
  function measure(element: HTMLElement) {
    const read = () => ([width, height] = [element.clientWidth, element.clientHeight]);
    const observer = new ResizeObserver(read);
    observer.observe(element);
    read();
    return () => observer.disconnect();
  }

  function formatRank(rank: number): string {
    return rank.toLocaleString(getLocale());
  }

  /** Fait défiler juste ce qu'il faut. Une rangée lointaine arrive au milieu. */
  function reveal(position: number) {
    if (!scroller) return;
    const [start, end] = [position * ROW, (position + 1) * ROW];
    if (start >= offset && end <= offset + room) return;
    const near = start >= offset - room && end <= offset + 2 * room;
    const middle = start - (room - ROW) / 2;
    scroller.scrollTop = (near ? (start < offset ? start : end - room) : middle) / pace;
  }

  function choose(event: MouseEvent, zoom: boolean) {
    const row = (event.target as HTMLElement).closest<HTMLElement>('[data-position]');
    const feature = row && rows.featureAt(Number(row.dataset.position));
    if (feature != null) onchoose(feature, zoom);
  }

  function keydown(event: KeyboardEvent) {
    // Entrée et Espace appartiennent aux boutons des titres.
    const button = (event.target as HTMLElement).closest('button');
    if (button && [' ', 'Enter'].includes(event.key)) return;
    const page = Math.max(Math.floor(room / ROW) - 1, 1);
    const steps: Record<string, number> = {
      ArrowUp: -1,
      ArrowDown: 1,
      PageUp: -page,
      PageDown: page,
      Home: -rows.count,
      End: rows.count,
    };
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    if (event.key === 'Enter' && chosen !== null) onchoose(chosen, true);
    else if (event.key in steps) {
      const from = found?.position ?? first - 1;
      const next = Math.max(0, Math.min(from + steps[event.key], rows.count - 1));
      const feature = rows.featureAt(next);
      if (feature === undefined) reveal(next);
      else onchoose(feature, false);
    } else return;
    event.preventDefault();
    event.stopPropagation();
  }

  /** Tire le bord droit d'une colonne. */
  function drag(event: PointerEvent, name: string, size: number) {
    const handle = event.currentTarget as HTMLElement;
    const from = event.clientX;
    handle.setPointerCapture(event.pointerId);
    handle.onpointermove = ({ clientX }) => {
      const chosen = Math.max(NARROWEST, Math.min(size + clientX - from, WIDEST));
      widths[name] = { ...widths[name], chosen };
    };
    handle.onlostpointercapture = () => (handle.onpointermove = null);
  }
</script>

<div
  class="scroller"
  role="grid"
  tabindex="0"
  aria-label={label}
  aria-rowcount={rows.count + 1}
  aria-colcount={columns.length + 1}
  aria-activedescendant={found && positions.includes(found.position ?? -1)
    ? `${id}-${found.position}`
    : undefined}
  bind:this={scroller}
  {@attach measure}
  onscroll={() => {
    if (scroller) [left, top] = [scroller.scrollLeft, scroller.scrollTop];
  }}
  onclick={(event) => choose(event, false)}
  ondblclick={(event) => choose(event, true)}
  onkeydown={keydown}
>
  <div role="presentation" style:width="{numberWidth + wide}px" style:height="{HEAD + sheet}px">
    <div
      class="sheet"
      role="presentation"
      style:width="{width}px"
      style:height="{height}px"
      style:--number="{numberWidth}px"
      style:--gutter="{GUTTER}px"
      style:--left="{(seen[0]?.start ?? 0) - left}px"
    >
      <div class="row head" role="row" aria-rowindex={1}>
        <span class="number" role="columnheader" aria-colindex={1}>#</span>
        <span class="cells" role="presentation">
          <span class="slide" role="presentation">
            {#each seen as { name, numeric, rank, size } (rank)}
              {const sorted = $derived(sort?.column === name || undefined)}
              <span
                class={['cell', 'title', { numeric }]}
                role="columnheader"
                aria-colindex={rank + 2}
                aria-sort={sorted && (sort?.descending ? 'descending' : 'ascending')}
                style:width="{size}px"
              >
                <button
                  class="sort"
                  title={m.table_sort({ column: name })}
                  onclick={() => onsort(name)}
                >
                  <span>{name}</span>
                  {#if sorted}
                    <Icon
                      name={sort?.descending ? 'trier-decroissant' : 'trier-croissant'}
                      size={16}
                    />
                  {/if}
                </button>
                <button
                  class={['filter', { active: filtered.includes(name) }]}
                  aria-label={m.filter_column({ column: name })}
                  title={m.filter_column({ column: name })}
                  aria-haspopup="dialog"
                  aria-expanded={filtering === name}
                  onclick={(event) => onfilter(name, event.currentTarget)}
                >
                  <Icon name="filtrer" size={16} />
                </button>
                <span
                  class="edge"
                  role="presentation"
                  onpointerdown={(event) => drag(event, name, size)}
                  ondblclick={() =>
                    (widths[name] = { whole: rows.fit(rank), chosen: rows.fit(rank) })}
                ></span>
              </span>
            {/each}
          </span>
        </span>
      </div>
      <div class="body" role="presentation">
        <div role="presentation" style:transform="translateY({Math.round(first * ROW - offset)}px)">
          {#each positions as position, i (i)}
            {const row = $derived(rows.at(position))}
            <div
              class="row"
              role="row"
              id="{id}-{position}"
              data-position={position}
              aria-rowindex={position + 2}
              aria-selected={row !== undefined && row.feature === chosen}
            >
              <span class="number mono" role="rowheader" aria-colindex={1}>
                {row ? formatRank(row.feature + 1) : ''}
              </span>
              <span class="cells" role="presentation">
                <span class="slide" role="presentation">
                  {#each seen as { numeric, rank, size } (rank)}
                    {const value = $derived(row?.values[rank] ?? null)}
                    {const text = $derived(value === null ? '' : formatValue(value))}
                    {const inside = $derived(size - PADDING - (numeric ? GUTTER : 0))}
                    <span
                      class={['cell', { numeric, mono: numeric }]}
                      role="gridcell"
                      aria-colindex={rank + 2}
                      style:width="{size}px"
                      title={text.length > inside / LETTER ? text : undefined}
                    >
                      <span>{text}</span>
                    </span>
                  {/each}
                </span>
              </span>
            </div>
          {/each}
        </div>
      </div>
    </div>
  </div>
</div>

{#if !rows.count}
  <!-- Au milieu des rangées, quelle que soit la hauteur de ce qui précède la grille. -->
  <p class="empty" style:bottom="calc({room / 2}px - 9px)">{empty}</p>
{/if}

<style>
  .scroller {
    flex: 1;
    min-height: 0;
    overflow: auto;
    overscroll-behavior: contain;
    font-size: 13px;
    line-height: 18px;
  }

  .scroller:focus-visible {
    outline-offset: -2px;
  }

  .sheet {
    position: sticky;
    top: 0;
    left: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .body {
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }

  .row {
    display: flex;
    height: 28px;
    border-bottom: 1px solid var(--couleur-filet);
  }

  .head {
    flex: none;
    height: 30px;
    border-color: var(--couleur-filet-fort);
    font-weight: 600;
  }

  .body .row:hover {
    background: var(--couleur-retrait);
  }

  .body .row[aria-selected='true'] {
    background: var(--couleur-choix);
  }

  .number {
    flex: none;
    width: var(--number);
    padding: 0 11px;
    overflow: hidden;
    color: var(--couleur-texte-2);
    line-height: 28px;
    text-align: right;
    white-space: nowrap;
  }

  .cells {
    flex: 1;
    min-width: 0;
    overflow: hidden;
  }

  .slide {
    display: flex;
    transform: translateX(var(--left));
  }

  .cell {
    position: relative;
    flex: none;
    padding: 0 11px;
    line-height: 28px;
  }

  .cell:not(.title) > span:first-child {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .numeric {
    text-align: right;
  }

  .numeric:not(.title) {
    padding-right: calc(11px + var(--gutter));
  }

  .title {
    display: flex;
    align-items: center;
    height: 29px;
    padding: 0 5px 0 0;
  }

  .sort {
    display: flex;
    flex: 1;
    gap: 2px;
    align-items: center;
    min-width: 0;
    height: 100%;
    padding: 0 0 0 11px;
  }

  /* Le nom d'une colonne de nombres reste au-dessus de leurs derniers chiffres. */
  .numeric .sort {
    justify-content: flex-end;
    padding-right: 4px;
  }

  .sort > span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .sort > :global(svg) {
    color: var(--couleur-accent-texte);
  }

  .title:hover {
    background: var(--couleur-retrait);
  }

  .filter {
    display: grid;
    flex: none;
    place-items: center;
    width: 20px;
    height: 20px;
    color: var(--couleur-texte-2);
    opacity: 0;
  }

  /* Il se montre sous la souris, au clavier, et tant que la colonne est filtrée. */
  .title:hover .filter,
  .filter:is(:focus-visible, .active, [aria-expanded='true']) {
    opacity: 1;
  }

  .filter:is(:hover, [aria-expanded='true']) {
    background: var(--couleur-surface);
    color: var(--couleur-texte);
  }

  .filter.active {
    background: var(--couleur-accent);
    color: var(--couleur-sur-accent);
  }

  .title button:focus-visible {
    outline-offset: -2px;
  }

  /* Bord à tirer, plus large que le trait qui le montre. */
  .edge {
    position: absolute;
    top: 0;
    right: -4px;
    z-index: 1;
    width: 9px;
    height: 29px;
    cursor: col-resize;
    touch-action: none;
  }

  .edge::after {
    position: absolute;
    top: 7px;
    left: 4px;
    width: 1px;
    height: 15px;
    background: var(--couleur-filet);
    content: '';
  }

  .edge:hover::after {
    background: var(--couleur-accent-texte);
  }

  .empty {
    position: absolute;
    inset-inline: 16px;
    color: var(--couleur-texte-2);
    font-size: 13px;
    line-height: 18px;
    text-align: center;
    pointer-events: none;
  }
</style>
