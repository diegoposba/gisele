<script lang="ts">
  // Menus déroulants de la barre du haut : au survol après un court délai, tout de suite au clic.
  import Menu from './Menu.svelte';
  import type { MenuContent } from './menus';
  import { m } from './paraglide/messages.js';

  let { menus }: { menus: MenuContent[] } = $props();

  /** Traverser la barre ne doit rien ouvrir. */
  const OPEN_DELAY = 180;
  /** Un petit écart de la souris ne doit pas refermer le menu. */
  const CLOSE_DELAY = 250;

  let open = $state<string | null>(null);
  let focus = $state<'first'>();
  /** Ouvert par un clic ou au clavier : le menu reste quand la souris s'éloigne. */
  let held = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let buttons = $state<Record<string, HTMLButtonElement>>({});

  function show(id: string, keyboard = false) {
    clearTimeout(timer);
    open = id;
    focus = keyboard ? 'first' : undefined;
  }

  function close(refocus = false) {
    clearTimeout(timer);
    if (refocus && open) buttons[open]?.focus();
    open = null;
    held = false;
  }

  function enter(id: string) {
    clearTimeout(timer);
    if (open === id) return;
    if (open) show(id);
    else timer = setTimeout(() => show(id), OPEN_DELAY);
  }

  function leave() {
    clearTimeout(timer);
    if (!held) timer = setTimeout(close, CLOSE_DELAY);
  }

  function click(event: MouseEvent, id: string) {
    if (open === id && held) return close();
    held = true;
    // `detail` vaut 0 quand le clic vient du clavier.
    show(id, event.detail === 0);
  }

  function keydown(event: KeyboardEvent, id: string) {
    const step = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
    if (step) {
      const next =
        menus[(menus.findIndex((menu) => menu.id === id) + step + menus.length) % menus.length];
      if (open) show(next.id, true);
      else buttons[next.id].focus();
    } else if (event.key === 'ArrowDown' && document.activeElement === buttons[id]) {
      held = true;
      show(id, true);
    } else return;
    event.preventDefault();
  }

  $effect(() => () => clearTimeout(timer));
</script>

<nav aria-label={m.menus_label()} onpointerleave={leave}>
  {#each menus as { id, title, groups } (id)}
    <!-- svelte-ignore a11y_no_static_element_interactions (les boutons font le reste) -->
    <div onpointerenter={() => enter(id)} onkeydown={(event) => keydown(event, id)}>
      <button
        bind:this={buttons[id]}
        aria-haspopup="menu"
        aria-expanded={open === id}
        onclick={(event) => click(event, id)}
      >
        {title}
      </button>
      {#if open === id}
        <div class="list">
          <Menu label={title} {groups} {focus} opener={buttons[id]} onclose={close} />
        </div>
      {/if}
    </div>
  {/each}
</nav>

<style>
  nav,
  nav > div {
    display: flex;
    align-items: center;
    align-self: stretch;
  }

  nav > div {
    position: relative;
  }

  button {
    padding: 5px 10px;
  }

  button:hover,
  [aria-expanded='true'] {
    background: var(--couleur-retrait);
  }

  /* Collé à la barre : la souris passe du bouton au menu sans le quitter. */
  .list {
    position: absolute;
    top: 100%;
    left: 0;
  }
</style>
