<script lang="ts">
  // De quoi choisir une couleur : quelques-unes toutes prêtes, puis le sélecteur.
  import type { Snippet } from 'svelte';
  import { sameColor, toHex, type Rgb } from './color';
  import ColorPicker from './ColorPicker.svelte';
  import { m } from './paraglide/messages.js';

  type Props = {
    id: string;
    /** Ce que la couleur colore, pour les lecteurs d'écran. */
    label: string;
    color: Rgb;
    /** Couleurs proposées. */
    ready: Rgb[];
    oncolor: (color: Rgb) => void;
    /** Réglage placé au-dessus. */
    children?: Snippet;
  };
  let { id, label, color, ready, oncolor, children }: Props = $props();
</script>

<div {id} class="chooser" role="group" aria-label={label}>
  {@render children?.()}
  <div class="ready" role="group" aria-label={m.color_defaults()}>
    {#each ready as choice, i (i)}
      <button
        aria-label={m.color_default({ rank: i + 1, code: toHex(choice) })}
        aria-pressed={sameColor(choice, color)}
        style:background="rgb({choice.join(' ')})"
        onclick={() => oncolor(choice)}
      ></button>
    {/each}
  </div>
  <ColorPicker {color} {oncolor} />
</div>

<style>
  .chooser {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
    padding: 10px;
    background: var(--couleur-retrait);
    font: 400 var(--texte-legende) var(--police-texte);
  }

  .ready {
    display: flex;
    gap: 4px;
  }

  button {
    flex: 1;
    height: 22px;
    box-shadow: inset 0 0 0 1px rgb(0 0 0 / 0.1);
  }

  button:hover {
    outline: 1px solid var(--couleur-texte);
  }

  [aria-pressed='true'],
  button:focus-visible {
    outline: 2px solid var(--couleur-texte);
    outline-offset: 1px;
  }

  button:focus-visible {
    outline-color: var(--couleur-accent-texte);
  }
</style>
