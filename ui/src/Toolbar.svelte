<script lang="ts">
  // Barre de raccourcis, cachée sous la barre du haut : un bord dépasse, elle descend au survol.
  import Icon from './Icon.svelte';
  import Menu from './Menu.svelte';
  import type { Group, Shortcut } from './menus';
  import { m } from './paraglide/messages.js';

  type Props = {
    shortcuts: Shortcut[];
    pinned: boolean;
    onpin: () => void;
    /** Largeurs prises par les panneaux : la barre ne les recouvre jamais. */
    left: number;
    right: number;
  };
  let { shortcuts, pinned, onpin, left, right }: Props = $props();

  /** Largeur d'un emplacement, puis celle des marges et de l'épingle, en pixels. */
  const SLOT = 36;
  const EDGES = 49;
  /** Largeur maximale d'un choix, voir Menu.svelte. */
  const MENU_WIDTH = 340;
  const OPEN_DELAY = 100;
  const CLOSE_DELAY = 350;
  const MORE = 'autres';

  let windowWidth = $state(window.innerWidth);
  let hovered = $state(false);
  let focused = $state(false);
  /** Emplacement dont le choix est ouvert, désigné par son icône. */
  let open = $state<string | null>(null);
  let focus = $state<'first'>();
  let buttons = $state<Record<string, HTMLButtonElement>>({});
  let timer: ReturnType<typeof setTimeout> | undefined;

  const down = $derived(pinned || hovered || focused || open !== null);
  const room = $derived(windowWidth - left - right);
  const capacity = $derived(Math.max(1, Math.floor((room - EDGES) / SLOT)));
  // Trop étroit : le dernier emplacement déroule ceux qui ne tiennent pas.
  const slots = $derived<Shortcut[]>(
    capacity >= shortcuts.length
      ? shortcuts
      : [
          ...shortcuts.slice(0, capacity - 1),
          { text: m.shortcuts_more(), icon: MORE, groups: gather(shortcuts.slice(capacity - 1)) },
        ],
  );
  const width = $derived(slots.length * SLOT + EDGES);
  /** Centrée dans la fenêtre, ou poussée par un panneau. */
  const x = $derived(
    Math.max(left, Math.min((windowWidth - width) / 2, windowWidth - right - width)),
  );

  /** Réunit des raccourcis en une seule liste ; un choix garde son titre. */
  function gather(rest: Shortcut[]): Group[] {
    const groups: Group[] = [];
    for (const shortcut of rest) {
      const last = groups.at(-1);
      if (shortcut.groups) {
        groups.push({ title: shortcut.text, items: shortcut.groups.flatMap((g) => g.items) });
      } else if (last && !last.title) last.items.push(shortcut);
      else groups.push({ items: [shortcut] });
    }
    return groups;
  }

  function hover(next: boolean) {
    clearTimeout(timer);
    timer = setTimeout(() => (hovered = next), next ? OPEN_DELAY : CLOSE_DELAY);
  }

  function click(event: MouseEvent, { icon, groups, run }: Shortcut) {
    if (!groups) return run?.();
    focus = event.detail === 0 ? 'first' : undefined;
    open = open === icon ? null : icon;
  }

  function close(refocus: boolean) {
    if (refocus && open) buttons[open]?.focus();
    open = null;
  }

  function keydown(event: KeyboardEvent) {
    const step = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
    if (!step || open) return;
    event.preventDefault();
    const all = [...(event.currentTarget as HTMLElement).querySelectorAll('button')];
    const current = all.indexOf(document.activeElement as HTMLButtonElement);
    all[(current + step + all.length) % all.length].focus();
  }

  $effect(() => () => clearTimeout(timer));
</script>

<svelte:window bind:innerWidth={windowWidth} />

<div
  class={['bar', { down }]}
  style:left="{x}px"
  style:width="{width}px"
  role="toolbar"
  tabindex="-1"
  aria-label={m.shortcuts_label()}
  onpointerenter={() => hover(true)}
  onpointerleave={() => hover(false)}
  onfocusin={(event) => (focused = (event.target as HTMLElement).matches(':focus-visible'))}
  onfocusout={() => (focused = false)}
  onkeydown={keydown}
