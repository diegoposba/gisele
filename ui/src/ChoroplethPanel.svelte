<script lang="ts">
  // Réglages d'une choroplèthe, dans la symbologie : le nombre, la méthode, la palette, puis la
  // répartition des valeurs et chaque classe.
  import { Ahead } from './ahead.svelte';
  import {
    bounds,
    classLines,
    ends,
    gradeBy,
    inTurn,
    measureName,
    methods,
    ramps,
    setClasses,
    setLimits,
    writer,
    type Divisor,
    type Measure,
    type Method,
    type Plan,
  } from './choropleth';
  import EntryRow, { type Part } from './EntryRow.svelte';
  import { describeFailure } from './feature.svelte';
  import GradientBand from './GradientBand.svelte';
  import Histogram from './Histogram.svelte';
  import { emptyLine, readFields, setPalette } from './legend';
  import type { Layer } from './layers';
  import MenuField from './MenuField.svelte';
  import type { Group } from './menus';
  import NameInput from './NameInput.svelte';
  import PaletteBands from './PaletteBands.svelte';
  import { m } from './paraglide/messages.js';
  import RangeField from './RangeField.svelte';
  import { getLocale } from './paraglide/runtime.js';
  import ValueField from './ValueField.svelte';

  let { layer }: { layer: Layer } = $props();

  const choices = ramps();
  const choropleth = $derived(layer.choropleth);
  const grading = $derived(layer.grading);
  const palette = $derived(choices.find(({ id }) => id === choropleth?.palette));
  const gradient = $derived(choropleth?.method === 'continuous');
  const ahead = new Ahead(() => layer);
  const lines = $derived(choropleth && grading ? classLines(choropleth, grading) : []);
  const empty = $derived(emptyLine(layer));

  let error = $state<string | null>(null);
  /** Ligne dont les couleurs sont dépliées. */
  let open = $state<{ rank: number | null; part: Part } | null>(null);
  /** Limites que l'on déplace, le temps que Rust les rende. */
  let moved = $state.raw<number[] | null>(null);
  const limits = $derived(moved ?? choropleth?.limits ?? []);
  const write = $derived(
    choropleth && grading ? writer(bounds(choropleth, grading)) : (value: number) => `${value}`,
  );
  /** Nombre de classes demandé. Attendre la réponse de Rust ferait reculer le curseur. */
  let classes = $derived.by(() => {
    void layer.edition;
    return choropleth?.classes ?? 5;
  });

  const send = inTurn(async (next: number[]) => {
    await setLimits(layer.id, next);
    if (moved === next) moved = null;
  });
  const plan = inTurn(async (next: Plan) => {
    try {
      await setClasses(layer.id, next);
      error = null;
    } catch (code) {
      error = describeFailure(String(code));
    }
  });

  function move(next: number[]) {
    moved = next;
    void send(next);
  }

  /** Écrit une limite. Elle reste entre ses voisines. */
  function setLimit(rank: number, value: number) {
    const [below, above] = [limits[rank - 1] ?? -Infinity, limits[rank + 1] ?? Infinity];
    if (value > below && value < above) move(limits.with(rank, value));
  }

  async function choose(measure: Measure) {
    try {
      await gradeBy(layer.id, measure);
      error = null;
      open = null;
    } catch (code) {
      error = describeFailure(String(code));
    }
  }

  function replan(change: Partial<Plan>) {
    if (!choropleth) return;
    const { method, half } = choropleth;
    open = null;
    void plan({ method, classes, half, ...change });
  }

  async function numbers(): Promise<string[]> {
    const all = await readFields(layer.id);
    return all.filter(({ numeric }) => numeric).map(({ name }) => name);
  }

  async function fields(): Promise<Group[]> {
    const names = await numbers();
    if (!names.length) return [{ items: [{ text: m.choropleth_no_number() }] }];
    const divisor = choropleth?.divisor;
    return [
      {
        items: names.map((field) => ({
          text: field,
          checked: field === choropleth?.field,
          run: () => void choose({ field, divisor }),
        })),
      },
    ];
  }

  async function divisors(): Promise<Group[]> {
    const { field, divisor: current } = choropleth!;
    const item = (text: string, divisor: Divisor | undefined, checked: boolean) => ({
      text,
      checked,
      run: () => void choose({ field, divisor }),
    });
    const known = typeof current === 'object' ? current.field : null;
    const names = (await numbers()).filter((name) => name !== field);
    const flat = layer.kind === 'polygons' || layer.kind === 'mixed';
    return [
      {
        items: [
          item(m.divisor_none(), undefined, !current),
          ...(flat ? [item(m.divisor_area(), 'area', current === 'area')] : []),
        ],
      },
      { items: names.map((name) => item(name, { field: name }, name === known)) },
    ].filter(({ items }) => items.length > 0);
  }

  /** Une palette telle que la carte s'en sert : ses classes, ou tout son dégradé. */
  function sample(id: string) {
    const colors = ends({ palette: id, reversed: choropleth!.reversed });
    const count = lines.length;
    if (gradient || count < 2) return colors;
    const last = colors.length - 1;
    return lines.map((_, i) => colors[Math.round((i * last) / (count - 1))]);
  }

  function palettes(): Group[] {
    const group = (diverging: boolean) => ({
      items: choices
        .filter((ramp) => ramp.diverging === diverging)
        .map(({ id, name }) => ({
          text: name,
          bands: sample(id),
          checked: id === palette?.id,
          run: () => setPalette(layer.id, id, choropleth!.reversed),
        })),
    });
    return [group(false), group(true)];
  }

  function methodChoices(): Group[] {
    const item = ({ method, text }: { method: Method; text: string }) => ({
      text,
      checked: method === choropleth?.method,
      run: () => replan({ method }),
    });
    return [{ items: methods().map(item) }];
  }

  function steps(): Group[] {
    const items = [false, true].map((half) => ({
      text: half ? m.step_half() : m.step_whole(),
      checked: half === (choropleth?.half ?? false),
      run: () => replan({ half }),
    }));
    return [{ items }];
  }
