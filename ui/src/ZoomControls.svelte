<script lang="ts">
  import Icon from './Icon.svelte';
  import { northUp, zoomCenter } from './map';
  import { m } from './paraglide/messages.js';

  /** Direction du haut de l'écran, en degrés depuis le nord. */
  let { bearing }: { bearing: number } = $props();

  const actions = [
    { icon: 'zoom-avant', text: m.zoom_in(), run: () => zoomCenter(1) },
    { icon: 'zoom-arriere', text: m.zoom_out(), run: () => zoomCenter(-1) },
    { icon: 'nord', text: m.north_up(), run: northUp },
  ];
</script>

<div class="panel" role="group" aria-label={m.zoom_label()}>
  {#each actions as { icon, text, run } (icon)}
    <button aria-label={text} onclick={run}>
      <span style:transform={icon === 'nord' ? `rotate(${-bearing}deg)` : undefined}>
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
