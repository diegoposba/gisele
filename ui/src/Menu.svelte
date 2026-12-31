<script lang="ts">
  // Liste d'actions : menus du haut, clic droit sur une couche, choix d'un raccourci.
  import { tick } from 'svelte';
  import Icon from './Icon.svelte';
  import type { Group, Item } from './menus';
  import PaletteBands from './PaletteBands.svelte';
  import PaletteGrid from './PaletteGrid.svelte';
  import { m } from './paraglide/messages.js';

  type Props = {
    label: string;
    groups: Group[];
    /** Où va le clavier à l'ouverture : la liste, sa première entrée, le choix actuel, ou nulle part. */
    focus?: 'list' | 'first' | 'current';
    /** Bouton qui ouvre le menu : il décide lui-même quoi faire d'un clic. */
    opener?: HTMLElement;
    /** `refocus` : rendre le clavier à ce qui a ouvert le menu. */
    onclose: (refocus: boolean) => void;
  };
  let { label, groups, focus, opener, onclose }: Props = $props();

  /** Traverser la liste n'ouvre rien. */
  const OPEN_DELAY = 120;
  /** Le temps d'aller vers les choix en biais, en passant sur d'autres entrées. */
  const CLOSE_DELAY = 250;

  /** Au-delà, une lettre tapée commence un autre mot. */
  const TYPING_DELAY = 1000;
  /** Vide gardé sous les choix, au bord de la fenêtre. */
  const MARGIN = 8;

  let box = $state<HTMLElement>();
  let list = $state<HTMLElement>();
  /** Entrée dont les choix sont montrés sur le côté : son groupe, puis son rang. */
  let side = $state<[number, number] | null>(null);
  /** Noms de polices, chacun dans la sienne : les dessiner tous d'un coup prendrait du temps. */
  const sampled = $derived(
    groups.reduce((count, { items }) => count + items.filter(({ css }) => css).length, 0) > 20,
  );
  const beside = $derived(side && groups[side[0]]?.items[side[1]]);
  /** Hauteur de cette entrée dans le menu. */
  let level = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;

  $effect(() => () => clearTimeout(timer));

  $effect(() => {
    // Longue liste : son choix actuel est sous les yeux dès l'ouverture.
    const current = list?.querySelector<HTMLElement>('[aria-checked="true"]');
    current?.scrollIntoView({ block: 'nearest' });
    if (focus === 'list') list?.focus();
    if (focus === 'first') entries()[0]?.focus();
    if (focus === 'current') (current ?? entries()[0])?.focus();
  });

  function entries(menu: Element | null | undefined = list) {
    return [...(menu?.querySelectorAll('button') ?? [])];
  }

  function open(place: [number, number], entry: HTMLElement) {
    clearTimeout(timer);
    level = entry.getBoundingClientRect().top - box!.getBoundingClientRect().top;
    side = place;
  }

  /** Au survol d'une entrée de la liste. */
  function hover(item: Item, place: [number, number], entry: HTMLElement) {
    clearTimeout(timer);
    if (item === beside) return;
    const next = () => (item.choices ? open(place, entry) : (side = null));
    timer = setTimeout(next, side ? CLOSE_DELAY : OPEN_DELAY);
  }

  async function enter(place: [number, number], entry: HTMLElement) {
    open(place, entry);
    await tick();
    entries(box?.querySelector('.side'))[0]?.focus();
  }

  /** Pose les choix à droite de leur entrée, ou à gauche si la place manque. */
  function settle(menu: HTMLElement) {
    const { top, right } = box!.getBoundingClientRect();
    const { width, height } = menu.getBoundingClientRect();
    const inset = parseFloat(getComputedStyle(menu.firstElementChild!).paddingTop);
    const lowest = window.innerHeight - MARGIN - height - top;
    menu.style.top = `${Math.min(level - inset, lowest)}px`;
    menu.style[right + width > window.innerWidth ? 'right' : 'left'] = '100%';
  }

  function click(event: MouseEvent, item: Item, place: [number, number] | null) {
    if (item.choices && place) {
      const entry = event.currentTarget as HTMLElement;
      // `detail` vaut 0 quand le clic vient du clavier.
      if (event.detail === 0) void enter(place, entry);
      else open(place, entry);
    }
    if (!item.run) return;
    onclose(true);
    item.run();
  }

  /** Flèche droite pour entrer dans les choix, gauche pour en sortir. */
  function across(event: KeyboardEvent, item: Item, place: [number, number] | null) {
    if (event.key === 'ArrowRight' && item.choices && place) {
      void enter(place, event.currentTarget as HTMLElement);
    } else if (event.key === 'ArrowLeft' && !place) {
      list?.querySelector<HTMLElement>('[aria-expanded="true"]')?.focus();
      side = null;
    } else return;
    event.preventDefault();
    event.stopPropagation();
  }

  /** Début du mot tapé, et quand on l'a tapé. */
  let typed = '';
  let typedAt = 0;

  /** Sans accents ni majuscules. */
  function plain(text: string): string {
    return text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
  }

  /** Taper un nom mène à son entrée. Faux si la touche n'écrit rien. */
  function find(event: KeyboardEvent, all: HTMLButtonElement[], current: number): boolean {
    const goes = event.timeStamp - typedAt < TYPING_DELAY;
    if (!goes) typed = '';
    const erases = event.key === 'Backspace' && typed !== '';
    const writes = event.key.length === 1 && !event.ctrlKey && !event.metaKey && !event.altKey;
    // Une espace seule choisit l'entrée ; au milieu d'un nom, elle en fait partie.
    if (!erases && (!writes || (event.key === ' ' && !typed))) return false;
    typed = erases ? typed.slice(0, -1) : typed + plain(event.key);
    typedAt = event.timeStamp;
    if (!typed) return true;
    // Une première lettre passe à l'entrée suivante, les autres précisent celle où l'on est.
    const from = Math.max(typed.length > 1 ? current : current + 1, 0);
    const order = [...all.slice(from), ...all.slice(0, from)];
    const name = (entry: HTMLElement) => plain(entry.querySelector('.text')?.textContent ?? '');
    const found =
      order.find((entry) => name(entry).startsWith(typed)) ??
      order.find((entry) => name(entry).includes(typed));
    found?.focus();
    return true;
  }

  function keydown(event: KeyboardEvent) {
    if (event.key === 'Tab') return onclose(false);
    const all = entries(event.currentTarget as Element);
    const current = all.indexOf(document.activeElement as HTMLButtonElement);
    if (find(event, all, current)) return event.preventDefault();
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

  /** Échap ferme le menu, où que soit le clavier, et rien d'autre : pas la fenêtre autour. */
  function escape(event: KeyboardEvent) {
    if (event.key !== 'Escape') return;
    event.preventDefault();
    event.stopPropagation();
    onclose(true);
  }

  function pointerdown({ target }: PointerEvent) {
    if (!box?.contains(target as Node) && !opener?.contains(target as Node)) onclose(false);
  }
</script>

<svelte:window
  onkeydowncapture={escape}
  onpointerdowncapture={pointerdown}
  onblur={() => onclose(false)}
/>

{#snippet content(groups: Group[], main: boolean)}
  {#each groups as group, i (i)}
    <div class="group" role="group" aria-label={group.title}>
      {#if group.title}<p class="detail">{group.title}</p>{/if}
      {#each group.items as item, j (j)}
        {const place = $derived<[number, number] | null>(main ? [i, j] : null)}
        <button
          role={item.checked === undefined ? 'menuitem' : 'menuitemcheckbox'}
          aria-checked={item.checked}
          aria-disabled={!item.run && !item.choices}
          aria-haspopup={item.choices && 'menu'}
          aria-expanded={item.choices && item === beside}
          title={item.soon ? m.soon() : undefined}
          tabindex="-1"
          onclick={(event) => click(event, item, place)}
          onkeydown={(event) => across(event, item, place)}
          onpointerenter={(event) => place && hover(item, place, event.currentTarget)}
        >
          {#if item.icon}<Icon name={item.icon} />{/if}
          {#if item.color}
            <span class="color" style:background="rgb({item.color.join(' ')})"></span>
          {/if}
          {#if item.bands}
            <span class="bands"><PaletteBands colors={item.bands} /></span>
          {/if}
          {#if item.grid}<PaletteGrid {...item.grid} size={38} />{/if}
          <span class="text" style={item.css}>{item.text}</span>
          {#if item.keys}<span class="detail">{item.keys}</span>{/if}
          {#if item.checked}<span class="check" aria-hidden="true"></span>{/if}
          {#if item.choices}<span class="next"><Icon name="chevron-bas" size={14} /></span>{/if}
        </button>
      {/each}
    </div>
  {/each}
{/snippet}

<div bind:this={box} class="box">
  <div
    bind:this={list}
    class={['menu', { sampled }]}
    role="menu"
    tabindex="-1"
    aria-label={label}
    onkeydown={keydown}
    onscroll={() => (side = null)}
  >
    {@render content(groups, true)}
  </div>
  {#if beside?.choices}
    {#key side}
      <div
        class="menu side"
        role="menu"
        tabindex="-1"
        aria-label={beside.text}
        onkeydown={keydown}
        onpointerenter={() => clearTimeout(timer)}
        {@attach settle}
      >
        {@render content(beside.choices, false)}
      </div>
    {/key}
  {/if}
</div>

<style>
  .box {
    position: relative;
    width: max-content;
  }

  .side {
    position: absolute;
  }

  .menu {
    width: max-content;
    min-width: 190px;
    max-width: 340px;
    /* `--place` : hauteur libre, si celui qui ouvre le menu la connaît. */
    max-height: var(--place, calc(100vh - 150px));
    overflow: auto;
    background: var(--couleur-surface);
    box-shadow: var(--ombre-panneau);
    color: var(--couleur-texte);
    font: 400 var(--texte-interface) var(--police-texte);
    scrollbar-width: thin;
  }

  /* Les entrées hors de vue ne sont pas dessinées, donc leur largeur n'est pas connue. */
  .sampled {
    width: 280px;
  }

  .sampled button {
    content-visibility: auto;
    contain-intrinsic-height: 32px;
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

  /* Un nom de groupe peut être long. */
  .text {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .color {
    flex: none;
    width: 4px;
    height: 18px;
  }

  .bands {
    flex: none;
    width: 136px;
  }

  .next {
    margin-right: -4px;
    color: var(--couleur-texte-2);
    transform: rotate(-90deg);
  }

  button:is(:hover, :focus-visible, [aria-expanded='true']) {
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
