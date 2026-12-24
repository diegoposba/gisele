<script lang="ts">
  // Mention d'OpenStreetMap. Ses conditions d'utilisation demandent qu'elle reste visible sur la
  // carte, sans clic : la forme courte suffit, la forme complète est dans le choix du fond.
  import { m } from './paraglide/messages.js';

  let { onclick }: { onclick: () => void } = $props();
</script>

<button {onclick}>{m.attribution_short()}</button>

<style>
  /* Posée sur la barre du bas, dans la bande de 16 px que les panneaux laissent toujours libre. */
  button {
    position: fixed;
    bottom: 29px;
    left: 0;
    padding: 0 8px 0 12px;
    background: var(--couleur-surface);
    color: var(--couleur-texte-2);
    font: 400 11px/16px var(--police-texte);
  }

  button:hover {
    color: var(--couleur-accent-texte);
    text-decoration: underline;
    text-underline-offset: 2px;
  }

  button:focus-visible {
    outline-offset: -2px;
  }
</style>
