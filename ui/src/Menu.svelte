<script lang="ts">
  // Liste d'actions : menus du haut, clic droit sur une couche, choix d'un raccourci.
  import Icon from './Icon.svelte';
  import type { Group, Item } from './menus';
  import { m } from './paraglide/messages.js';

  type Props = {
    label: string;
    groups: Group[];
    /** Où va le clavier à l'ouverture : la liste, sa première entrée, ou nulle part. */
    focus?: 'list' | 'first';
    /** Bouton qui ouvre le menu : il décide lui-même quoi faire d'un clic. */
    opener?: HTMLElement;
    /** `refocus` : rendre le clavier à ce qui a ouvert le menu. */
    onclose: (refocus: boolean) => void;
  };
  let { label, groups, focus, opener, onclose }: Props = $props();

  let list = $state<HTMLElement>();

  $effect(() => {
    if (focus === 'list') list?.focus();
    if (focus === 'first') entries()[0]?.focus();
  });

  function entries() {
    return [...(list?.querySelectorAll('button') ?? [])];
  }

  function choose({ run }: Item) {
    if (!run) return;
    onclose(true);
    run();
  }

  function keydown(event: KeyboardEvent) {
    if (event.key === 'Tab') return onclose(false);
    const all = entries();
    const current = all.indexOf(document.activeElement as HTMLButtonElement);
    const next = {
      ArrowDown: (current + 1) % all.length,
      ArrowUp: (Math.max(current, 0) - 1 + all.length) % all.length,
      Home: 0,
      End: all.length - 1,
    }[event.key];
    if (next === undefined) return;
    event.preventDefault();
    all[next].focus();
  }

  /** Échap ferme le menu, où que soit le clavier, et rien d'autre. */
  function escape(event: KeyboardEvent) {
    if (event.key !== 'Escape') return;
    event.stopPropagation();
    onclose(true);
  }

  function pointerdown({ target }: PointerEvent) {
    if (!list?.contains(target as Node) && !opener?.contains(target as Node)) onclose(false);
  }
</script>

<svelte:window
  onkeydowncapture={escape}
  onpointerdowncapture={pointerdown}
  onblur={() => onclose(false)}
/>

<div bind:this={list} class="menu" role="menu" tabindex="-1" aria-label={label} onkeydown={keydown}>
  {#each groups as group, i (i)}
    <div class="group" role="group" aria-label={group.title}>
      {#if group.title}<p class="detail">{group.title}</p>{/if}
      {#each group.items as item (item.text)}
        <button
          role={item.checked === undefined ? 'menuitem' : 'menuitemcheckbox'}
          aria-checked={item.checked}
          aria-disabled={!item.run}
          title={item.soon ? m.soon() : undefined}
          tabindex="-1"
          onclick={() => choose(item)}
        >
          {#if item.icon}<Icon name={item.icon} />{/if}
          <span class="text">{item.text}</span>
          {#if item.checked}<span class="check" aria-hidden="true"></span>{/if}
        </button>
      {/each}
    </div>
  {/each}
</div>

<style>
  .menu {
    width: max-content;
    min-width: 190px;
    max-width: 340px;
    max-height: calc(100vh - 150px);
    overflow: auto;
    background: var(--couleur-surface);
    box-shadow: var(--ombre-panneau);
    color: var(--couleur-texte);
    font: 400 var(--texte-interface) var(--police-texte);
    scrollbar-width: thin;
  }

  .menu:focus {
    outline: none;
  }

  .group {
    padding: 6px 0;
  }

  .group + .group {
    border-top: 1px solid var(--couleur-filet);
  }

  p {
    padding: 2px 16px 4px;
  }

  button {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 6px 16px;
    text-align: left;
  }

  .text {
    flex: 1;
  }

  button:is(:hover, :focus-visible) {
    background: var(--couleur-retrait);
  }

  button:focus-visible {
    outline-offset: -2px;
  }

  [aria-disabled='true'] {
    color: var(--couleur-texte-2);
    opacity: 0.65;
    cursor: default;
  }

  [aria-disabled='true']:hover {
    background: none;
  }

  .check {
    width: 10px;
    height: 6px;
    margin-top: -3px;
    border: solid var(--couleur-accent-texte);
    border-width: 0 0 2px 2px;
    transform: rotate(-45deg);
  }
</style>
