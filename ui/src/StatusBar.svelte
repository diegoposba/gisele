<script lang="ts">
  import { m } from './paraglide/messages.js';
  import { getLocale } from './paraglide/runtime.js';
  import { scaleBar } from './scale';
  import type { CursorPlace, RenderStats } from './stats';

  type Props = {
    stats: RenderStats | null;
    cursor: CursorPlace | null;
    oncrs: () => void;
    oncopyright: () => void;
  };
  let { stats, cursor, oncrs, oncopyright }: Props = $props();

  /** Les coordonnées suivent le système de la carte : en mètres pour le Lambert 93. */
  const inMeters = $derived(stats?.crs === 2154);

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

<footer class="panel">
  {#if inMeters}
    <span class="coordinate">X <b class="mono">{meters(cursor?.meters?.[0])}</b></span>
    <span class="coordinate">Y <b class="mono">{meters(cursor?.meters?.[1])}</b></span>
  {:else}
    <span class="coordinate">{m.cursor_lon()} <b class="mono">{degrees(cursor?.lon)}</b></span>
    <span class="coordinate">{m.cursor_lat()} <b class="mono">{degrees(cursor?.lat)}</b></span>
  {/if}
  {#if stats}
    <span class="zoom">{m.stats_zoom()} <b class="mono">{number(stats.zoom, 1)}</b></span>
  {/if}
  {#if scale}
    <span class="scale" role="img" aria-label={m.scale_label({ value: distance(scale.meters) })}>
      <i style:width="{scale.pixels}px"></i>
      <b class="mono">{distance(scale.meters)}</b>
    </span>
  {/if}
  {#if stats}
    <button class="mono" title={m.map_crs_title()} onclick={oncrs}>EPSG:{stats.crs}</button>
  {/if}
  <!-- Visible dès que le fond l'est : condition d'utilisation des données OpenStreetMap. -->
  {#if stats?.basemap !== 'none'}
    <button class="copyright" onclick={oncopyright}>{m.attribution()}</button>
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

  .copyright {
    margin-left: auto;
  }

  /* Petite fenêtre : la mention d'OpenStreetMap doit rester entière. */
  @media (max-width: 900px) {
    footer {
      gap: 12px;
    }

    .zoom {
      display: none;
    }
  }

  button {
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  button:hover {
    color: var(--couleur-accent-texte);
  }
</style>
