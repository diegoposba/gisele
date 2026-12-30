<script lang="ts">
  // Choix d'un nombre : un champ, et au besoin ce qui le divise.
  import { measureName, type Divisor, type Measure } from './choropleth';
  import { describeFailure } from './feature.svelte';
  import type { Layer } from './layers';
  import { readFields } from './legend';
  import MenuField from './MenuField.svelte';
  import type { Group } from './menus';
  import { m } from './paraglide/messages.js';

  type Props = {
    layer: Layer;
    label: string;
    measure: Measure | null;
    onmeasure: (measure: Measure) => void;
    onerror: (text: string) => void;
  };
  let { layer, label, measure, onmeasure, onerror }: Props = $props();

  async function numbers(): Promise<string[]> {
    const all = await readFields(layer.id);
    return all.filter(({ numeric }) => numeric).map(({ name }) => name);
  }

  async function fields(): Promise<Group[]> {
    const names = await numbers();
    if (!names.length) return [{ items: [{ text: m.choropleth_no_number() }] }];
    const divisor = measure?.divisor;
    return [
      {
        items: names.map((field) => ({
          text: field,
          checked: field === measure?.field,
          run: () => onmeasure({ field, divisor }),
        })),
      },
    ];
  }

  async function divisors(): Promise<Group[]> {
    const { field, divisor: current } = measure!;
    const item = (text: string, divisor: Divisor | undefined, checked: boolean) => ({
      text,
      checked,
      run: () => onmeasure({ field, divisor }),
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
</script>

<MenuField {label} read={fields} onerror={(code) => onerror(describeFailure(code))}>
  <span class={{ detail: !measure }} title={measure?.field}>
    {measure?.field ?? m.join_choose()}
  </span>
</MenuField>
{#if measure}
  <MenuField
    label={m.choropleth_divisor()}
    read={divisors}
    onerror={(code) => onerror(describeFailure(code))}
  >
    <span class={{ detail: !measure.divisor }} title={measureName(measure)}>
      {#if !measure.divisor}{m.divisor_none()}
      {:else if measure.divisor === 'area'}{m.divisor_area()}
      {:else}{measure.divisor.field}{/if}
    </span>
  </MenuField>
{/if}
