<script lang="ts" module>
  /** Ce que l'on choisit dans une ligne dépliée. `null` : rien encore. */
  export type Part = 'color' | 'outline' | null;
</script>

<script lang="ts">
  // Une ligne de légende dans la symbologie : ses couleurs, son nom, et de quoi la cacher.
  import type { Snippet } from 'svelte';
  import type { Rgb } from './color';
  import ColorField from './ColorField.svelte';
  import EntrySwatch from './EntrySwatch.svelte';
  import Icon from './Icon.svelte';
  import type { Layer } from './layers';
  import { outlineOf, type Entry, type LegendStyle, type Line } from './legend';
  import { m } from './paraglide/messages.js';

  type Props = {
    line: Line;
    legend: LegendStyle;
    kind: Layer['kind'];
    /** Couleurs proposées. */
    ready: Rgb[];
    /** Absent : la ligne est repliée. */
    part: Part | undefined;
    onpart: (part: Part | undefined) => void;
    onchange: (part: Partial<Entry>) => void;
    /** Son nom, ou ses limites. */
    children: Snippet;
  };
  let { line, legend, kind, ready, part, onpart, onchange, children }: Props = $props();
  const id = $props.id();

  const { entry, usual } = $derived(line);
  const name = $derived(entry.name ?? usual);
  /** Aucune couleur ne se confond avec un motif : utile pour ce qui n'a pas de valeur. */
  const hatchable = $derived(line.rank === null && (kind === 'polygons' || kind === 'mixed'));
</script>

<div class={['line', { hidden: entry.hidden }]}>
  <button
    class="swatch"
    aria-label={m.category_colors({ name })}
    aria-expanded={part !== undefined}
    aria-controls="{id}-colors"
    onclick={() => onpart(part === undefined ? 'color' : undefined)}
  >
    <EntrySwatch {entry} {legend} {kind} />
  </button>
  <div class="name">{@render children()}</div>
  <button
    class="eye"
    aria-label={entry.hidden ? m.category_show({ name }) : m.category_hide({ name })}
    title={entry.hidden ? m.layer_show() : m.layer_hide()}
    onclick={() => onchange({ hidden: !entry.hidden })}
  >
    <Icon name={entry.hidden ? 'oeil-barre' : 'oeil'} size={18} />
  </button>
</div>
{#if part !== undefined}
  <div id="{id}-colors" class="colors" role="group" aria-label={m.category_colors({ name })}>
    {#if hatchable}
      <label class="hatched">
        <input
          type="checkbox"
          checked={entry.hatched ?? false}
          onchange={({ currentTarget }) => onchange({ hatched: currentTarget.checked })}
        />
        {m.category_hatched()}
      </label>
    {/if}
    <ColorField
      label={kind === 'lines' ? m.style_color() : m.category_fill()}
      section={name}
      color={entry.color}
      open={part === 'color'}
      {ready}
      ontoggle={() => onpart(part === 'color' ? null : 'color')}
      oncolor={(color) => onchange({ color })}
    />
    {#if kind !== 'lines' && !legend.sameOutline}
      <ColorField
        label={m.style_outline()}
        section="{name}, {m.style_outline()}"
        color={outlineOf(entry, legend)}
        open={part === 'outline'}
        {ready}
        matched={!entry.outline}
        matchText={m.category_match()}
        ontoggle={() => onpart(part === 'outline' ? null : 'outline')}
        oncolor={(outline) => onchange({ outline })}
        onmatch={(matched) => onchange({ outline: matched ? null : outlineOf(entry, legend) })}
      />
    {/if}
  </div>
{/if}

<style>
  .line {
    display: flex;
    align-items: center;
    height: 30px;
    background: var(--couleur-surface);
  }

  .swatch {
    display: grid;
    flex: none;
    place-items: center;
    width: 28px;
    height: 20px;
  }

  .swatch:is(:hover, [aria-expanded='true']) {
    outline: 1px solid var(--couleur-texte);
    outline-offset: 1px;
  }

  .swatch:focus-visible {
    outline: 2px solid var(--couleur-accent-texte);
    outline-offset: 1px;
  }

  .name {
    flex: 1;
    min-width: 0;
    padding: 0 6px 0 10px;
    font-size: 13px;
  }

  .hidden .name {
    color: var(--couleur-texte-2);
  }

  .colors {
    --nom-largeur: 46px;

    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 6px;
    margin: 4px 0 8px;
    padding: 10px;
    background: var(--couleur-retrait);
  }

  /* Le choix d'une couleur a déjà ce fond. */
  .colors :global(.chooser) {
    padding: 2px 0 6px;
  }

  .colors :global(.field) {
    background: var(--couleur-surface);
  }

  .hatched {
    display: flex;
    align-items: center;
    justify-self: start;
    gap: 8px;
    margin-left: calc(var(--nom-largeur) + 10px);
    cursor: pointer;
  }

  /* Au repos, la liste ne montre que ses couleurs et ses noms. */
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
</style>
