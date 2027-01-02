<script module lang="ts">
  /** Onglet ouvert. Il le reste d'une couche à l'autre. */
  let tab = $state<'symbols' | 'labels'>('symbols');
</script>

<script lang="ts">
  // Symbologie : façon de représenter la couche choisie, puis son aspect. La carte suit chaque
  // réglage.
  import { untrack } from 'svelte';
  import BivariatePanel from './BivariatePanel.svelte';
  import CategoriesPanel from './CategoriesPanel.svelte';
  import ChoroplethPanel from './ChoroplethPanel.svelte';
  import type { Rgb } from './color';
  import ColorField from './ColorField.svelte';
  import HeatmapPanel from './HeatmapPanel.svelte';
  import HexagonPanel from './HexagonPanel.svelte';
  import LabelsPanel from './LabelsPanel.svelte';
  import { formatPercent, formatSize, type Layer } from './layers';
  import { legendOf, looksFor, setLegendOutline, setLook } from './legend';
  import MenuField from './MenuField.svelte';
  import { m } from './paraglide/messages.js';
  import RangeField from './RangeField.svelte';
  import SizePanel from './SizePanel.svelte';
  import {
    sectionsFor,
    setLayerStyle,
    sharedSections,
    type ColorKey,
    type LayerStyle,
  } from './style';

  type Props = {
    layer: Layer;
    /** Échelle de la carte, en mètres par pixel. */
    scale: number;
  };
  let { layer, scale }: Props = $props();

  const edition = $derived(layer.edition);
  // Attendre la réponse de Rust ferait reculer les curseurs : elle ne compte que si l'aspect change
  // autrement, quand on annule par exemple.
  let style = $derived.by(() => {
    void edition;
    return untrack(() => layer.style);
  });
  const legend = $derived(legendOf(layer));
  const same = $derived(legend?.sameOutline ?? false);
  /** Contour commun à toute la légende, pour la même raison. */
  let outline = $derived.by(() => {
    void [edition, same, layer.look];
    return untrack(() => legend?.outline);
  });
  /** Couleur dont le choix est déplié. */
  let open = $state<ColorKey | null>(null);
  const looks = $derived(looksFor(layer.kind));
  // Sans champ choisi, il n'y a pas encore de contours à accorder. Une taille a ses propres sections.
  // Une densité ou des hexagones remplacent leurs entités, sauf s'ils les montrent.
  const sections = $derived.by(() => {
    if (!legend) return sectionsFor(layer.kind);
    if ('spreading' in legend) return legend.spreading.shown ? sectionsFor(layer.kind) : [];
    if ('grid' in legend) return legend.grid.shown ? sectionsFor(layer.kind) : [];
    return layer.look === 'size' ? [] : sharedSections(layer.kind);
  });

  function set(change: Partial<LayerStyle>) {
    style = { ...style, ...change };
    setLayerStyle(layer.id, style);
  }

  function setColor(key: ColorKey, color: Rgb) {
    set({ [key]: color, ...(key === 'outline' && { outlineMatched: false }) });
  }

  /** Un contour assorti est calculé par Rust. */
  function colorOf(key: ColorKey): Rgb {
    return key === 'outline' && style.outlineMatched ? layer.style.outline : style[key];
  }

  function toggle(key: ColorKey) {
    open = open === key ? null : key;
  }

  const tabs = [
    { id: 'symbols', text: m.style_symbols() },
    { id: 'labels', text: m.style_labels() },
  ] as const;

  /** Les flèches passent d'un onglet à l'autre. */
  function keydown(event: KeyboardEvent & { currentTarget: HTMLElement }) {
    if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return;
    event.preventDefault();
    tab = tab === 'symbols' ? 'labels' : 'symbols';
    event.currentTarget.querySelector<HTMLElement>(`#tab-${tab}`)?.focus();
  }
</script>

