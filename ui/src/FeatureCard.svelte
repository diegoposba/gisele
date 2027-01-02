<script lang="ts">
  // Fiche de l'entité choisie, accrochée au lieu du clic. Elle le suit quand la carte bouge, tourne
  // ou s'incline, mais reste toujours droite : seule sa place change.
  import { fade } from 'svelte/transition';
  import CloseButton from './CloseButton.svelte';
  import {
    describeFailure,
    describeRank,
    formatValue,
    nameOf,
    step,
    unselect,
    type Field,
  } from './feature.svelte';
  import Icon from './Icon.svelte';
  import type { Layer } from './layers';
  import { PANEL_TOP } from './map';
  import { m } from './paraglide/messages.js';

  type Props = {
    layer: Layer;
    fields: Field[];
    error: string | null;
    /** Un service n'a pas encore répondu. */
    waiting?: boolean;
    rank: number;
    count: number;
    position: [number, number] | null;
    /** Ce que les panneaux couvrent de chaque côté, marges comprises. */
    left: number;
    right: number;
    /** Où commence ce qui couvre le bas de la carte. */
    bottom: number;
  };
  let {
    layer,
    fields,
    error,
    waiting = false,
    rank,
    count,
    position,
    left,
    right,
    bottom,
  }: Props = $props();

  const WIDTH = 288;
  /** Entre le lieu du clic et la fiche, pointe comprise. */
  const GAP = 16;
  /** La pointe ne va pas jusqu'aux coins. */
  const CORNER = 20;

  let height = $state(0);
  let innerWidth = $state(window.innerWidth);
  /** Côté gardé tant que la fiche y tient : elle ne saute pas pendant un déplacement. */
  let above = true;

  const name = $derived(nameOf(fields));
  /** Au plus la moitié de la hauteur libre : la fiche tient toujours d'un côté du clic. */
  const most = $derived(Math.max((bottom - PANEL_TOP) / 2 - GAP - 8, 120));
  const place = $derived.by(() => {
    if (!position) return null;
    const [x, y] = position.map(Math.round);
    const fits = {
      above: y - GAP - height >= PANEL_TOP,
      below: y + GAP + height <= bottom,
    };
    if (above ? !fits.above && fits.below : !fits.below && fits.above) above = !above;
    // Centrée sur le clic, sans passer sous les panneaux tant que la pointe reste dessous.
    const free = Math.max(left, Math.min(x - WIDTH / 2, innerWidth - right - WIDTH));
    const start = Math.max(x - WIDTH + CORNER, Math.min(free, x - CORNER));
    return { above, x: start, y: above ? y - GAP - height : y + GAP, tip: x - start };
  });
</script>

<svelte:window bind:innerWidth />

<section
  class={['panel', { away: !place }]}
  data-passing
  aria-label={m.feature_label({ layer: layer.name })}
  aria-live="polite"
  style:width="{WIDTH}px"
  style:max-height="{most}px"
  style:transform={place && `translate(${place.x}px, ${place.y}px)`}
  bind:offsetHeight={height}
  in:fade={{ duration: 120 }}
>
  <header>
    <div class="title">
      {#if name}<h2>{name}</h2>{/if}
      <p class={{ detail: name, alone: !name }} title={layer.name}>
        {#if !layer.images}
          <span class="color" style:background="rgb({layer.style.color.join(' ')})"></span>
        {/if}
        <span class="layer">{layer.name}</span>
      </p>
    </div>
    <CloseButton onclose={unselect} />
  </header>
  {#if count > 1}
    <div class="steps">
      <button class="square" aria-label={m.feature_previous()} onclick={() => step(-1)}>
        <span class="previous"><Icon name="chevron-bas" size={14} /></span>
      </button>
      <span class="detail">
        {describeRank(rank, count)}
      </span>
      <button class="square" aria-label={m.feature_next()} onclick={() => step(1)}>
        <span class="next"><Icon name="chevron-bas" size={14} /></span>
      </button>
    </div>
  {/if}
  <div class="content">
    {#if waiting}
      <p>{m.feature_asking()}</p>
    {:else if error}
      <p>{describeFailure(error)}</p>
    {:else if fields.length === 1 && !fields[0].name}
      <!-- Un service qui répond par un texte libre. -->
      <p class="free">{fields[0].value}</p>
    {:else if !fields.length}
      <p>{m.feature_no_fields()}</p>
    {:else}
      <dl>
        {#each fields as field, i (i)}
          <dt>{field.name}</dt>
          <dd>
            {#if field.value === null}
              <span class="empty">{m.feature_empty()}</span>
            {:else}
              <span class="mono">{formatValue(field.value)}</span>
            {/if}
          </dd>
        {/each}
      </dl>
    {/if}
  </div>
  {#if place}
    <span class={['tip-shape', { under: place.above }]} style:left="{place.tip}px"></span>
  {/if}
</section>

<style>
  section {
    top: 0;
    left: 0;
    display: flex;
    flex-direction: column;
    font-size: 13px;
    line-height: 18px;
    will-change: transform;
  }

  .away {
    visibility: hidden;
  }

  header {
    display: flex;
    flex: none;
    gap: 8px;
    align-items: flex-start;
    justify-content: space-between;
    padding: 12px 8px 8px 16px;
  }

  .title {
    display: grid;
    gap: 3px;
    align-content: center;
    min-width: 0;
    min-height: 28px;
  }

  h2 {
    font-size: 20px;
    line-height: 25px;
    overflow-wrap: anywhere;
    user-select: text;
  }

  .title p {
    display: flex;
    gap: 7px;
    align-items: center;
    min-width: 0;
  }

  .alone {
    font-size: 14px;
    font-weight: 600;
    line-height: 20px;
  }

  .color {
    flex: none;
    width: 4px;
    height: 14px;
  }

  .layer {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .square {
    display: grid;
    flex: none;
    place-items: center;
    width: 28px;
    height: 28px;
  }

  .square:hover {
    background: var(--couleur-retrait);
  }

  .steps {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    padding: 0 8px 0 11px;
    border-top: 1px solid var(--couleur-filet);
  }

  .previous {
    transform: rotate(90deg);
  }

  .next {
    transform: rotate(-90deg);
  }

  .content {
    min-height: 0;
    padding: 9px 16px 14px;
    overflow: auto;
    overscroll-behavior: contain;
    scrollbar-width: thin;
    border-top: 1px solid var(--couleur-filet);
  }

  dl {
    display: grid;
    grid-template-columns: minmax(64px, auto) minmax(50%, 1fr);
    gap: 5px 14px;
  }

  dt {
    color: var(--couleur-texte-2);
    overflow-wrap: anywhere;
  }

  dd {
    text-align: right;
    user-select: text;
  }

  /* Une valeur courte se cale à droite ; un texte long se lit de gauche à droite. */
  dd span {
    display: inline-block;
    max-width: 100%;
    overflow-wrap: anywhere;
    text-align: left;
    white-space: pre-line;
  }

  .empty {
    color: var(--couleur-texte-2);
  }

  .free {
    overflow-wrap: anywhere;
    user-select: text;
    white-space: pre-line;
  }

  /* Pointe vers le lieu du clic. */
  .tip-shape {
    position: absolute;
    top: -8px;
    width: 16px;
    height: 8px;
    background: var(--couleur-surface);
    transform: translateX(-50%);
    clip-path: polygon(50% 0, 100% 100%, 0 100%);
  }

  .tip-shape.under {
    top: 100%;
    clip-path: polygon(0 0, 100% 0, 50% 100%);
  }
</style>
