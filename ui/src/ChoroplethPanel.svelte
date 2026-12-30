<script lang="ts">
  // Réglages d'une choroplèthe, dans la symbologie : le nombre, puis ses couleurs.
  import { gradeBy, type Measure } from './choropleth';
  import { describeFailure } from './feature.svelte';
  import type { Layer } from './layers';
  import MeasureField from './MeasureField.svelte';
  import { m } from './paraglide/messages.js';
  import ShadesPanel from './ShadesPanel.svelte';

  let { layer }: { layer: Layer } = $props();

  let error = $state<string | null>(null);

  async function choose(measure: Measure) {
    try {
      await gradeBy(layer.id, measure);
      error = null;
    } catch (code) {
      error = describeFailure(String(code));
    }
  }
</script>

<ShadesPanel
  {layer}
  look="choropleth"
  label={m.look_choropleth()}
  shades={layer.choropleth}
  grading={layer.grading}
  bind:error
>
  <MeasureField
    {layer}
    label={m.category_field()}
    measure={layer.choropleth}
    onmeasure={choose}
    onerror={(text) => (error = text)}
  />
  {#if error || layer.grading?.found === false}
    <p class="error">{error ?? m.category_lost()}</p>
  {/if}
</ShadesPanel>

<style>
  .error {
    color: var(--couleur-alerte);
  }
</style>
