<script lang="ts">
  // Panneau de la colonne de droite. Son titre reste en place quand le contenu défile.
  import type { Snippet } from 'svelte';
  import { m } from './paraglide/messages.js';

  type Props = {
    id: string;
    title: string;
    children: Snippet;
    onclose: () => void;
    /** Laisse sa place aux autres panneaux quand la fenêtre est trop petite. */
    yields?: boolean;
  };
  let { id, title, children, onclose, yields = false }: Props = $props();

  function keydown(event: KeyboardEvent) {
    if (event.key !== 'Escape') return;
    // Échap ferme ce panneau, et lui seul.
    event.stopPropagation();
    onclose();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions (Échap seulement) -->
<section {id} class={['panel', { yields }]} aria-labelledby="{id}-title" onkeydown={keydown}>
  <header>
    <h2 id="{id}-title">{title}</h2>
    <button onclick={onclose}>{m.close()}</button>
  </header>
  <div>{@render children()}</div>
</section>

<style>
  section {
    position: static;
    display: flex;
    flex-direction: column;
    min-height: 0;
    pointer-events: auto;
  }

  .yields {
    flex-shrink: 9999;
    min-height: 160px;
  }

  header {
    display: flex;
    flex: none;
    align-items: baseline;
    justify-content: space-between;
    padding: 16px 18px 10px;
  }

  button {
    color: var(--couleur-accent-texte);
    font-size: 13px;
    font-weight: 600;
  }

  button:hover {
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  div {
    min-height: 0;
    padding: 4px 18px 16px;
    overflow: auto;
    scrollbar-width: thin;
  }
</style>
