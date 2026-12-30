<script lang="ts">
  // Légende d'une couche : ses catégories, ses classes, son dégradé, sa grille, ses tailles ou sa
  // densité, ou celle de ses hexagones. Quand la couleur des tailles dit autre chose, une seconde légende la suit.
  import { axisName, hasCells, setAxisTitle } from './bivariate';
  import { CategoryLines } from './categoryLines.svelte';
  import { classLines, endTexts, ends, measureName } from './choropleth';
  import Circles from './Circles.svelte';
  import Diamond from './Diamond.svelte';
  import EntrySwatch from './EntrySwatch.svelte';
  import GradientBand from './GradientBand.svelte';
  import { heatColors } from './heatmap';
  import { formatWidth } from './hexagons';
  import Icon from './Icon.svelte';
  import { openGroup, type Layer } from './layers';
  import {
    drawnAs,
    emptyLine,
    gradingOf,
    legendOf,
    setEntry,
    setLegendTitle,
    sizeColors,
    usualTitle,
    type AnyLegend,
    type Line,
  } from './legend';
  import Self from './Legend.svelte';
  import NameInput from './NameInput.svelte';
  import { m } from './paraglide/messages.js';
  import { getLocale } from './paraglide/runtime.js';
  import { neutral, signLines } from './size';

  type Props = {
    layer: Layer;
    legend: AnyLegend;
    /** Type de cette légende. */
    look?: Layer['look'];
    onstyle: () => void;
  };
  let { layer, legend, look = layer.look, onstyle }: Props = $props();

  /** Catégories montrées au repos. Une ou deux de plus se montrent toutes : le bouton prendrait la
   *  même place. */
  const FEW = 5;

  const read = new CategoryLines(() => layer);
  /** Des couleurs d'après un nombre : une choroplèthe, ou des hexagones. */
  const shades = $derived('limits' in legend ? legend : null);
  const grading = $derived(gradingOf(layer, look));
  /** Taille des hexagones que la carte montre. */
  const width = $derived('grid' in legend ? (layer.gathered?.size ?? legend.grid.size) : null);
  const bivariate = $derived('axes' in legend ? legend : null);
  const size = $derived('scale' in legend ? legend : null);
  const heatmap = $derived('spreading' in legend ? legend : null);
  /** Type de la légende qui suit. `simple` : aucune. */
  const colors = $derived(size ? sizeColors(layer) : 'simple');
  const { kind, outlines } = $derived(drawnAs(layer, legend));
  const count = $derived('count' in legend ? legend.count : 0);
  const few = $derived(count <= FEW + 1 ? FEW + 1 : FEW);
  const lines = $derived.by(() => {
    if (bivariate || heatmap) return [];
    if (size) return layer.sizing ? signLines(size, layer.sizing) : [];
    if (shades) return grading ? classLines(shades, grading) : [];
    return read.whole ? read.lines : read.lines.slice(0, few);
  });
  const empty = $derived(emptyLine(layer, look));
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
      <EntrySwatch
        entry={colors === 'simple' || rank === null ? entry : neutral(entry, rank)}
        legend={outlines}
        {kind}
      />
    </button>
    <NameInput
      label={m.category_name({ name: usual })}
      name={entry.name ?? null}
      {usual}
      onname={(name) => setEntry(layer.id, look, rank, { ...entry, name })}
    />
    <button
      class="eye"
      aria-label={entry.hidden ? m.category_show({ name }) : m.category_hide({ name })}
      title={entry.hidden ? m.layer_show() : m.layer_hide()}
      onclick={() => setEntry(layer.id, look, rank, { ...entry, hidden: !entry.hidden })}
    >
      <Icon name={entry.hidden ? 'oeil-barre' : 'oeil'} size={18} />
    </button>
  </div>
{/snippet}

<div role="group" aria-label={m.legend_of({ name: layer.name })}>
  <div class="line title">
    {#if look === layer.look}
      <button
        class={['turn', { open: layer.open }]}
        aria-expanded={layer.open}
        aria-label={layer.open ? m.legend_fold() : m.legend_unfold()}
        title={layer.open ? m.legend_fold() : m.legend_unfold()}
        onclick={() => openGroup(layer.id, !layer.open)}
      >
        <Icon name="chevron-bas" size={14} />
      </button>
    {/if}
    <NameInput
      label={m.legend_title()}
      name={legend.title}
      usual={usualTitle(legend, layer)}
      onname={(title) => setLegendTitle(layer.id, look, title)}
    />
  </div>
  {#if layer.open}
    {#if shades?.method === 'continuous' && grading?.range}
      <button class="gradient" title={m.layer_style()} onclick={onstyle}>
        <GradientBand colors={ends(shades)}>
          {#each endTexts(shades, grading) as text, i (i)}<span>{text}</span>{/each}
        </GradientBand>
      </button>
    {/if}
    {#if heatmap}
      <button class="gradient" title={m.layer_style()} onclick={onstyle}>
        <GradientBand colors={heatColors(heatmap)}>
          <span>{m.heatmap_low()}</span>
          <span>{m.heatmap_high()}</span>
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
        <Circles {size} sizing={layer.sizing} kind={layer.kind} colored={colors !== 'simple'} />
      </button>
    {/if}
    {#each lines as line (line.rank)}
      {@render row(line)}
    {/each}
    {#if empty}{@render row(empty)}{/if}
    {#if width !== null}<p>{m.h3_width({ width: formatWidth(width) })}</p>{/if}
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
    {#if colors !== 'simple'}
      <Self {layer} legend={legendOf(layer, colors)!} look={colors} {onstyle} />
    {/if}
  {/if}
</div>

<style>
  div {
    font: 400 var(--texte-legende) var(--police-texte);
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

  p {
    padding: 3px 14px 2px 0;
    color: var(--couleur-texte-2);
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
