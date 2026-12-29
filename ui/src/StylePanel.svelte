<script lang="ts">
  // Symbologie : façon de représenter la couche choisie, puis son aspect. La carte suit chaque
  // réglage.
  import { untrack } from 'svelte';
  import CategoriesPanel from './CategoriesPanel.svelte';
  import { setLook, type Look } from './categories';
  import type { Rgb } from './color';
  import ColorField from './ColorField.svelte';
  import { formatPercent, formatSize, type Layer } from './layers';
  import { m } from './paraglide/messages.js';
  import RangeField from './RangeField.svelte';
  import Segment from './Segment.svelte';
  import {
    commonSections,
    NEUTRAL,
    sectionsFor,
    setLayerStyle,
    type ColorKey,
    type LayerStyle,
  } from './style';

  let { layer }: { layer: Layer } = $props();

  const edition = $derived(layer.edition);
  // Attendre la réponse de Rust ferait reculer les curseurs : elle ne compte que si l'aspect change
  // autrement, quand on annule par exemple.
  let style = $derived.by(() => {
    void edition;
    return untrack(() => layer.style);
  });
  /** Couleur dont le choix est déplié. */
  let open = $state<ColorKey | null>(null);
  const simple = $derived(layer.look === 'simple');
  const sections = $derived(simple ? sectionsFor(layer.kind) : commonSections(layer.kind));
  /** Aspect d'origine. Les catégories n'ont que faire de la couleur de la couche : elle reste. */
  const first = $derived(simple ? layer.firstStyle : { ...layer.firstStyle, color: style.color });
  const changed = $derived(JSON.stringify(layer.style) !== JSON.stringify(first));
  const looks: { value: Look; text: string }[] = [
    { value: 'simple', text: m.look_simple() },
    { value: 'categories', text: m.look_categories() },
  ];

  function set(change: Partial<LayerStyle>) {
    style = { ...style, ...change };
    setLayerStyle(layer.id, style);
  }

  function setColor(key: ColorKey, color: Rgb) {
    set({ [key]: color, ...(key === 'outline' && { outlineMatched: false }) });
  }

  /** Un contour assorti est calculé par Rust. */
  function colorOf(key: ColorKey): Rgb {
    if (key !== 'outline' || !style.outlineMatched) return style[key];
    return simple ? layer.style.outline : NEUTRAL;
  }
</script>

<p class="detail" title={layer.name}>{layer.name}</p>
<div class="look">
  <Segment
    label={m.look_label()}
    options={looks}
    value={layer.look}
    onchoose={(look) => setLook(layer.id, look)}
  />
</div>
{#if !simple}<CategoriesPanel {layer} />{/if}
{#each sections as { title, fields } (title)}
  <section aria-label={title}>
    <h3>{title}</h3>
    {#each fields as field (field.key)}
      {#if field.type === 'color'}
        <ColorField
          label={field.text}
          section={title}
          color={colorOf(field.key)}
          open={open === field.key}
          matched={field.key === 'outline' ? style.outlineMatched : undefined}
          matchText={simple ? undefined : m.style_neutral()}
          ontoggle={() => (open = open === field.key ? null : field.key)}
          oncolor={(color) => setColor(field.key, color)}
          onmatch={(outlineMatched) => set({ outline: colorOf('outline'), outlineMatched })}
        />
      {:else if field.type === 'opacity'}
        <RangeField
          label={field.text}
          value={style.fillOpacity}
          max={100}
          text={formatPercent(style.fillOpacity)}
          onvalue={(fillOpacity) => set({ fillOpacity })}
        />
      {:else}
        <RangeField
          label={field.text}
          value={style[field.key]}
          min={field.min}
          max={field.max}
          step={0.5}
          text={formatSize(style[field.key])}
          onvalue={(value) => set({ [field.key]: value })}
        />
      {/if}
    {/each}
  </section>
{/each}
<button class="button" disabled={!changed} onclick={() => set(first)}>
  {m.style_reset()}
</button>

<style>
  p {
    margin-top: -8px;
    padding-bottom: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .look {
    display: grid;
    padding-bottom: 12px;
  }

  .look :global(button) {
    flex: 1;
  }

  section {
    --nom-largeur: 62px;

    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 9px;
    padding: 10px 0 12px;
    border-top: 1px solid var(--couleur-filet);
  }

  .button {
    margin-top: 2px;
  }
</style>
