<script lang="ts">
  import { m } from './paraglide/messages.js';
  import { getLocale } from './paraglide/runtime.js';
  import { scaleBar } from './scale';
  import type { LonLat, RenderStats } from './stats';

  type Props = { stats: RenderStats | null; cursor: LonLat | null; oncopyright: () => void };
  let { stats, cursor, oncopyright }: Props = $props();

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

  const distance = (meters: number) =>
    meters >= 1000
      ? `${(meters / 1000).toLocaleString(getLocale())} km`
      : `${meters.toLocaleString(getLocale())} m`;
</script>

<footer class="panel">
  <span class="coordinate">{m.cursor_lon()} <b class="mono">{degrees(cursor?.lon)}</b></span>
  <span class="coordinate">{m.cursor_lat()} <b class="mono">{degrees(cursor?.lat)}</b></span>
  {#if stats}
    <span>{m.stats_zoom()} <b class="mono">{number(stats.zoom, 1)}</b></span>
  {/if}
  {#if scale}
    <span class="scale" role="img" aria-label={m.scale_label({ value: distance(scale.meters) })}>
      <i style:width="{scale.pixels}px"></i>
      <b class="mono">{distance(scale.meters)}</b>
    </span>
  {/if}
  <!-- Visible dès que le fond l'est : condition d'utilisation des données OpenStreetMap. -->
  {#if stats?.basemap !== 'none'}
    <button onclick={oncopyright}>{m.attribution()}</button>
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

  button {
    margin-left: auto;
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  button:hover {
    color: var(--couleur-accent-texte);
  }
</style>
