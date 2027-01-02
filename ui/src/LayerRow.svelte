<script lang="ts">
  import type { Snippet } from 'svelte';
  import EyeButton from './EyeButton.svelte';
  import { addsToSelection } from './keys';
  import { describeLayer, isTable, isTroubled, type Layer, type LayerGroup } from './layers';
  import { paintOf, shownLegend } from './legend';
  import Legend from './Legend.svelte';
  import NameField from './NameField.svelte';
  import OpacityField from './OpacityField.svelte';
  import { m } from './paraglide/messages.js';
  import ServiceImage from './ServiceImage.svelte';
  import ServiceLegend from './ServiceLegend.svelte';
  import { imagesOf, legendOf } from './services.svelte';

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
  const legend = $derived(shownLegend(layer));

  function contextmenu(event: MouseEvent) {
    // Dans le champ de saisie, le menu du système reste utile pour coller.
    if ((event.target as HTMLElement).matches('input:not([type=range]):focus')) return;
    event.preventDefault();
    onmenu(event.clientX, event.clientY);
  }
</script>

<li
  class={{ selected, held, inside: group, concealed, lost: isTroubled(layer) }}
  style:transform={shift ? `translateY(${shift}px)` : undefined}
  oncontextmenu={contextmenu}
>
  <button
    class={['stratum', layer.images ? 'images' : (layer.kind ?? 'table'), { bands: legend }]}
    style:--layer={paintOf(layer)}
    aria-label={flat ? m.table_open({ name: layer.name }) : m.style_open({ name: layer.name })}
    title={flat ? m.tool_table() : m.layer_style()}
    onclick={(event) => (addsToSelection(event) ? onselect(true) : onstyle())}
  >
    {#if layer.images && layer.state === 'ready'}
      <ServiceImage which={{ layer: layer.id }} address={imagesOf(layer.images)} small />
    {/if}
  </button>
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
  {#if legend}
    <div class={['legend', { selected }]}>
      <Legend {layer} {legend} {onstyle} />
    </div>
  {/if}
  {#if layer.images && legendOf(layer.images)}
    <div class={['legend', { selected }]}><ServiceLegend {layer} /></div>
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

  .selected > .content,
  .legend.selected {
    background: var(--couleur-choix);
  }

  /* En retrait sous le nom de la couche, dont la colonne de couleur la borde à gauche. */
  .legend {
    padding: 0 0 8px 62px;
  }

  /* Tenue par la souris, elle passe au-dessus des autres. */
  .held {
    z-index: 1;
    background: var(--couleur-surface);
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

  /* Elle borde aussi la légende, tant que ses bandes restent des bandes. */
  .bands {
    max-height: 320px;
  }

  .stratum:hover {
    box-shadow: inset 0 0 0 2px var(--couleur-texte);
  }

  .lines::before,
  .points::before {
    position: absolute;
    background: var(--layer);
    content: '';
  }

  .lines,
  .points {
    background: none;
  }

  .lines::before {
    inset: 0 auto 0 calc(50% - 2px);
    width: 4px;
  }

  /* Vide : un tableau n'est pas sur la carte. */
  .table,
  .images {
    background: none;
  }

  .images > :global(.frame) {
    position: absolute;
    inset: 0;
  }

  /* En face du nom, même quand la rangée s'allonge. */
  .points::before {
    top: 21.5px;
    left: calc(50% - 6px);
    width: 12px;
    height: 12px;
    border-radius: 50%;
  }
</style>
