<script lang="ts">
  // Réglages d'une heatmap, dans la symbologie : ce que compte chaque point, l'étendue des taches,
  // la palette. Les points eux-mêmes se règlent dessous, une fois affichés.
  import { untrack } from 'svelte';
  import { describeFailure } from './feature.svelte';
  import {
    heatColors,
    heatPalettes,
    INTENSITY,
    METERS,
    otherUnit,
    PIXELS,
    setHeatField,
    setSpreading,
    type HeatPalette,
    type Spreading,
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
  let error = $state<string | null>(null);

  function set(change: Partial<Spreading>) {
    spreading = { ...spreading, ...change };
    setSpreading(layer.id, spreading);
  }

  async function weights(): Promise<Group[]> {
    const fields = (await readFields(layer.id)).filter(({ numeric }) => numeric);
    const item = (text: string, field: string | null) => ({
      text,
      checked: field === heatmap.field,
      run: () => setHeatField(layer.id, field),
    });
    return [
      { items: [item(m.heatmap_points(), null)] },
      { items: fields.map(({ name }) => item(name, name)) },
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
    <span title={heatmap.field}>{heatmap.field ?? m.heatmap_points()}</span>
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
<section class="dots" aria-label={m.layer_points()}>
  <label>
    <input
      type="checkbox"
      checked={spreading.dots}
      onchange={({ currentTarget }) => set({ dots: currentTarget.checked })}
    />
    {m.heatmap_dots()}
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

  .dots {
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
