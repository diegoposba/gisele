<script lang="ts">
  // Légende d'une couche, sous son nom. Ses couleurs continuent la colonne de gauche, une strate
  // par catégorie.
  import {
    linesFor,
    setCategories,
    withEntry,
    type Categories,
    type Entry,
    type Part,
  } from './categories';
  import Icon from './Icon.svelte';
  import { openGroup, type Layer } from './layers';
  import NameInput from './NameInput.svelte';
  import { m } from './paraglide/messages.js';

  type Props = { layer: Layer; categories: Categories; onstyle: () => void };
  let { layer, categories, onstyle }: Props = $props();

  const lines = $derived(linesFor(categories, layer.sorting));

  function change(part: Part, entry: Partial<Entry>) {
    setCategories(layer.id, withEntry(categories, part, entry));
  }
</script>

<div class="legend" role="group" aria-label={m.legend_of({ name: layer.name })}>
  <div class="line title">
    <button
      class={['fold', { open: layer.open }]}
      aria-expanded={layer.open}
      aria-label={layer.open ? m.legend_fold() : m.legend_unfold()}
      title={layer.open ? m.legend_fold() : m.legend_unfold()}
      onclick={() => openGroup(layer.id, !layer.open)}
    >
      <Icon name="chevron-bas" size={14} />
    </button>
    <NameInput
      label={m.legend_title()}
      name={categories.title}
      usual={categories.field}
      onname={(title) => setCategories(layer.id, { ...categories, title })}
    />
  </div>
  {#if layer.open}
    {#each lines as { key, part, entry, usual } (key)}
      {const name = $derived(entry.name ?? usual)}
      <div class={['line', { hidden: entry.hidden }]}>
        <button
          class={['stratum', layer.kind]}
          style:--layer="rgb({entry.color.join(' ')})"
          aria-label={m.style_open({ name })}
          title={m.layer_style()}
          onclick={onstyle}
        ></button>
        <NameInput
          label={m.category_name({ name: usual })}
          name={entry.name}
          {usual}
          onname={(name) => change(part, { name })}
        />
        <button
          class="eye"
          aria-label={entry.hidden ? m.category_show({ name }) : m.category_hide({ name })}
          title={entry.hidden ? m.layer_show() : m.layer_hide()}
          onclick={() => change(part, { hidden: !entry.hidden })}
        >
          <Icon name={entry.hidden ? 'oeil-barre' : 'oeil'} size={18} />
        </button>
      </div>
    {/each}
  {/if}
</div>

<style>
  .legend {
    padding-bottom: 6px;
    font: 400 var(--texte-legende) var(--police-texte);
  }

  .line {
    position: relative;
    display: flex;
    align-items: center;
    height: 26px;
    padding: 0 14px 0 44px;
  }

  .title {
    color: var(--couleur-texte-2);
  }

  .fold {
    position: absolute;
    inset: 0 auto 0 0;
    display: grid;
    place-items: center;
    width: var(--strate-largeur);
    transform: rotate(-90deg);
  }

  .fold.open {
    transform: none;
  }

  .fold:hover {
    color: var(--couleur-texte);
  }

  button:focus-visible {
    outline-offset: -2px;
  }

  .stratum {
    position: absolute;
    inset: 0 auto 0 0;
    width: var(--strate-largeur);
    background: var(--layer);
  }

  .stratum:hover {
    box-shadow: inset 0 0 0 2px var(--couleur-texte);
  }

  .lines {
    background: linear-gradient(var(--layer), var(--layer)) center / 4px 100% no-repeat;
  }

  .points {
    background: radial-gradient(circle, var(--layer) 6px, transparent 6.5px);
  }

  .hidden {
    color: var(--couleur-texte-2);
  }

  .hidden .stratum {
    opacity: 0.3;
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
</style>
