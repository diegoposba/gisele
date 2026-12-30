<script lang="ts">
  // Liste des couches et des groupes : choisir, renommer, et changer l'ordre en les glissant ou
  // avec Alt et les flèches.
  import { tick } from 'svelte';
  import GroupRow from './GroupRow.svelte';
  import JoinedRow from './JoinedRow.svelte';
  import LayerRow from './LayerRow.svelte';
  import { renameLayer, type Layer, type LayerList } from './layers';
  import { blocksFor, groupAt, linesOf, moveBlock, type Block, type Line } from './stack';

  type Props = {
    list: LayerList;
    /** Couche active. */
    active: number | null;
    /** Couches sélectionnées, dont l'active. */
    chosen: Layer[];
    /** Couche ou groupe dont on saisit le nom. */
    renaming: number | null;
    /** `more` : l'ajoute à la sélection, ou l'en retire. */
    onselect: (id: number, more: boolean) => void;
    /** Clic sur la couleur d'une couche. */
    onstyle: (id: number) => void;
    onmenu: (id: number, x: number, y: number) => void;
  };
  let { list, active, chosen, renaming = $bindable(), onselect, onstyle, onmenu }: Props = $props();

  /** En dessous, c'est un clic un peu tremblé, pas un déplacement. */
  const THRESHOLD = 4;
  /** Près d'un bord, la liste défile : largeur de la zone, et pixels par seconde. */
  const EDGE = 28;
  const EDGE_SPEED = 420;

  let box = $state<HTMLElement>();
  let rows = $state<HTMLElement>();
  /** Ordre demandé : montré tout de suite, sans attendre Rust. */
  let wanted = $state.raw<Line[] | null>(null);
  /** Bouton de la souris enfoncé sur une ligne. */
  let press: { rank: number; pointer: number; from: number; y: number; scroll: number } | null =
    null;
  /** Déplacement en cours : bloc tenu, rang visé parmi les blocs, et décalage du bloc tenu. */
  let drag = $state<{ from: number; to: number; offset: number } | null>(null);
  let blocks: Block[] = [];
  /** Places des blocs au début du déplacement. */
  let places: { top: number; bottom: number }[] = [];
  /** Heure de l'image précédente, pour défiler à la même vitesse sur tous les écrans. */
  let last = 0;

  const shown = $derived(wanted ?? linesOf(list));

  // La liste de Rust fait foi : elle remplace l'ordre demandé, et interrompt un déplacement.
  $effect(() => {
    if (!list) return;
    wanted = null;
    drag = null;
    press = null;
  });

  async function reorder(blocks: Block[], from: number, to: number) {
    if (from === to || to < 0 || to >= blocks.length) return;
    const { id } = shown[blocks[from].start];
    wanted = moveBlock(shown, list.layers, blocks, from, to);
    // Déplacer la ligne dans la page lui fait perdre le clavier.
    await tick();
    document.getElementById(`layer-${id}`)?.focus();
  }

  function shortcut(event: KeyboardEvent, rank: number) {
    const step = { ArrowUp: -1, ArrowDown: 1 }[event.key];
    if (event.key === 'F2') renaming = shown[rank].id;
    else if (event.altKey && step) {
      const { blocks, from } = blocksFor(shown, rank);
      void reorder(blocks, from, from + step);
    } else return;
    event.preventDefault();
  }

  function pointerdown(event: PointerEvent) {
    const target = event.target as HTMLElement;
    const row = target.closest('li');
    // Les champs d'une ligne, nom et opacité, gardent la souris pour eux.
    if (event.button !== 0 || !row || !rows || !box || target.closest('input')) return;
    const rank = [...rows.children].indexOf(row);
    if (shown[rank].type === 'end') return;
    const y = event.clientY;
    press = { rank, pointer: event.pointerId, from: y, y, scroll: box.scrollTop };
  }

  function pointermove(event: PointerEvent) {
    if (press?.pointer !== event.pointerId) return;
    press.y = event.clientY;
    if (drag || !rows || Math.abs(press.y - press.from) < THRESHOLD) return;
    const around = blocksFor(shown, press.rank);
    const { children } = rows;
    blocks = around.blocks;
    places = blocks.map(({ start, count }) => ({
      top: children[start].getBoundingClientRect().top,
      bottom: children[start + count - 1].getBoundingClientRect().bottom,
    }));
    // Le déplacement continue même si la souris sort du panneau ou de la fenêtre.
    rows.setPointerCapture(event.pointerId);
    drag = { from: around.from, to: around.from, offset: 0 };
    last = performance.now();
    requestAnimationFrame(follow);
  }

  /** À chaque image : le bloc tenu suit la souris, les autres lui font une place. */
  function follow(now: number) {
    if (!drag || !press || !box) return;
    const edges = box.getBoundingClientRect();
    const step = (EDGE_SPEED * Math.max(0, Math.min(now - last, 50))) / 1000;
    last = now;
    if (press.y < edges.top + EDGE) box.scrollTop -= step;
    if (press.y > edges.bottom - EDGE) box.scrollTop += step;

    const { from } = drag;
    const held = places[from];
    const scrolled = box.scrollTop - press.scroll;
    // Il ne quitte ni la liste, ni la partie visible du panneau.
    const highest = Math.max(places[0].top, edges.top + scrolled);
    const lowest = Math.min(places[places.length - 1].bottom, edges.bottom + scrolled);
    const moved = press.y - press.from + scrolled;
    const offset = Math.max(highest - held.top, Math.min(moved, lowest - held.bottom));
    const middle = ({ top, bottom }: { top: number; bottom: number }) => (top + bottom) / 2;
    // Un bloc cède sa place dès que le bord de l'autre dépasse son milieu.
    const above = places.findIndex((place) => held.top + offset < middle(place));
    const below = places.findLastIndex((place) => held.bottom + offset > middle(place));
    drag = { from, to: offset < 0 ? Math.min(above, from) : Math.max(below, from), offset };
    requestAnimationFrame(follow);
  }

  function pointerup(event: PointerEvent) {
    if (press?.pointer !== event.pointerId) return;
    const done = drag;
    drag = null;
    press = null;
    if (!done || event.type !== 'pointerup') return;
    // Choisie une fois posée : son curseur d'opacité aurait décalé la liste en route.
    const { type, id } = shown[blocks[done.from].start];
    if (type === 'layer') onselect(id, false);
    void reorder(blocks, done.from, done.to);
  }

  /** Échap remet le bloc à sa place, sans rien fermer d'autre. */
  function escape(event: KeyboardEvent) {
    if (event.key !== 'Escape' || !drag) return;
    event.stopPropagation();
    drag = null;
    press = null;
  }

  /** Bloc d'une ligne pendant un déplacement. */
  function blockOf(rank: number) {
    return blocks.findIndex(({ start, count }) => rank >= start && rank < start + count);
  }

  function isHeld(rank: number) {
    return drag !== null && blockOf(rank) === drag.from;
  }

  /** Décalage d'une ligne pendant un déplacement. */
  function shift(rank: number) {
    if (!drag) return 0;
    const { from, to, offset } = drag;
    const block = blockOf(rank);
    if (block === from) return offset;
    const height = places[from].bottom - places[from].top;
    if (block > from && block <= to) return -height;
    if (block < from && block >= to) return height;
    return 0;
  }

  async function renamed(id: number, name: string | null, refocus: boolean) {
    // Retirer le champ lui fait perdre le clavier, ce qui rappelle cette fonction.
    if (renaming !== id) return;
    renaming = null;
    if (name !== null) renameLayer(id, name);
    if (!refocus) return;
    await tick();
    document.getElementById(`layer-${id}`)?.focus();
  }
