<script lang="ts">
  import Icon from './Icon.svelte';
  import { northUp, zoomCenter } from './map';
  import { m } from './paraglide/messages.js';
  import type { Orientation } from './stats';

  let { orientation }: { orientation: Orientation } = $props();

  /** Part de l'inclinaison de la carte montrée par le nord : entière, on ne lit plus sa direction. */
  const TILT = 0.75;

  /** Le nord se couche avec la carte, le haut au loin, et grandit pour rester lisible. */
  const north = $derived.by(() => {
    const turn = `rotate(${-orientation.bearing}deg)`;
    const tilt = orientation.pitch * TILT;
    // À plat, une rotation simple : le dessin reste plus net.
    if (!tilt) return turn;
    const grow = 1 / Math.sqrt(Math.cos((tilt * Math.PI) / 180));
    return `scale(${grow}) perspective(60px) rotateX(${tilt}deg) ${turn}`;
  });

  const actions = [
    { icon: 'zoom-avant', text: m.zoom_in(), run: () => zoomCenter(1) },
    { icon: 'zoom-arriere', text: m.zoom_out(), run: () => zoomCenter(-1) },
    { icon: 'nord', text: m.north_up(), run: northUp },
  ];
</script>

<div class="panel" role="group" aria-label={m.zoom_label()}>
  {#each actions as { icon, text, run } (icon)}
    <button aria-label={text} onclick={run}>
      <span style:transform={icon === 'nord' ? north : undefined}>
        <Icon name={icon} />
      </span>
      <span class="tip" aria-hidden="true">{text}</span>
    </button>
  {/each}
</div>

<style>
  div {
    right: var(--panneau-marge);
    bottom: 45px;
    display: grid;
  }

  button {
    position: relative;
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
  }

  button + button {
    border-top: 1px solid var(--couleur-filet);
  }

  button:hover {
    background: var(--couleur-retrait);
  }

  .tip {
    right: calc(100% + 8px);
  }
</style>
