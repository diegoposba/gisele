<script lang="ts">
  // Couleurs d'un nombre, dans la symbologie : la méthode, la palette, puis la répartition des
  // valeurs et chaque classe. Pour une choroplèthe comme pour des hexagones.
  import { untrack, type Snippet } from 'svelte';
  import { Ahead } from './ahead.svelte';
  import {
    bounds,
    classLines,
    ends,
    inTurn,
    methods,
    ramps,
    scale,
    setClasses,
    setLimits,
    writer,
    type Grading,
    type Method,
    type Plan,
    type Shaded,
    type Shades,
  } from './choropleth';
  import EntryRow, { type Part } from './EntryRow.svelte';
  import { describeFailure } from './feature.svelte';
  import GradientBand from './GradientBand.svelte';
  import Histogram from './Histogram.svelte';
  import { drawnAs, emptyLine, setPalette } from './legend';
  import type { Layer } from './layers';
  import MenuField from './MenuField.svelte';
  import type { Group } from './menus';
  import NameInput from './NameInput.svelte';
  import PaletteBands from './PaletteBands.svelte';
  import { m } from './paraglide/messages.js';
  import RangeField from './RangeField.svelte';
  import { getLocale } from './paraglide/runtime.js';
  import ValueField from './ValueField.svelte';

  type Props = {
    layer: Layer;
    look: Shaded;
    label: string;
    /** `null` : le nombre reste à choisir. */
    shades: Shades | null;
    /** `null` : il se calcule. */
    grading: Grading | null;
    /** Ce qui empêche de le montrer. */
    error: string | null;
    /** Choix du nombre. */
    children: Snippet;
    /** Ce que compte une barre de l'histogramme. Sinon, des entités. */
    count?: (count: number) => string;
  };
  let {
    layer,
    look,
    label,
    shades,
    grading,
    error = $bindable(),
    children,
    count,
  }: Props = $props();

  const choices = ramps();
  const palette = $derived(choices.find(({ id }) => id === shades?.palette));
  const gradient = $derived(shades?.method === 'continuous');
  const ahead = new Ahead(
    () => layer,
    untrack(() => look),
  );
  const lines = $derived(shades && grading ? classLines(shades, grading) : []);
  const empty = $derived(emptyLine(layer, look));

  /** Ligne dont les couleurs sont dépliées. */
  let open = $state<{ rank: number | null; part: Part } | null>(null);
  /** Limites que l'on déplace, le temps que Rust les rende. */
  let moved = $state.raw<number[] | null>(null);
  const limits = $derived(moved ?? shades?.limits ?? []);
  const write = $derived(
    shades && grading ? writer(bounds(shades, grading)) : (value: number) => `${value}`,
  );
  /** Nombre de classes demandé. Attendre la réponse de Rust ferait reculer le curseur. */
  let classes = $derived.by(() => {
    void layer.edition;
    return shades?.classes ?? 5;
  });

  const send = inTurn(async (next: number[]) => {
    await setLimits(layer.id, look, next);
    if (moved === next) moved = null;
  });
  const plan = inTurn(async (next: Plan) => {
    try {
      await setClasses(layer.id, look, next);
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

  function replan(change: Partial<Plan>) {
    if (!shades) return;
    const { method, half } = shades;
    open = null;
    void plan({ method, classes, half, ...change });
  }

  /** Une palette telle que la carte s'en sert : ses classes, ou tout son dégradé. */
  function sample(id: string) {
    const colors = ends({ palette: id, reversed: shades!.reversed });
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
          run: () => setPalette(layer.id, look, id, shades!.reversed),
        })),
    });
    return [group(false), group(true)];
  }

  function methodChoices(): Group[] {
    const item = ({ method, text }: { method: Method; text: string }) => ({
      text,
      checked: method === shades?.method,
      run: () => replan({ method }),
    });
    return [{ items: methods().map(item) }];
  }

  function steps(): Group[] {
    const items = [false, true].map((half) => ({
      text: half ? m.step_half() : m.step_whole(),
      checked: half === (shades?.half ?? false),
      run: () => replan({ half }),
    }));
    return [{ items }];
  }
</script>

<section aria-label={label}>
  {@render children()}
  {#if shades && palette}
    <MenuField label={m.choropleth_method()} read={methodChoices}>
      <span>{methods().find(({ method }) => method === shades.method)?.text}</span>
    </MenuField>
    {#if shades.method === 'deviation'}
      <MenuField label={m.choropleth_step()} read={steps}>
        <span>{shades.half ? m.step_half() : m.step_whole()}</span>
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
        checked={shades.reversed}
        onchange={({ currentTarget }) =>
          setPalette(layer.id, look, palette.id, currentTarget.checked)}
      />
      {m.palette_reverse()}
    </label>
  {/if}
</section>

{#if shades && palette && grading?.found}
  {const { range, histogram } = $derived(grading)}
  {const { kind, outlines } = $derived(drawnAs(layer, shades))}
  <section class="spread" aria-label={m.choropleth_classes()}>
    {#if range && histogram && range[0] < range[1]}
      <Histogram
        background={scale(shades, limits, range)}
        {gradient}
        grading={{ range, histogram }}
        {limits}
        {count}
        onlimits={move}
      />
    {/if}
    <div class="lines">
      {#if gradient && range}
        <GradientBand colors={ends(shades)}>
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
          legend={outlines}
          {kind}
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
          legend={outlines}
          {kind}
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