</script>

<section aria-label={m.look_choropleth()}>
  <MenuField
    label={m.category_field()}
    read={fields}
    onerror={(code) => (error = describeFailure(code))}
  >
    <span class={{ detail: !choropleth }} title={choropleth?.field}>
      {choropleth?.field ?? m.join_choose()}
    </span>
  </MenuField>
  {#if choropleth}
    <MenuField
      label={m.choropleth_divisor()}
      read={divisors}
      onerror={(code) => (error = describeFailure(code))}
    >
      <span class={{ detail: !choropleth.divisor }} title={measureName(choropleth)}>
        {#if !choropleth.divisor}{m.divisor_none()}
        {:else if choropleth.divisor === 'area'}{m.divisor_area()}
        {:else}{choropleth.divisor.field}{/if}
      </span>
    </MenuField>
  {/if}
  {#if error || grading?.found === false}
    <p class="error">{error ?? m.category_lost()}</p>
  {/if}
  {#if choropleth && palette}
    <MenuField label={m.choropleth_method()} read={methodChoices}>
      <span>{methods().find(({ method }) => method === choropleth.method)?.text}</span>
    </MenuField>
    {#if choropleth.method === 'deviation'}
      <MenuField label={m.choropleth_step()} read={steps}>
        <span>{choropleth.half ? m.step_half() : m.step_whole()}</span>
      </MenuField>
    {:else if !gradient}
      <RangeField
        label={m.choropleth_classes()}
        value={classes}
        min={2}
        max={20}
        text={classes.toLocaleString(getLocale())}
        onvalue={(value) => {
          classes = value;
          replan({ classes: value });
        }}
      />
    {/if}
    <MenuField label={m.category_palette()} read={palettes}>
      <span class="palette" title={palette.name}><PaletteBands colors={sample(palette.id)} /></span>
    </MenuField>
    <label class="reverse">
      <input
        type="checkbox"
        checked={choropleth.reversed}
        onchange={(event) => setPalette(layer.id, palette.id, event.currentTarget.checked)}
      />
      {m.palette_reverse()}
    </label>
  {/if}
</section>

{#if choropleth && palette && grading?.found}
  {const { range, histogram } = $derived(grading)}
  <section class="spread" aria-label={m.choropleth_classes()}>
    {#if range && histogram && range[0] < range[1]}
      <Histogram {choropleth} grading={{ ...grading, range, histogram }} {limits} onlimits={move} />
    {/if}
    <div class="lines">
      {#if gradient && range}
        <GradientBand {choropleth}>
          {#each limits as limit, rank (rank)}
            <ValueField
              label={rank === 0
                ? m.gradient_low()
                : rank === limits.length - 1
                  ? m.gradient_high()
                  : m.gradient_middle()}
              text={write(limit)}
              onvalue={(value) => setLimit(rank, value)}
            />
          {/each}
        </GradientBand>
      {/if}
      {#each lines.map((line) => ahead.latest(line)) as line (line.rank)}
        {const rank = $derived(line.rank!)}
        <EntryRow
          {line}
          legend={choropleth}
          kind={layer.kind}
          ready={sample(palette.id)}
          part={open?.rank === rank ? open.part : undefined}
          onpart={(part) => (open = part === undefined ? null : { rank, part })}
          onchange={(part) => ahead.change(line, part)}
        >
          <span class="range">
            {#if rank < limits.length && !/^[≤>]/.test(line.usual)}
              {m.class_from({ from: write(rank === 0 ? range![0] : limits[rank - 1]) })}
              <ValueField
                label={m.class_limit({ name: line.usual })}
                text={write(limits[rank])}
                onvalue={(value) => setLimit(rank, value)}
              />
            {:else}
              {line.usual}
            {/if}
          </span>
        </EntryRow>
      {/each}
      {#if empty}
        {const line = $derived(ahead.latest(empty))}
        <EntryRow
          {line}
          legend={choropleth}
          kind={layer.kind}
          ready={sample(palette.id)}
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

  .spread {
    gap: 0;
    padding-top: 6px;
    border-top: 1px solid var(--couleur-filet);
  }

  .lines {
    padding-top: 8px;
  }

  .range {
    display: flex;
    gap: 0.6ch;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
</style>
