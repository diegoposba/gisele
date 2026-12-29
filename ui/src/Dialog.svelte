<script lang="ts">
  // Fenêtre au centre, pour une question à régler avant de continuer.
  import type { Snippet } from 'svelte';
  import CloseButton from './CloseButton.svelte';

  type Props = {
    title: string;
    /** Un clic à côté ferme la fenêtre. */
    dismissable?: boolean;
    /** Pour un contenu sur deux colonnes. */
    wide?: boolean;
    onclose: () => void;
    children: Snippet;
    /** Boutons qui répondent à la question. */
    action?: Snippet;
  };
  let { title, dismissable = true, wide = false, onclose, children, action }: Props = $props();
  const id = $props.id();

  function show(dialog: HTMLDialogElement) {
    // Le clavier reste dans la fenêtre, et revient ensuite là où il était.
    const before = document.activeElement;
    dialog.showModal();
    return () => {
      if (before instanceof HTMLElement) before.focus();
    };
  }

  function keydown(event: KeyboardEvent) {
    if (event.key !== 'Escape') return;
    // Échap ferme cette fenêtre, sans fermer aussi les Préférences.
    event.preventDefault();
    event.stopPropagation();
    onclose();
  }
</script>

<dialog
  class={{ wide }}
  aria-labelledby={id}
  onkeydown={keydown}
  oncancel={(event) => {
    event.preventDefault();
    onclose();
  }}
  onclick={(event) => dismissable && event.target === event.currentTarget && onclose()}
  {@attach show}
>
  <div class="body">
    <h2 {id}>{title}</h2>
    {@render children()}
    {#if action}<footer>{@render action()}</footer>{/if}
    <!-- À la fin : le clavier commence par le contenu. -->
    <div class="close"><CloseButton {onclose} /></div>
  </div>
</dialog>

<style>
  dialog {
    width: 460px;
    max-width: calc(100vw - 32px);
    max-height: calc(100vh - 32px);
    margin: auto;
    padding: 0;
    border: 0;
    background: var(--couleur-surface);
    box-shadow: var(--ombre-panneau);
    color: inherit;
  }

  .wide {
    width: 740px;
  }

  dialog::backdrop {
    background: oklch(0.25 0.035 45 / 0.28);
  }

  .body {
    display: flex;
    flex-direction: column;
    max-height: min(640px, calc(100vh - 32px));
  }

  h2 {
    padding: 18px 58px 8px 22px;
  }

  .close {
    position: absolute;
    top: 16px;
    right: 16px;
  }

  footer {
    display: flex;
    gap: 10px;
    justify-content: end;
    padding: 12px 22px 16px;
    border-top: 1px solid var(--couleur-filet);
  }
</style>
