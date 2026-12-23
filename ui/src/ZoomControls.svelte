<script lang="ts">
  import Icon from './Icon.svelte';
  import { resetView, zoomCenter } from './map';
  import { m } from './paraglide/messages.js';

  const actions = [
    { icon: 'zoom-avant', text: m.zoom_in(), run: () => zoomCenter(1) },
    { icon: 'zoom-arriere', text: m.zoom_out(), run: () => zoomCenter(-1) },
    { icon: 'vue-depart', text: m.view_reset(), run: resetView },
  ];
</script>

<div class="panel" role="group" aria-label={m.zoom_label()}>
  {#each actions as { icon, text, run } (icon)}
    <button aria-label={text} onclick={run}>
      <Icon name={icon} />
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

  /* Infobulle immédiate : sans icônes dessinées, c'est elle qui dit à quoi sert le bouton. */
  .tip {
    position: absolute;
    right: calc(100% + 8px);
    padding: 4px 9px;
    background: var(--couleur-texte);
    color: var(--couleur-surface);
    font: 400 var(--texte-legende) var(--police-texte);
    white-space: nowrap;
    visibility: hidden;
    pointer-events: none;
  }

  button:is(:hover, :focus-visible) .tip {
    visibility: visible;
  }
</style>
