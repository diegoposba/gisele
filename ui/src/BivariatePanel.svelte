<script lang="ts">
  // Réglages d'une choroplèthe bivariée, dans la symbologie : chacun des deux nombres et ses classes,
  // puis la grille, sa palette et ses cases.
  import { Ahead } from './ahead.svelte';
  import {
    axisName,
    axisScale,
    axisTexts,
    cellColors,
    classMethods,
    crossBy,
    grids,
    hasCells,
    setAxisLimits,
    setGrid,
    shapeOf,
    SIDES,
    type Manner,
  } from './bivariate';
  import { inTurn, writer, type Measure } from './choropleth';
  import Diamond from './Diamond.svelte';
  import EntryRow, { type Part } from './EntryRow.svelte';
  import { describeFailure } from './feature.svelte';
  import Histogram from './Histogram.svelte';
  import { emptyLine, setPalette, type Line } from './legend';
  import type { Layer } from './layers';
  import MeasureField from './MeasureField.svelte';
  import MenuField from './MenuField.svelte';
  import type { Group } from './menus';
  import NameInput from './NameInput.svelte';
  import PaletteGrid from './PaletteGrid.svelte';
  import { m } from './paraglide/messages.js';
  import ValueField from './ValueField.svelte';

  let { layer }: { layer: Layer } = $props();

  const choices = grids();
  const id = $derived(layer.id);
  const bivariate = $derived(layer.bivariate);
  const crossing = $derived(layer.crossing);
  const palette = $derived(choices.find(({ id }) => id === bivariate?.palette) ?? choices[0]);
  const ahead = new Ahead(() => layer, 'bivariate');
  /** Choisis l'un après l'autre : la carte attend les deux. */
  let first = $derived.by<(Measure | null)[]>(() => {
    void id;
    return [null, null];
  });
  const measures = $derived<(Measure | null)[]>(
    bivariate ? bivariate.axes.map(({ field, divisor }) => ({ field, divisor })) : first,
  );

  let error = $state<string | null>(null);
  /** Case dont les couleurs sont dépliées. `null` : « Sans valeur ». */
  let open = $state<{ rank: number | null; part: Part } | null>(null);
  /** Limites que l'on déplace, le temps que Rust les rende. */
  let moved = $state.raw<{ axis: number; limits: number[] } | null>(null);

  const lines = $derived.by<Line[]>(() => {
    if (!bivariate || !hasCells(crossing)) return [];
    const [across, up] = axisTexts(bivariate, crossing);
    const usual = (rank: number) =>
      m.bivariate_ranges({
        first: across[rank % across.length],
        second: up[Math.floor(rank / across.length)],
      });
    return bivariate.items.map((entry, rank) => ahead.latest({ rank, entry, usual: usual(rank) }));
  });
  const empty = $derived(emptyLine(layer));
  const line = $derived(open && open.rank !== null ? lines[open.rank] : undefined);

  const send = inTurn(async (next: { axis: number; limits: number[] }) => {
    await setAxisLimits(layer.id, next.axis, next.limits);
    if (moved === next) moved = null;
  });
  const arrange = inTurn(async ({ side, manners }: { side: number; manners: Manner[] }) => {
    try {
      await setGrid(layer.id, side, manners);
      error = null;
    } catch (code) {
      error = describeFailure(String(code));
    }
  });

  function move(axis: number, limits: number[]) {
    moved = { axis, limits };
    void send(moved);
  }

  async function choose(axis: number, measure: Measure) {
    const next = measures.with(axis, measure);
    const both = next.filter((measure) => measure !== null);
    if (both.length < next.length) {
      first = next;
      return;
    }
    try {
      await crossBy(layer.id, both);
      first = [null, null];
      error = null;
      open = null;
    } catch (code) {
      error = describeFailure(String(code));
    }
  }

  /** Change la grille, ou la façon de classer un des deux nombres. */
  function rearrange(side: number, axis?: number, change?: Partial<Manner>) {
    const manners = bivariate!.axes.map(({ method, half, reversed }, i) => ({
      method,
      half,
      reversed,
      ...(i === axis && change),
    }));
    if (change?.reversed === undefined) open = null;
    void arrange({ side, manners });
  }

  const sizeText = (side: number) => `${side} × ${side}`;

  function sizes(): Group[] {
    const { side: current } = bivariate!;
    const item = (side: number) => ({
      text: sizeText(side),
      checked: side === current,
      run: () => rearrange(side),
    });
    return [{ items: SIDES.map(item) }];
  }

  function palettes(): Group[] {
    const [columns] = shapeOf(bivariate!);
    const items = choices.map((grid) => ({
      text: grid.name,
      grid: { colors: cellColors(bivariate!, grid), columns },
      checked: grid.id === palette.id,
      run: () => setPalette(layer.id, 'bivariate', grid.id, false),
    }));
    return [{ items }];
  }

  function methodChoices(axis: number): Group[] {
    const { side, axes } = bivariate!;
    const items = classMethods().map(({ method, text }) => ({
      text,
      checked: method === axes[axis].method,
      run: () => rearrange(side, axis, { method }),
    }));
    return [{ items }];
  }

  function steps(axis: number): Group[] {
    const { side, axes } = bivariate!;
    const items = [false, true].map((half) => ({
      text: half ? m.step_half() : m.step_whole(),
      checked: half === (axes[axis].half ?? false),
      run: () => rearrange(side, axis, { half }),
    }));
    return [{ items }];
  }

  /** Écrit une limite. Elle reste entre ses voisines. */
  function setLimit(axis: number, limits: number[], rank: number, value: number) {
    const [below, above] = [limits[rank - 1] ?? -Infinity, limits[rank + 1] ?? Infinity];
    if (value > below && value < above) move(axis, limits.with(rank, value));
  }

  function pick(rank: number) {
    open = open?.rank === rank ? null : { rank, part: 'color' };
  }
