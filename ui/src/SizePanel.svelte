<script lang="ts">
  // Réglages d'une taille, dans la symbologie : le nombre, l'aspect des cercles ou des traits, leur
  // couleur, puis les polygones que l'on peut montrer dessous.
  import { untrack } from 'svelte';
  import { Ahead } from './ahead.svelte';
  import CategoriesPanel from './CategoriesPanel.svelte';
  import type { Measure } from './choropleth';
  import ChoroplethPanel from './ChoroplethPanel.svelte';
  import { defaultColors, type Rgb } from './color';
  import ColorField from './ColorField.svelte';
  import EntryRow, { type Part } from './EntryRow.svelte';
  import { describeFailure } from './feature.svelte';
  import { formatPercent, formatSize, type Layer } from './layers';
  import { emptyLine, outlineOf, setLegendOutline, type Line, type Look } from './legend';
  import MeasureField from './MeasureField.svelte';
  import MenuField from './MenuField.svelte';
  import NameInput from './NameInput.svelte';
  import { m } from './paraglide/messages.js';
  import RangeField from './RangeField.svelte';
  import { markOf, setScale, setSizeColor, signsOf, sizeBy, type Ground, type Scale } from './size';

  let { layer }: { layer: Layer } = $props();

  const size = $derived(layer.size);
  const mark = $derived(markOf(layer.kind));
  const ahead = new Ahead(() => layer, 'size');
  const empty = $derived(emptyLine(layer, 'size'));
  const signs = $derived(signsOf(layer.sizing));
  const ready = defaultColors();
  const hues: { text: string; look: Look }[] = [
    { text: m.size_plain(), look: 'simple' },
    { text: m.look_categories(), look: 'categories' },
    { text: m.look_choropleth(), look: 'choropleth' },
  ];

  // Attendre la réponse de Rust ferait reculer les curseurs : elle ne compte que si autre chose les
  // change, l'annulation par exemple.
  const chosen = $derived([layer.edition, size?.field, size?.divisor]);
  let scale = $derived.by(() => {
    void chosen;
    return untrack(() => size?.scale);
  });
  let ground = $derived.by(() => {
    void chosen;
    return untrack(() => size?.ground);
  });

  const lines = $derived<Line[]>(
    size ? signs.map((rank) => ({ rank, entry: size.items[rank], usual: '' })) : [],
  );
  /** Contour choisi à l'instant, pour la même raison. */
  let picked = $derived.by<Rgb | null>(() => {
    void [chosen, size?.sameOutline, size?.outline];
    return null;
  });

  let error = $state<string | null>(null);
  /** Couleur dont le choix est déplié : un rang de la légende, ou un contour. */
  let open = $state<number | 'ring' | 'ground' | 'outline' | null>(null);
  let part = $state<Part | undefined>(undefined);

  async function choose(measure: Measure) {
    try {
      await sizeBy(layer.id, measure);
      error = null;
    } catch (code) {
      error = describeFailure(String(code));
    }
  }

  function setMarks(change: Partial<Scale>) {
    scale = { ...scale!, ...change };
    setScale(layer.id, scale, ground!);
  }

  function setGround(change: Partial<Ground>) {
    ground = { ...ground!, ...change };
    setScale(layer.id, scale!, ground);
  }

  function toggle(key: typeof open) {
    open = open === key ? null : key;
  }
</script>

