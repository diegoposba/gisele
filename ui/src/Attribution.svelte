<script lang="ts">
  // Mention d'OpenStreetMap. Ses conditions d'utilisation demandent qu'elle reste visible avec la
  // carte, sans clic : ne pas la ranger dans un menu ni dans un panneau que l'on ouvre.
  import { m } from './paraglide/messages.js';

  type Props = {
    /** Posée seule sur la carte, quand le panneau Couches est fermé. */
    floating?: boolean;
    onclick: () => void;
  };
  let { floating = false, onclick }: Props = $props();
</script>

<button class={{ panel: floating, floating }} {onclick}>{m.attribution()}</button>

<style>
  button {
    font: 400 12px/16px var(--police-texte);
    text-decoration: underline;
    text-underline-offset: 3px;
    white-space: nowrap;
  }

  button:hover {
    color: var(--couleur-accent-texte);
  }

  .floating {
    bottom: 45px;
    left: var(--panneau-marge);
    padding: 5px 10px 7px;
  }
</style>