</script>

{#each measures as measure, i (i)}
  {const axis = $derived(bivariate?.axes[i])}
  {const spread = $derived(crossing?.axes?.[i])}
  {const limits = $derived(moved?.axis === i ? moved.limits : (axis?.limits ?? []))}
  <section aria-label={m.bivariate_field({ rank: i + 1 })}>
    <MeasureField
      {layer}
      label={m.bivariate_field({ rank: i + 1 })}
      {measure}
      onmeasure={(measure) => choose(i, measure)}
      onerror={(text) => (error = text)}
    />
    {#if bivariate && axis}
      <MenuField label={m.choropleth_method()} read={() => methodChoices(i)}>
        <span>{classMethods().find(({ method }) => method === axis.method)?.text}</span>
      </MenuField>
      {#if axis.method === 'deviation' && bivariate.side > 2}
        <MenuField label={m.choropleth_step()} read={() => steps(i)}>
          <span>{axis.half ? m.step_half() : m.step_whole()}</span>
        </MenuField>
      {/if}
      {#if spread?.range && spread.range[0] < spread.range[1]}
        {const { range, histogram } = $derived({ ...spread, range: spread.range })}
        {const write = $derived(writer([range[0], ...limits, range[1]]))}
        <div>
          <Histogram
            background={axisScale(bivariate, i, palette, limits, range)}
            grading={{ range, histogram }}
            {limits}
            onlimits={(limits) => move(i, limits)}
          >
            <div class="limits">
              <span>{write(range[0])}</span>
              {#each limits as limit, rank (rank)}
                <ValueField
                  label={m.histogram_limit({ rank: rank + 1 })}
                  text={write(limit)}
                  onvalue={(value) => setLimit(i, limits, rank, value)}
                />
              {/each}
              <span>{write(range[1])}</span>
            </div>
          </Histogram>
        </div>
      {/if}
      <label class="reverse">
        <input
          type="checkbox"
          checked={axis.reversed ?? false}
          onchange={({ currentTarget }) =>
            rearrange(bivariate.side, i, { reversed: currentTarget.checked })}
        />
        {m.palette_reverse()}
      </label>
    {/if}
  </section>
{/each}
{#if error || crossing?.found === false}
  <p class="error">{error ?? m.category_lost()}</p>
{/if}

{#if bivariate}
  <section>
    <MenuField label={m.bivariate_grid()} read={sizes}>
      <span>{sizeText(bivariate.side)}</span>
    </MenuField>
    <MenuField label={m.category_palette()} read={palettes}>
      <span class="palette">
        <PaletteGrid
          colors={cellColors(bivariate, palette)}
          columns={shapeOf(bivariate)[0]}
          size={24}
        />
        {palette.name}
      </span>
    </MenuField>
  </section>
{/if}

{#if bivariate && crossing}
  <div class="cells" role="group" aria-label={m.bivariate_cells()}>
    {#if hasCells(crossing)}
      <Diamond
        {bivariate}
        {crossing}
        entries={lines.map(({ entry }) => entry)}
        size={102}
        picked={open?.rank ?? null}
        onpick={pick}
      >
        {#snippet name(axis)}
          {const text = $derived(axisName(bivariate.axes[axis]))}
          <p class="axis" title={text}>{text}</p>
        {/snippet}
      </Diamond>
    {/if}
    {#if line}
      <EntryRow
        {line}
        legend={bivariate}
        kind={layer.kind}
        ready={cellColors(bivariate, palette)}
        part={open?.part}
        onpart={(part) => (open = part === undefined ? null : { rank: line.rank, part })}
        onchange={(part) => ahead.change(line, part)}
      >
        <span class="range">{line.usual}</span>
      </EntryRow>
    {/if}
    {#if empty}
      {const line = $derived(ahead.latest(empty))}
      <EntryRow
        {line}
        legend={bivariate}
        kind={layer.kind}
        ready={cellColors(bivariate, palette)}
        part={open?.rank === null ? open.part : undefined}
        onpart={(part) => (open = part === undefined ? null : { rank: null, part })}
        onchange={(part) => ahead.change(line, part)}
      >
        <NameInput
          label={m.category_name({ name: line.usual })}
          name={line.entry.name ?? null}
          usual={line.usual}
          onname={(name) => ahead.change(line, { name })}
        />
      </EntryRow>
    {/if}
  </div>
{/if}

<style>
  section {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 9px;
    padding: 9px 0 12px;
    font: 400 var(--texte-legende) var(--police-texte);
  }

  section + section {
    padding-top: 12px;
    border-top: 1px solid var(--couleur-filet);
  }

  .error {
    color: var(--couleur-alerte);
  }

  .palette {
    display: flex;
    align-items: center;
    gap: 9px;
  }

  .reverse {
    display: flex;
    align-items: center;
    justify-self: start;
    gap: 8px;
    margin-left: calc(var(--nom-largeur) + 10px);
    cursor: pointer;
  }

  .limits {
    display: flex;
    justify-content: space-between;
    padding-top: 9px;
    font: 400 12px/16px var(--police-texte);
    font-variant-numeric: tabular-nums;
    text-align: center;
  }

  .limits span {
    color: var(--couleur-texte-2);
  }

  .axis {
    overflow: hidden;
    line-height: 22px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .range {
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
</style>