<section class="first" aria-label={m.look_size()}>
  <MeasureField
    {layer}
    label={m.category_field()}
    measure={size}
    onmeasure={choose}
    onerror={(text) => (error = text)}
  />
  {#if error || layer.sizing?.found === false}
    <p class="error">{error ?? m.category_lost()}</p>
  {/if}
</section>

{#if size && scale && ground && layer.sizing?.found}
  {const title = $derived(mark === 'lines' ? m.size_lines() : m.size_circles())}
  <section aria-label={title}>
    <h3>{title}</h3>
    {#if mark === 'points'}
      <RangeField
        label={m.size_largest()}
        value={scale.largest}
        min={10}
        max={150}
        text={formatSize(scale.largest)}
        onvalue={(largest) => setMarks({ largest })}
      />
    {/if}
    {#if layer.kind === 'lines' || layer.kind === 'mixed'}
      <RangeField
        label={m.size_widest()}
        value={scale.widest}
        min={1}
        max={40}
        step={0.5}
        text={formatSize(scale.widest)}
        onvalue={(widest) => setMarks({ widest })}
      />
    {/if}
    {#if mark === 'points'}
      <RangeField
        label={m.layer_opacity()}
        value={scale.opacity}
        max={100}
        text={formatPercent(scale.opacity)}
        onvalue={(opacity) => setMarks({ opacity })}
      />
    {/if}
    {#if empty}
      {const line = $derived(ahead.latest(empty))}
      <div>
        <EntryRow
          {line}
          legend={size}
          kind={mark}
          {ready}
          {part}
          onpart={(next) => (part = next)}
          onchange={(change) => ahead.change(line, change)}
        >
          <NameInput
            label={m.category_name({ name: line.usual })}
            name={line.entry.name ?? null}
            usual={line.usual}
            onname={(name) => ahead.change(line, { name })}
          />
        </EntryRow>
      </div>
    {/if}
  </section>
  <div class="colors">
    <h3>{m.style_color()}</h3>
    <MenuField
      label={m.look_label()}
      read={() => [
        {
          items: hues.map(({ text, look }) => ({
            text,
            checked: look === size.color,
            run: () => setSizeColor(layer.id, look),
          })),
        },
      ]}
    >
      <span>{hues.find(({ look }) => look === size.color)?.text}</span>
    </MenuField>
    {#if size.color === 'categories'}
      <CategoriesPanel {layer} />
    {:else if size.color === 'choropleth'}
      <ChoroplethPanel {layer} />
    {:else}
      {#each lines.map((line) => ahead.latest(line)) as line (line.rank)}
        {const label = $derived(line.rank ? m.size_below() : m.style_color())}
        <ColorField
          {label}
          section="{title}, {label}"
          color={line.entry.color}
          open={open === line.rank}
          ontoggle={() => toggle(line.rank)}
          oncolor={(color) => ahead.change(line, { color })}
        />
      {/each}
    {/if}
  </div>
  {#if mark === 'points'}
    {const outline = $derived(picked ?? outlineOf(ahead.latest(lines[0]).entry, size))}
    <section aria-label={m.style_outline()}>
      <h3>{m.style_outline()}</h3>
      {#if size.color !== 'simple'}
        <label class="show">
          <input
            type="checkbox"
            checked={size.sameOutline}
            onchange={({ currentTarget }) =>
              setLegendOutline(layer.id, 'size', currentTarget.checked, size.outline)}
          />
          {m.category_same_outline()}
        </label>
      {/if}
      {#if size.color === 'simple' || size.sameOutline}
        <ColorField
          label={m.style_color()}
          section={m.style_outline()}
          color={outline}
          open={open === 'ring'}
          matched={size.color === 'simple' ? !size.sameOutline : undefined}
          matchText={m.category_match()}
          ontoggle={() => toggle('ring')}
          oncolor={(color) => {
            picked = color;
            setLegendOutline(layer.id, 'size', true, color);
          }}
          onmatch={(matched) => setLegendOutline(layer.id, 'size', !matched, outline)}
        />
      {/if}
      <RangeField
        label={m.style_width()}
        value={scale.ringWidth}
        max={5}
        step={0.5}
        text={formatSize(scale.ringWidth)}
        onvalue={(ringWidth) => setMarks({ ringWidth })}
      />
    </section>
  {/if}
  {#if layer.kind === 'polygons' || layer.kind === 'mixed'}
    <section aria-label={m.layer_polygons()}>
      <h3>{m.layer_polygons()}</h3>
      <label class="show">
        <input
          type="checkbox"
          checked={ground.shown}
          onchange={(event) => setGround({ shown: event.currentTarget.checked })}
        />
        {m.size_ground()}
      </label>
      {#if ground.shown}
        <ColorField
          label={m.style_color()}
          section={m.layer_polygons()}
          color={ground.color}
          open={open === 'ground'}
          ontoggle={() => toggle('ground')}
          oncolor={(color) => setGround({ color })}
        />
        <RangeField
          label={m.layer_opacity()}
          value={ground.opacity}
          max={100}
          text={formatPercent(ground.opacity)}
          onvalue={(opacity) => setGround({ opacity })}
        />
        <ColorField
          label={m.style_outline()}
          section="{m.layer_polygons()}, {m.style_outline()}"
          color={ground.outline}
          open={open === 'outline'}
          ontoggle={() => toggle('outline')}
          oncolor={(outline) => setGround({ outline })}
        />
        <RangeField
          label={m.style_width()}
          value={ground.outlineWidth}
          max={10}
          step={0.5}
          text={formatSize(ground.outlineWidth)}
          onvalue={(outlineWidth) => setGround({ outlineWidth })}
        />
      {/if}
    </section>
  {/if}
{/if}

<style>
  section,
  .colors {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 9px;
    padding: 10px 0 12px;
    border-top: 1px solid var(--couleur-filet);
  }

  /* Les réglages de ses couleurs suivent leur type. */
  .colors > :global(section:first-of-type) {
    padding-top: 0;
  }

  .first {
    padding-top: 9px;
    border: none;
    font: 400 var(--texte-legende) var(--police-texte);
  }

  .error {
    color: var(--couleur-alerte);
  }

  .show {
    display: flex;
    align-items: center;
    justify-self: start;
    gap: 8px;
    font: 400 var(--texte-legende) var(--police-texte);
    cursor: pointer;
  }
</style>