>
  {#each slots as slot, i (slot.icon)}
    <div class="slot">
      <button
        bind:this={buttons[slot.icon]}
        aria-label={slot.text}
        aria-disabled={!slot.run && !slot.groups}
        aria-pressed={slot.checked}
        aria-haspopup={slot.groups && 'menu'}
        aria-expanded={slot.groups && open === slot.icon}
        onclick={(event) => click(event, slot)}
      >
        {#if slot.icon === MORE}
          <span class="dots" aria-hidden="true"></span>
        {:else}
          <Icon name={slot.icon} />
          {#if slot.groups}<span class="corner" aria-hidden="true"></span>{/if}
        {/if}
      </button>
      {#if open === slot.icon && slot.groups}
        <div class={['list', { flip: x + i * SLOT + MENU_WIDTH > windowWidth }]}>
          <Menu
            label={slot.text}
            groups={slot.groups}
            {focus}
            opener={buttons[slot.icon]}
            onclose={close}
          />
        </div>
      {:else}
        <span class="tip" aria-hidden="true">
          {slot.text}{#if slot.soon}<span class="soon">{m.soon()}</span>{/if}
        </span>
      {/if}
    </div>
  {/each}
  <div class="slot pin">
    <button aria-label={m.shortcuts_pin()} aria-pressed={pinned} onclick={onpin}>
      <Icon name="epingler" />
    </button>
    <span class="tip" aria-hidden="true">{m.shortcuts_pin()}</span>
  </div>
</div>

<style>
  /* La barre du haut finit à 68 px : la barre de raccourcis glisse derrière elle, 8 px dépassent. */
  .bar {
    position: fixed;
    top: 68px;
    z-index: 1;
    display: flex;
    align-items: center;
    height: 44px;
    padding: 0 6px;
    background: var(--couleur-retrait);
    box-shadow: var(--ombre-panneau);
    transform: translateY(-36px);
    transition: transform 160ms ease-out;
  }

  .bar:focus {
    outline: none;
  }

  .down {
    transform: none;
  }

  .slot {
    position: relative;
    flex: none;
    transition: opacity 160ms ease-out;
  }

  /* Repliée, son bord ne sert qu'à la faire descendre : un trait le signale. */
  .bar:not(.down) .slot {
    opacity: 0;
    pointer-events: none;
  }

  .bar:not(.down)::after {
    position: absolute;
    bottom: 3px;
    left: calc(50% - 14px);
    width: 28px;
    height: 2px;
    background: var(--couleur-filet-fort);
    content: '';
  }

  button {
    position: relative;
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
  }

  button:hover,
  [aria-expanded='true'] {
    background: var(--couleur-filet);
  }

  [aria-pressed='true'],
  [aria-pressed='true']:hover {
    background: var(--couleur-accent);
    color: var(--couleur-sur-accent);
  }

  [aria-disabled='true'] {
    opacity: 0.55;
    cursor: default;
  }

  [aria-disabled='true']:hover {
    background: none;
  }

  /* Ce raccourci ouvre un choix. */
  .corner {
    position: absolute;
    right: 4px;
    bottom: 6px;
    width: 5px;
    height: 5px;
    border: solid currentColor;
    border-width: 0 1.5px 1.5px 0;
    transform: rotate(45deg);
  }

  .dots {
    width: 3px;
    height: 3px;
    background: currentColor;
    box-shadow:
      -6px 0 currentColor,
      6px 0 currentColor;
  }

  .pin {
    border-left: 1px solid var(--couleur-filet-fort);
  }

  .list {
    position: absolute;
    top: calc(100% + 4px);
    left: 0;
  }

  /* Près du bord de la fenêtre, le choix s'aligne à droite. */
  .flip {
    right: 0;
    left: auto;
  }

  /* Sans icônes dessinées, c'est l'infobulle qui dit à quoi sert l'emplacement. */
  .tip {
    position: absolute;
    top: calc(100% + 8px);
    left: 50%;
    padding: 4px 9px;
    background: var(--couleur-texte);
    color: var(--couleur-surface);
    font: 400 var(--texte-legende) var(--police-texte);
    text-align: center;
    white-space: nowrap;
    visibility: hidden;
    pointer-events: none;
    transform: translateX(-50%);
  }

  .soon {
    display: block;
    opacity: 0.75;
  }

  .down button:is(:hover, :focus-visible) + .tip {
    visibility: visible;
    transition: visibility 0s 200ms;
  }

  @media (prefers-reduced-motion: reduce) {
    .bar,
    .slot {
      transition: none;
    }
  }
</style>
