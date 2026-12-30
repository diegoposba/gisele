<script lang="ts">
  import type { Snippet } from 'svelte';
  import EyeButton from './EyeButton.svelte';
  import { addsToSelection } from './keys';
  import { describeLayer, isLost, isTable, type Layer, type LayerGroup } from './layers';
  import NameField from './NameField.svelte';
  import OpacityField from './OpacityField.svelte';
  import { m } from './paraglide/messages.js';

  type Props = {
    layer: Layer;
    group: LayerGroup | null;
    selected: boolean;
    /** Celle que montrent la symbologie et la table, parmi les couches sélectionnées. */
    active: boolean;
    renaming: boolean;
    /** La souris tient la couche, pour la changer de place. */
    held: boolean;
    /** Décalage vertical pendant un déplacement, en pixels. */
    shift: number;
    /** `more` : l'ajoute à la sélection, ou l'en retire. */
    onselect: (more: boolean) => void;
    /** Clic sur sa couleur, ou sur la marge d'un tableau. */
    onstyle: () => void;
    /** Clic droit, ou touche Menu du clavier, à cet endroit de la fenêtre. */
    onmenu: (x: number, y: number) => void;
    /** Raccourcis communs aux couches et aux groupes. */
    onkeydown: (event: KeyboardEvent) => void;
    onrenamed: (name: string | null, refocus: boolean) => void;
    /** Tableaux reliés à la couche. */
    children: Snippet;
  };
  let {
    layer,
    group,
    selected,
    active,
    renaming,
    held,
    shift,
    onselect,
    onstyle,
    onmenu,
    onkeydown,
    onrenamed,
    children,
  }: Props = $props();

  const flat = $derived(isTable(layer));
  const concealed = $derived(!flat && (!layer.visible || group?.visible === false));
  const detail = $derived(describeLayer(layer));

  function contextmenu(event: MouseEvent) {
    // Dans le champ de saisie, le menu du système reste utile pour coller.
    if (renaming) return;
    event.preventDefault();
    onmenu(event.clientX, event.clientY);
  }
</script>

<li
  class={{ selected, held, inside: group, concealed, lost: isLost(layer) }}
  style:transform={shift ? `translateY(${shift}px)` : undefined}
  oncontextmenu={contextmenu}
>
  <button
    class={['stratum', layer.kind ?? 'table']}
    style:--layer="rgb({layer.style.color.join(' ')})"
    aria-label={flat ? m.table_open({ name: layer.name }) : m.style_open({ name: layer.name })}
    title={flat ? m.tool_table() : m.layer_style()}
    onclick={(event) => (addsToSelection(event) ? onselect(true) : onstyle())}
  ></button>
  {#if renaming}
    <div class="content">
      <NameField name={layer.name} label={m.layer_name_label()} {onrenamed} />
      <span class="detail">{detail}</span>
    </div>
  {:else}
    <button
      id="layer-{layer.id}"
      class="content"
      aria-pressed={selected}
      onclick={(event) => onselect(addsToSelection(event))}
      aria-keyshortcuts="F2 Alt+ArrowUp Alt+ArrowDown"
      {onkeydown}
    >
      <!-- Un nom long est coupé : l'infobulle le donne en entier. -->
      <strong title={layer.name}>{layer.name}</strong>
      <span class="detail">{detail}</span>
    </button>
  {/if}
  {#if !flat}
    <EyeButton id={layer.id} visible={layer.visible} />
    {#if active}<OpacityField {layer} />{/if}
  {/if}
  {@render children()}
</li>

<style>
  li {
    position: relative;
    border-top: 1px solid var(--couleur-filet);
  }

  /* Dans un groupe : en retrait, le long d'une marge de la couleur de sa ligne. */
  .inside {
    border-left: 12px solid var(--couleur-retrait);
  }

  .content {
    display: grid;
    width: 100%;
    padding: 9px 50px 11px 44px;
    text-align: left;
  }

  .content:where(button):hover {
    background: var(--couleur-retrait);
  }

  button:focus-visible {
    outline-offset: -2px;
  }

  .selected > .content {
    background: var(--couleur-choix);
  }

  /* Tenue par la souris, elle passe au-dessus des autres. */
  .held {
    z-index: 1;
    box-shadow: var(--ombre-panneau);
  }

  .held > .content {
    background: var(--couleur-choix);
  }

  strong {
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .concealed > .content strong {
    color: var(--couleur-texte-2);
    font-weight: 400;
  }

  .lost > .content .detail {
    color: var(--couleur-alerte);
  }

  .concealed .stratum {
    opacity: 0.3;
  }

  /* Colonne de couleur : les couches s'empilent comme des strates (docs/DA.md). */
  .stratum {
    position: absolute;
    inset: 0 auto 0 0;
    width: var(--strate-largeur);
    border-right: 1px solid var(--couleur-filet);
    background: var(--layer);
  }

  .stratum:hover {
    box-shadow: inset 0 0 0 2px var(--couleur-texte);
  }

  .lines {
    background: linear-gradient(var(--layer), var(--layer)) center / 4px 100% no-repeat;
  }

  /* Vide : un tableau n'est pas sur la carte. */
  .table {
    background: none;
  }

  /* En face du nom, même quand la rangée s'allonge. */
  .points {
    background: radial-gradient(circle at 50% 27.5px, var(--layer) 6px, transparent 6.5px);
  }
</style>
