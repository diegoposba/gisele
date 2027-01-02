<script lang="ts">
  // Rangée de la fenêtre Flux : une connexion, ou une couche d'un service. Ses icônes paraissent au
  // passage de la souris ou du clavier.
  import type { Snippet } from 'svelte';

  type Props = {
    name: string;
    detail: string;
    /** `undefined` : elle mène ailleurs, au lieu de se choisir. */
    pressed?: boolean;
    onclick: () => void;
    ondblclick?: () => void;
    /** Deux icônes au plus. */
    tools?: Snippet;
  };
  let { name, detail, pressed, onclick, ondblclick, tools }: Props = $props();
</script>

<div class="line">
  <button class="row" aria-pressed={pressed} {onclick} {ondblclick}>
    <strong title={name}>{name}</strong>
    <span class="detail" title={detail}>{detail}</span>
  </button>
  {#if tools}<div class="tools">{@render tools()}</div>{/if}
</div>

<style>
  .line {
    position: relative;
    height: 100%;
  }

  .row {
    display: grid;
    align-content: center;
    width: 100%;
    height: 100%;
    /* Place des icônes, même cachées : le nom ne bouge pas. */
    padding: 0 86px 0 22px;
    text-align: left;
  }

  strong,
  .detail {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  strong {
    font-weight: 600;
  }

  .line:hover .row {
    background: var(--couleur-retrait);
  }

  .line .row[aria-pressed='true'] {
    background: var(--couleur-choix);
  }

  .row:focus-visible {
    outline-offset: -2px;
  }

  .tools {
    position: absolute;
    inset: 0 12px 0 auto;
    display: flex;
    align-items: center;
    /* Entre les icônes, c'est encore la rangée. */
    pointer-events: none;
  }

  .tools :global(button) {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    color: var(--couleur-texte-2);
    opacity: 0;
    pointer-events: auto;
  }

  .tools :global(button:hover) {
    color: var(--couleur-texte);
  }

  /* Une épingle posée se voit toujours. */
  .line:hover .tools :global(button),
  .line:has(:focus-visible) .tools :global(button),
  .tools :global(.pinned) {
    opacity: 1;
  }

  .tools :global(.pinned) {
    color: var(--couleur-accent-texte);
  }

  /* Dit que la rangée mène à une autre liste. */
  .tools :global(.leads) {
    display: grid;
    place-items: center;
    width: 32px;
    color: var(--couleur-texte-2);
    transform: rotate(-90deg);
  }
</style>
