<script lang="ts">
  // Réglages d'hexagones, dans la symbologie : ce que compte chacun, leur taille, leurs couleurs,
  // puis leur aspect. Les entités elles-mêmes se règlent dessous, une fois affichées.
  import { untrack } from 'svelte';
  import type { Rgb } from './color';
  import ColorField from './ColorField.svelte';
  import { describeFailure } from './feature.svelte';
  import { weightChoices, weightName, wordsFor } from './heatmap';
  import {
    countHexagons,
    formatHexagons,
    formatWidth,
    setGrid,
    sizeAt,
    sizeFor,
    SMALLEST,
    statistics,
    widthOf,
    type Grid,
  } from './hexagons';
  import { formatPercent, formatSize, type Layer } from './layers';
  import { setLegendOutline } from './legend';
  import MenuField from './MenuField.svelte';
  import type { Group } from './menus';
  import { m } from './paraglide/messages.js';
  import RangeField from './RangeField.svelte';
  import ShadesPanel from './ShadesPanel.svelte';

  type Props = {
    layer: Layer;
    /** Échelle de la carte, en mètres par pixel. Zéro : pas encore connue. */
    scale: number;
  };
  let { layer, scale }: Props = $props();

  const hexagons = $derived(layer.h3!);
  const words = $derived(wordsFor(layer.kind));
  const lost = $derived(layer.locating?.found === false);
  // Attendre la réponse de Rust ferait reculer les curseurs : elle ne compte que si autre chose les
  // change, l'annulation par exemple, ou s'il propose une taille.
  const proposed = $derived(hexagons.grid.size === null);
  let grid = $derived.by(() => {
    void [layer.edition, proposed];
    return untrack(() => hexagons.grid);
  });
  let outline = $derived.by<Rgb>(() => {
    void [layer.edition, hexagons.sameOutline];
    return untrack(() => hexagons.outline);
  });
  /** Taille du moment. */
  const size = $derived(sizeAt(grid, scale));
  let error = $state<string | null>(null);
  /** Le choix de la couleur du contour est déplié. */
  let open = $state(false);

  function set(change: Partial<Grid>) {
    grid = { ...grid, ...change };
    setGrid(layer.id, grid);
  }

  /** `follow` : garder à l'écran la largeur que cette taille y a maintenant. */
  function resize(size: number, follow = grid.pixels !== null) {
    set({ size, pixels: follow && scale ? widthOf(size) / scale : null });
  }

  const values = () =>
    weightChoices(layer, hexagons.value, (value) => {
      error = null;
      countHexagons(layer.id, value, hexagons.statistic);
    });

  function summaries(): Group[] {
    const items = statistics().map(({ statistic, text }) => ({
      text,
      checked: statistic === hexagons.statistic,
      run: () => countHexagons(layer.id, hexagons.value, statistic),
    }));
    return [{ items }];
  }
</script>

<ShadesPanel
  {layer}
  look="h3"
  label={m.look_h3()}
  shades={hexagons}
  grading={lost ? null : layer.gathered}
  count={formatHexagons}
  bind:error
>
  <MenuField
    label={m.heatmap_weight()}
    read={values}
    onerror={(code) => (error = describeFailure(code))}
  >
    <span title={weightName(hexagons.value)}>{weightName(hexagons.value) ?? words.all}</span>
  </MenuField>
  {#if error || lost}
    <p class="error">{error ?? m.category_lost()}</p>
  {/if}
  {#if hexagons.value}
    <MenuField label={m.h3_statistic()} read={summaries}>
      <span>{statistics().find(({ statistic }) => statistic === hexagons.statistic)?.text}</span>
    </MenuField>
  {/if}
  {#if size !== null}
    <!-- Vers la droite, ils grandissent : la taille 0 de H3 est la plus grande. -->
    <RangeField
      label={m.style_size()}
      value={SMALLEST - size}
      max={SMALLEST}
      text={formatWidth(size)}
      onvalue={(value) => resize(SMALLEST - value)}
      onwrite={(value, written) => resize(sizeFor(value, written, size))}
    />
    <label class="follow">
      <input
        type="checkbox"
        checked={grid.pixels !== null}
        onchange={({ currentTarget }) => resize(size, currentTarget.checked)}
      />
      {m.h3_follow()}
    </label>
  {/if}
</ShadesPanel>

<section aria-label={m.h3_look()}>
  <h3>{m.h3_look()}</h3>
  <RangeField
    label={m.layer_opacity()}
    value={grid.opacity}
    max={100}
    text={formatPercent(grid.opacity)}
    onvalue={(opacity) => set({ opacity })}
  />
  <RangeField
    label={m.style_outline()}
    value={grid.outlineWidth}
    max={10}
    step={0.5}
    text={formatSize(grid.outlineWidth)}
    onvalue={(outlineWidth) => set({ outlineWidth })}
  />
  <label>
    <input
      type="checkbox"
      checked={hexagons.sameOutline}
      onchange={({ currentTarget }) =>
        setLegendOutline(layer.id, 'h3', currentTarget.checked, outline)}
    />
    {m.category_same_outline()}
  </label>
  {#if hexagons.sameOutline}
    <ColorField
      label={m.style_color()}
      section={m.style_outline()}
      color={outline}
      {open}
      ontoggle={() => (open = !open)}
      oncolor={(color) => {
        outline = color;
        setLegendOutline(layer.id, 'h3', true, color);
      }}
    />
  {/if}
</section>
<section class="show" aria-label={words.show}>
  <label>
    <input
      type="checkbox"
      checked={grid.shown}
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
    padding: 10px 0 12px;
    border-top: 1px solid var(--couleur-filet);
    font: 400 var(--texte-legende) var(--police-texte);
  }

  .show {
    padding: 12px 0 0;
  }

  .error {
    color: var(--couleur-alerte);
  }

  label {
    display: flex;
    align-items: center;
    justify-self: start;
    gap: 8px;
    cursor: pointer;
  }

  .follow {
    margin-left: calc(var(--nom-largeur) + 10px);
  }
</style>
