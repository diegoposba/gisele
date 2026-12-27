<script lang="ts">
  // Fenêtre au centre, pour une question à régler avant de continuer.
  import type { Snippet } from 'svelte';
  import { m } from './paraglide/messages.js';

  type Props = {
    title: string;
    /** Un clic à côté ferme la fenêtre. */
    dismissable?: boolean;
    onclose: () => void;
    /** Bouton qui ferme la fenêtre, « Annuler » par défaut. */
    cancel?: string;
    children: Snippet;
    /** Bouton qui valide, à droite. */
    action?: Snippet;
  };
  let {
    title,
    dismissable = true,
    onclose,
    cancel = m.cancel(),
    children,
    action,
  }: Props = $props();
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
    <footer>
      <button class="button" onclick={onclose}>{cancel}</button>
      {@render action?.()}
    </footer>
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

  dialog::backdrop {
    background: oklch(0.25 0.035 45 / 0.28);
  }

  .body {
    display: flex;
    flex-direction: column;
    max-height: min(640px, calc(100vh - 32px));
  }

  h2 {
    padding: 18px 22px 8px;
  }

  footer {
    display: flex;
    gap: 10px;
    justify-content: end;
    padding: 12px 22px 16px;
    border-top: 1px solid var(--couleur-filet);
  }
</style>
