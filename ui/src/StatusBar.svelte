<script lang="ts">
  import Icon from './Icon.svelte';
  import { goTo, zoomCenter } from './map';
  import { m } from './paraglide/messages.js';
  import { getLocale } from './paraglide/runtime.js';
  import { scaleBar } from './scale';
  import type { CursorPlace, RenderStats } from './stats';
  import ValueField from './ValueField.svelte';

  type Props = {
    stats: RenderStats | null;
    cursor: CursorPlace | null;
    oncrs: () => void;
  };
  let { stats, cursor, oncrs }: Props = $props();

  /** Les coordonnées suivent le système de la carte : en degrés pour le WGS 84, sinon en mètres. */
  const inMeters = $derived(stats?.crs !== 4326);

  // En vue inclinée, l'échelle change du premier plan à l'horizon : aucune valeur ne serait juste.
  const scale = $derived(
    stats && stats.metersPerPixel > 0 && stats.pitch < 0.01 ? scaleBar(stats.metersPerPixel) : null,
  );

  const number = (value: number, digits: number) =>
    value.toLocaleString(getLocale(), {
      minimumFractionDigits: digits,
      maximumFractionDigits: digits,
    });

  /** Cinq décimales : environ un mètre. */
  const degrees = (value: number | undefined) =>
    value === undefined ? '–' : `${number(value, 5)}°`;

  const meters = (value: number | undefined) =>
    value === undefined ? '–' : `${number(value, 0)} m`;

  const distance = (meters: number) =>
    meters >= 1000
      ? `${(meters / 1000).toLocaleString(getLocale())} km`
      : `${meters.toLocaleString(getLocale())} m`;
</script>

{#snippet coordinate(label: string, text: string, axis: 0 | 1)}
  <span class="coordinate">
    {label}
    <b class="mono"><ValueField {label} {text} onvalue={(value) => goTo(axis, value)} /></b>
  </span>
{/snippet}

<footer class="panel">
  {#if inMeters}
    {@render coordinate('X', meters(cursor?.[0]), 0)}
    {@render coordinate('Y', meters(cursor?.[1]), 1)}
  {:else}
    {@render coordinate(m.cursor_lon(), degrees(cursor?.[0]), 0)}
    {@render coordinate(m.cursor_lat(), degrees(cursor?.[1]), 1)}
  {/if}
  {#if stats}
    <span>
      {m.stats_zoom()}
      <b class="mono">
        <ValueField
          label={m.stats_zoom()}
          text={number(stats.zoom, 1)}
          onvalue={(zoom) => zoomCenter(zoom - stats.zoom)}
        />
      </b>
    </span>
  {/if}
  {#if scale}
    <span class="scale" role="img" aria-label={m.scale_label({ value: distance(scale.meters) })}>
      <i style:width="{scale.pixels}px"></i>
      <b class="mono">{distance(scale.meters)}</b>
    </span>
  {/if}
  {#if stats}
    <button class="crs" title={m.map_crs_title()} onclick={oncrs}>
      <Icon name="projection" />
      <span class="mono">EPSG:{stats.crs}</span>
    </button>
  {/if}
</footer>

<style>
  footer {
    right: 0;
    bottom: 0;
    left: 0;
    display: flex;
    align-items: center;
    gap: 18px;
    height: 29px;
    padding: 0 12px;
    font-size: 12px;
    line-height: 16px;
    white-space: nowrap;
  }

  b {
    font-weight: 400;
  }

  /* Largeur fixe : le reste de la barre ne bouge pas quand la souris avance. */
  .coordinate {
    min-width: 122px;
  }

  .scale {
    display: flex;
    align-items: center;
    gap: 7px;
  }

  i {
    height: 5px;
    border: 1px solid currentColor;
    border-top: 0;
  }

  .crs {
    display: flex;
    gap: 6px;
    align-items: center;
    margin-left: auto;
  }

  .crs .mono {
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  button:hover {
    color: var(--couleur-accent-texte);
  }
</style>
