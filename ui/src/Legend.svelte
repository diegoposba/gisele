<script lang="ts">
  // Légende d'une couche : ses catégories, ses classes, son dégradé, sa grille ou ses tailles, en
  // retrait sous son nom.
  import { axisName, hasCells, setAxisTitle } from './bivariate';
  import { CategoryLines } from './categoryLines.svelte';
  import { classLines, endTexts, measureName } from './choropleth';
  import Circles from './Circles.svelte';
  import Diamond from './Diamond.svelte';
  import EntrySwatch from './EntrySwatch.svelte';
  import GradientBand from './GradientBand.svelte';
  import Icon from './Icon.svelte';
  import { openGroup, type Layer } from './layers';
  import {
    emptyLine,
    setEntry,
    setLegendTitle,
    usualTitle,
    type AnyLegend,
    type Line,
  } from './legend';
  import NameInput from './NameInput.svelte';
  import { m } from './paraglide/messages.js';
  import { getLocale } from './paraglide/runtime.js';
  import { markOf, signLines } from './size';

  type Props = {
    layer: Layer;
    legend: AnyLegend;
    selected: boolean;
    onstyle: () => void;
  };
  let { layer, legend, selected, onstyle }: Props = $props();

  /** Catégories montrées au repos. Une ou deux de plus se montrent toutes : le bouton prendrait la
   *  même place. */
  const FEW = 5;

  const read = new CategoryLines(() => layer);
  const choropleth = $derived('limits' in legend ? legend : null);
  const bivariate = $derived('axes' in legend ? legend : null);
  const size = $derived('scale' in legend ? legend : null);
  const count = $derived('count' in legend ? legend.count : 0);
  const few = $derived(count <= FEW + 1 ? FEW + 1 : FEW);
  const lines = $derived.by(() => {
    if (bivariate) return [];
    if (size) return layer.sizing ? signLines(size, layer.sizing) : [];
    if (choropleth) return layer.grading ? classLines(choropleth, layer.grading) : [];
    return read.whole ? read.lines : read.lines.slice(0, few);
  });
  const empty = $derived(emptyLine(layer));
  const left = $derived(count - lines.length);
</script>

{#snippet row({ rank, entry, usual }: Line)}
  {const name = $derived(entry.name ?? usual)}
  <div class={['line', { hidden: entry.hidden }]}>
    <button
      class="swatch"
      aria-label={m.style_open({ name })}
      title={m.layer_style()}
      onclick={onstyle}
    >
      <EntrySwatch {entry} {legend} kind={size ? markOf(layer.kind) : layer.kind} />
    </button>
    <NameInput
      label={m.category_name({ name: usual })}
      name={entry.name ?? null}
      {usual}
      onname={(name) => setEntry(layer.id, rank, { ...entry, name })}
    />
    <button
      class="eye"
      aria-label={entry.hidden ? m.category_show({ name }) : m.category_hide({ name })}
      title={entry.hidden ? m.layer_show() : m.layer_hide()}
      onclick={() => setEntry(layer.id, rank, { ...entry, hidden: !entry.hidden })}
    >
      <Icon name={entry.hidden ? 'oeil-barre' : 'oeil'} size={18} />
    </button>
  </div>
{/snippet}

<div class={['legend', { selected }]} role="group" aria-label={m.legend_of({ name: layer.name })}>
  <div class="line title">
    <button
      class={['turn', { open: layer.open }]}
      aria-expanded={layer.open}
      aria-label={layer.open ? m.legend_fold() : m.legend_unfold()}
      title={layer.open ? m.legend_fold() : m.legend_unfold()}
      onclick={() => openGroup(layer.id, !layer.open)}
    >
      <Icon name="chevron-bas" size={14} />
    </button>
    <NameInput
      label={m.legend_title()}
      name={legend.title}
      usual={usualTitle(legend)}
      onname={(title) => setLegendTitle(layer.id, title)}
    />
  </div>
  {#if layer.open}
    {#if choropleth?.method === 'continuous' && layer.grading?.range}
      <button class="gradient" title={m.layer_style()} onclick={onstyle}>
        <GradientBand {choropleth}>
          {#each endTexts(choropleth, layer.grading) as text, i (i)}<span>{text}</span>{/each}
        </GradientBand>
      </button>
    {/if}
    {#if bivariate && hasCells(layer.crossing)}
      <div class="grid">
        <Diamond
          {bivariate}
          crossing={layer.crossing}
          entries={bivariate.items}
          size={78}
          onpick={onstyle}
        >
          {#snippet name(rank)}
            {const axis = $derived(bivariate.axes[rank])}
            <NameInput
              label={m.category_name({ name: axisName(axis) })}
              name={axis.title}
              usual={measureName(axis)}
              onname={(title) => setAxisTitle(layer.id, rank, title)}
            />
          {/snippet}
        </Diamond>
      </div>
    {/if}
    {#if size && layer.sizing?.range}
      <button class="sizes" title={m.layer_style()} onclick={onstyle}>
        <Circles {size} sizing={layer.sizing} kind={layer.kind} />
      </button>
    {/if}
    {#each lines as line (line.rank)}
      {@render row(line)}
    {/each}
    {#if empty}{@render row(empty)}{/if}
    {#if count && (left > 0 || read.whole)}
      <div class="fold">
        {#if left > 0}
          <button onclick={() => (read.whole ? read.more() : (read.whole = true))}>
            {m.category_more({ count: left.toLocaleString(getLocale()) })}
          </button>
        {/if}
        {#if read.whole}
          <button onclick={() => read.fold()}>{m.category_less()}</button>
        {/if}
      </div>
    {/if}
  {/if}
</div>

<style>
  /* En retrait sous le nom de sa couche, dont la colonne de couleur la borde à gauche. */
  .legend {
    padding: 0 0 8px 62px;
    font: 400 var(--texte-legende) var(--police-texte);
  }

  .selected {
    background: var(--couleur-choix);
  }

  .line {
    position: relative;
    display: flex;
    align-items: center;
    gap: 9px;
    height: 26px;
    padding-right: 14px;
  }

  .title {
    color: var(--couleur-texte-2);
  }

  .turn {
    position: absolute;
    top: 3px;
    left: -20px;
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    transform: rotate(-90deg);
  }

  .turn.open {
    transform: none;
  }

  .turn:hover {
    color: var(--couleur-texte);
  }

  button:focus-visible {
    outline-offset: -1px;
  }

  .swatch {
    display: grid;
    flex: none;
    place-items: center;
    width: 20px;
    height: 16px;
  }

  .swatch:hover {
    outline: 1px solid var(--couleur-texte);
    outline-offset: 1px;
  }

  .gradient {
    display: block;
    width: 100%;
    padding: 3px 14px 0 0;
    text-align: inherit;
  }

  .sizes {
    display: block;
    padding: 4px 14px 6px 0;
    text-align: inherit;
  }

  .grid {
    padding: 2px 14px 4px 0;
  }

  .hidden {
    color: var(--couleur-texte-2);
  }

  .eye {
    display: grid;
    flex: none;
    place-items: center;
    width: 26px;
    height: 26px;
    color: var(--couleur-texte-2);
    opacity: 0;
  }

  .line:is(:hover, :focus-within) .eye,
  .hidden .eye {
    opacity: 1;
  }

  .eye:hover {
    background: var(--couleur-retrait);
    color: var(--couleur-texte);
  }

  .fold {
    display: flex;
    gap: 16px;
    padding-top: 4px;
  }

  .fold button {
    color: var(--couleur-accent-texte);
  }

  .fold button:hover {
    text-decoration: underline;
  }
</style>