</script>

<svelte:window
  onpointermove={pointermove}
  onpointerup={pointerup}
  onpointercancel={pointerup}
  onkeydowncapture={escape}
/>

<div class="box" bind:this={box}>
  <ul bind:this={rows} class={{ dragging: drag }} onpointerdown={pointerdown}>
    {#each shown as line, rank (`${line.type} ${line.id}`)}
      {#if line.type === 'layer'}
        <LayerRow
          layer={line.layer}
          group={groupAt(shown, rank)}
          selected={chosen.includes(line.layer)}
          active={line.id === active}
          renaming={line.id === renaming}
          held={isHeld(rank)}
          shift={shift(rank)}
          onselect={(more) => onselect(line.id, more)}
          onstyle={() => onstyle(line.id)}
          onmenu={(x, y) => onmenu(line.id, x, y)}
          onkeydown={(event) => shortcut(event, rank)}
          onrenamed={(name, refocus) => renamed(line.id, name, refocus)}
        >
          {#each line.tables as { table, again } (table.id)}
            <JoinedRow
              {table}
              {again}
              selected={chosen.includes(table)}
              renaming={table.id === renaming && !again}
              onselect={(more) => onselect(table.id, more)}
              onmenu={(x, y) => onmenu(table.id, x, y)}
              onrename={() => (renaming = table.id)}
              onrenamed={(name, refocus) => renamed(table.id, name, refocus)}
            />
          {/each}
        </LayerRow>
      {:else if line.type === 'group'}
        <GroupRow
          group={line.group}
          layers={line.layers}
          renaming={line.id === renaming}
          held={isHeld(rank)}
          shift={shift(rank)}
          onmenu={(x, y) => onmenu(line.id, x, y)}
          onkeydown={(event) => shortcut(event, rank)}
          onrenamed={(name, refocus) => renamed(line.id, name, refocus)}
        />
      {:else}
        <li
          class={['end', { held: isHeld(rank) }]}
          style:transform="translateY({shift(rank)}px)"
        ></li>
      {/if}
    {/each}
  </ul>
</div>

<style>
  .box {
    min-height: 0;
    overflow: auto;
    font: 400 var(--texte-interface) var(--police-texte);
    scrollbar-width: thin;
  }

  /* Ferme le cadre d'un groupe : au-dessus on est dedans, en dessous on est dehors. */
  .end {
    height: 9px;
    border-top: 1px solid var(--couleur-filet);
    background: var(--couleur-retrait);
  }

  .end.held {
    z-index: 1;
  }

  .dragging,
  .dragging :global(*) {
    cursor: grabbing;
  }

  .dragging :global(li:not(.held)) {
    transition: transform 120ms ease-out;
  }

  @media (prefers-reduced-motion: reduce) {
    .dragging :global(li:not(.held)) {
      transition: none;
    }
  }
</style>