<p class="detail" title={layer.name}>{layer.name}</p>
<div class="tabs" role="tablist" tabindex="-1" aria-label={m.layer_style()} onkeydown={keydown}>
  {#each tabs as { id, text } (id)}
    <button
      id="tab-{id}"
      role="tab"
      aria-selected={id === tab}
      aria-controls="style-{id}"
      tabindex={id === tab ? 0 : -1}
      onclick={() => (tab = id)}
    >
      {text}
    </button>
  {/each}
</div>
<div id="style-{tab}" role="tabpanel" aria-labelledby="tab-{tab}">
  {#if tab === 'labels'}
    <LabelsPanel {layer} />
  {:else}
    {@render symbols()}
  {/if}
</div>

{#snippet symbols()}
  <div class="look">
    <MenuField
      label={m.look_label()}
      read={() => [
        {
          items: looks.map(({ text, look }) => ({
            text,
            checked: look === layer.look,
            run: () => setLook(layer.id, look),
          })),
        },
      ]}
    >
      <span>{looks.find(({ look }) => look === layer.look)?.text}</span>
    </MenuField>
    {#if layer.look === 'categories'}<CategoriesPanel {layer} />{/if}
    {#if layer.look === 'choropleth'}<ChoroplethPanel {layer} />{/if}
    {#if layer.look === 'bivariate'}<BivariatePanel {layer} />{/if}
    {#if layer.look === 'size'}<SizePanel {layer} />{/if}
    {#if layer.look === 'heatmap' && layer.heatmap}<HeatmapPanel {layer} />{/if}
    {#if layer.look === 'h3' && layer.h3}<HexagonPanel {layer} {scale} />{/if}
  </div>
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
            ontoggle={() => toggle(field.key)}
            oncolor={(color) => setColor(field.key, color)}
            onmatch={(outlineMatched) => set({ outline: colorOf('outline'), outlineMatched })}
          />
        {:else if field.type === 'shared' && outline}
          <label class="same">
            <input
              type="checkbox"
              checked={same}
              onchange={({ currentTarget }) =>
                setLegendOutline(layer.id, layer.look, currentTarget.checked, outline!)}
            />
            {field.text}
          </label>
          {#if same}
            <ColorField
              label={m.style_color()}
              section={title}
              color={outline}
              open={open === 'outline'}
              ontoggle={() => toggle('outline')}
              oncolor={(color) => {
                outline = color;
                setLegendOutline(layer.id, layer.look, true, color);
              }}
            />
          {/if}
        {:else if field.type === 'opacity'}
          <RangeField
            label={field.text}
            value={style.fillOpacity}
            max={100}
            text={formatPercent(style.fillOpacity)}
            onvalue={(fillOpacity) => set({ fillOpacity })}
          />
        {:else if field.type === 'size'}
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
{/snippet}

<style>
  p {
    margin-top: -8px;
    padding-bottom: 6px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .tabs {
    display: grid;
    grid-template-columns: 1fr 1fr;
    margin-bottom: 14px;
    border-bottom: 1px solid var(--couleur-filet);
  }

  .tabs button {
    margin-bottom: -1px;
    padding: 5px 0 6px;
    border-bottom: 3px solid transparent;
    color: var(--couleur-texte-2);
    font: 400 13px/20px var(--police-texte);
  }

  .tabs button:hover {
    color: var(--couleur-texte);
  }

  .tabs [aria-selected='true'] {
    border-color: var(--couleur-accent);
    color: var(--couleur-texte);
    font-weight: 600;
  }

  .look,
  section {
    --nom-largeur: 70px;
  }

  .look {
    padding-bottom: 12px;
  }

  section {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 9px;
    padding: 10px 0 12px;
    border-top: 1px solid var(--couleur-filet);
  }

  .same {
    display: flex;
    align-items: center;
    justify-self: start;
    gap: 8px;
    font: 400 var(--texte-legende) var(--police-texte);
    cursor: pointer;
  }
</style>
