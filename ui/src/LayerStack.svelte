<script lang="ts">
  // Liste des couches : choisir, renommer, et changer l'ordre en les glissant ou avec Alt et les flèches.
  import { tick } from 'svelte';
  import LayerRow from './LayerRow.svelte';
  import { moveLayer, renameLayer, type Layer } from './layers';

  type Props = {
    /** De bas en haut, comme elles sont dessinées. */
    layers: Layer[];
    selected: number | null;
    /** Couche dont on saisit le nom. */
    renaming: number | null;
    onmenu: (id: number, x: number, y: number) => void;
  };
  let { layers, selected = $bindable(), renaming = $bindable(), onmenu }: Props = $props();

  /** En dessous, c'est un clic un peu tremblé, pas un déplacement. */
  const THRESHOLD = 4;
  /** Près d'un bord, la liste défile : largeur de la zone, et pixels par seconde. */
  const EDGE = 28;
  const EDGE_SPEED = 420;

  let box = $state<HTMLElement>();
  let rows = $state<HTMLElement>();
  /** Ordre demandé, de haut en bas : montré tout de suite, sans attendre Rust. */
  let wanted = $state<number[] | null>(null);
  /** Bouton de la souris enfoncé sur une couche. */
  let press: { rank: number; pointer: number; from: number; y: number; scroll: number } | null =
    null;
  /** Déplacement en cours : rang de départ, rang visé, et décalage de la couche tenue. */
  let drag = $state<{ from: number; to: number; offset: number } | null>(null);
  /** Places des couches au début du déplacement. */
  let places: { top: number; bottom: number }[] = [];
  /** Heure de l'image précédente, pour défiler à la même vitesse sur tous les écrans. */
  let last = 0;

  // La couche du dessus en premier, comme on les voit sur la carte.
  const shown = $derived.by(() => {
    const byId = new Map(layers.map((layer) => [layer.id, layer]));
    const order = wanted ?? layers.map(({ id }) => id).reverse();
    return order.flatMap((id) => byId.get(id) ?? []);
  });

  // La liste de Rust fait foi : elle remplace l'ordre demandé, et interrompt un déplacement.
  $effect(() => {
    if (!layers) return;
    wanted = null;
    drag = null;
    press = null;
  });

  async function reorder(from: number, to: number) {
    if (from === to || to < 0 || to >= shown.length) return;
    const order = shown.map(({ id }) => id);
    const [id] = order.splice(from, 1);
    order.splice(to, 0, id);
    wanted = order;
    moveLayer(id, order.length - 1 - to);
    // Déplacer la ligne dans la page lui fait perdre le clavier.
    await tick();
    document.getElementById(`layer-${id}`)?.focus();
  }

  function pointerdown(event: PointerEvent) {
    const row = (event.target as HTMLElement).closest('li');
    if (event.button !== 0 || !row || !rows || !box) return;
    const rank = [...rows.children].indexOf(row);
    if (shown[rank].id === renaming) return;
    const y = event.clientY;
    press = { rank, pointer: event.pointerId, from: y, y, scroll: box.scrollTop };
  }

  function pointermove(event: PointerEvent) {
    if (press?.pointer !== event.pointerId) return;
    press.y = event.clientY;
    if (drag || !rows || Math.abs(press.y - press.from) < THRESHOLD) return;
    places = [...rows.children].map((row) => {
      const { top, bottom } = row.getBoundingClientRect();
      return { top, bottom };
    });
    // Le déplacement continue même si la souris sort du panneau ou de la fenêtre.
    rows.setPointerCapture(event.pointerId);
    selected = shown[press.rank].id;
    drag = { from: press.rank, to: press.rank, offset: 0 };
    last = performance.now();
    requestAnimationFrame(follow);
  }

  /** À chaque image : la couche tenue suit la souris, les autres lui font une place. */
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
    // Elle ne quitte ni la liste, ni la partie visible du panneau.
    const highest = Math.max(places[0].top, edges.top + scrolled);
    const lowest = Math.min(places[places.length - 1].bottom, edges.bottom + scrolled);
    const moved = press.y - press.from + scrolled;
    const offset = Math.max(highest - held.top, Math.min(moved, lowest - held.bottom));
    const middle = ({ top, bottom }: { top: number; bottom: number }) => (top + bottom) / 2;
    // Une couche cède sa place dès que le bord de l'autre dépasse son milieu.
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
    if (done && event.type === 'pointerup') void reorder(done.from, done.to);
  }

  /** Échap remet la couche à sa place, sans rien fermer d'autre. */
  function escape(event: KeyboardEvent) {
    if (event.key !== 'Escape' || !drag) return;
    event.stopPropagation();
    drag = null;
    press = null;
  }

  /** Décalage d'une ligne pendant un déplacement. */
  function shift(rank: number) {
    if (!drag) return 0;
    const { from, to, offset } = drag;
    if (rank === from) return offset;
    const height = places[from].bottom - places[from].top;
    if (rank > from && rank <= to) return -height;
    if (rank < from && rank >= to) return height;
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
    {#each shown as layer, rank (layer.id)}
      <LayerRow
        {layer}
        selected={layer.id === selected}
        renaming={layer.id === renaming}
        held={drag?.from === rank}
        shift={shift(rank)}
        onselect={() => (selected = layer.id)}
        onmenu={(x, y) => onmenu(layer.id, x, y)}
        onrename={() => (renaming = layer.id)}
        onrenamed={(name, refocus) => renamed(layer.id, name, refocus)}
        onmove={(step) => reorder(rank, rank + step)}
      />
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
