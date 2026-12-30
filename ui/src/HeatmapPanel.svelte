<script lang="ts">
  // Réglages d'une heatmap, dans la symbologie : ce que compte chaque entité, l'étendue des taches,
  // la palette. Les entités elles-mêmes se règlent dessous, une fois affichées.
  import { untrack } from 'svelte';
  import { describeFailure } from './feature.svelte';
  import {
    heatColors,
    heatPalettes,
    INTENSITY,
    METERS,
    otherUnit,
    PIXELS,
    setHeatWeight,
    setSpreading,
    weightName,
    type HeatPalette,
    type Spreading,
    type Weight,
  } from './heatmap';
  import type { Layer } from './layers';
  import { readFields, setPalette } from './legend';
  import MenuField from './MenuField.svelte';
  import type { Group } from './menus';
  import PaletteBands from './PaletteBands.svelte';
  import { m } from './paraglide/messages.js';
  import { getLocale } from './paraglide/runtime.js';
  import RangeField from './RangeField.svelte';
  import Segment from './Segment.svelte';

  let { layer }: { layer: Layer } = $props();

  const heatmap = $derived(layer.heatmap!);
  const { own, shared } = heatPalettes();
  const palette = $derived([...own, ...shared].find(({ id }) => id === heatmap.palette) ?? own[0]);
  // Attendre la réponse de Rust ferait reculer les curseurs : elle ne compte que si autre chose les
  // change, l'annulation par exemple.
  let spreading = $derived.by(() => {
    void layer.edition;
    return untrack(() => heatmap.spreading);
  });
  const [min, max] = $derived(spreading.metric ? METERS : PIXELS);
  /** Ce que contient la couche. */
  const words = $derived.by(() => {
    if (layer.kind === 'points') return { all: m.heatmap_points(), show: m.heatmap_dots() };
    if (layer.kind === 'polygons') return { all: m.heatmap_polygons(), show: m.size_ground() };
    return { all: m.heatmap_features(), show: m.heatmap_show() };
  });
  let error = $state<string | null>(null);

  function set(change: Partial<Spreading>) {
    spreading = { ...spreading, ...change };
    setSpreading(layer.id, spreading);
  }

  async function weights(): Promise<Group[]> {
    const fields = (await readFields(layer.id)).filter(({ numeric }) => numeric);
    const { weight } = heatmap;
    const known = typeof weight === 'object' ? weight?.field : null;
    const item = (text: string, next: Weight | null, checked: boolean) => ({
      text,
      checked,
      run: () => setHeatWeight(layer.id, next),
    });
    const area = item(m.heatmap_area(), 'area', weight === 'area');
    return [
      { items: [item(words.all, null, !weight), ...(layer.kind === 'points' ? [] : [area])] },
      { items: fields.map(({ name }) => item(name, { field: name }, name === known)) },
    ].filter(({ items }) => items.length > 0);
  }

  function palettes(): Group[] {
    const group = (all: HeatPalette[]) => ({
      items: all.map(({ id, name }) => ({
        text: name,
        bands: heatColors({ palette: id, reversed: heatmap.reversed }),
        checked: id === palette.id,
        run: () => setPalette(layer.id, 'heatmap', id, heatmap.reversed),
      })),
    });
    return [group(own), group(shared)];
  }

  const write = (value: number) => value.toLocaleString(getLocale());
</script>

<section aria-label={m.look_heatmap()}>
  <MenuField
    label={m.heatmap_weight()}
    read={weights}
    onerror={(code) => (error = describeFailure(code))}
  >
    <span title={weightName(heatmap.weight)}>{weightName(heatmap.weight) ?? words.all}</span>
  </MenuField>
  {#if error || layer.weighing?.found === false}
    <p class="error">{error ?? m.category_lost()}</p>
  {/if}
  <RangeField
    label={m.heatmap_radius()}
    value={spreading.radius}
    {min}
    {max}
    log={spreading.metric}
    text={write(spreading.radius)}
    onvalue={(radius) => set({ radius })}
  >
    <Segment
      compact
      label={m.heatmap_unit()}
      options={[
        { value: 'px', text: 'px' },
        { value: 'm', text: 'm' },
      ]}
      value={spreading.metric ? 'm' : 'px'}
      onchoose={async (unit) => {
        if ((unit === 'm') !== spreading.metric) set(await otherUnit(spreading));
      }}
    />
  </RangeField>
  <RangeField
    label={m.heatmap_intensity()}
    value={spreading.intensity}
    min={INTENSITY[0]}
    max={INTENSITY[1]}
    step={0.1}
    log
    text={write(spreading.intensity)}
    onvalue={(intensity) => set({ intensity })}
  />
  <MenuField label={m.category_palette()} read={palettes}>
    <span class="palette" title={palette.name}><PaletteBands colors={heatColors(heatmap)} /></span>
  </MenuField>
  <label class="indented">
    <input
      type="checkbox"
      checked={heatmap.reversed}
      onchange={({ currentTarget }) =>
        setPalette(layer.id, 'heatmap', palette.id, currentTarget.checked)}
    />
    {m.palette_reverse()}
  </label>
</section>
<section class="show" aria-label={words.show}>
  <label>
    <input
      type="checkbox"
      checked={spreading.shown}
      onchange={({ currentTarget }) => set({ shown: currentTarget.checked })}
    />
    {words.show}
  </label>
</section>

<style>
  section {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 9px;
    padding: 9px 0 12px;
    font: 400 var(--texte-legende) var(--police-texte);
  }

  .show {
    padding: 12px 0 0;
    border-top: 1px solid var(--couleur-filet);
  }

  .error {
    color: var(--couleur-alerte);
  }

  .palette {
    display: flex;
    flex: 1;
  }

  label {
    display: flex;
    align-items: center;
    justify-self: start;
    gap: 8px;
    cursor: pointer;
  }

  .indented {
    margin-left: calc(var(--nom-largeur) + 10px);
  }
</style>
