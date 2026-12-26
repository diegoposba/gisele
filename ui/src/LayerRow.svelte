<script lang="ts">
  import Icon from './Icon.svelte';
  import { describeLayer, showLayer, type Layer } from './layers';
  import { m } from './paraglide/messages.js';

  type Props = {
    layer: Layer;
    selected: boolean;
    renaming: boolean;
    /** La souris tient la couche, pour la changer de place. */
    held: boolean;
    /** Décalage vertical pendant un déplacement, en pixels. */
    shift: number;
    onselect: () => void;
    /** Clic droit, ou touche Menu du clavier, à cet endroit de la fenêtre. */
    onmenu: (x: number, y: number) => void;
    onrename: () => void;
    /** Fin de la saisie. `null` : abandonnée. `refocus` : rendre le clavier à la couche. */
    onrenamed: (name: string | null, refocus: boolean) => void;
    /** Au clavier : -1 pour monter d'un rang, 1 pour descendre. */
    onmove: (step: number) => void;
  };
  let {
    layer,
    selected,
    renaming,
    held,
    shift,
    onselect,
    onmenu,
    onrename,
    onrenamed,
    onmove,
  }: Props = $props();

  const eyeText = $derived(layer.visible ? m.layer_hide() : m.layer_show());

  function contextmenu(event: MouseEvent) {
    // Dans le champ de saisie, le menu du système reste utile pour coller.
    if (renaming) return;
    event.preventDefault();
    onmenu(event.clientX, event.clientY);
  }

  function shortcut(event: KeyboardEvent) {
    const step = { ArrowUp: -1, ArrowDown: 1 }[event.key];
    if (event.key === 'F2') onrename();
    else if (event.altKey && step) onmove(step);
    else return;
    event.preventDefault();
  }

  function field(input: HTMLInputElement) {
    input.focus();
    input.select();
  }

  function keydown(event: KeyboardEvent & { currentTarget: HTMLInputElement }) {
    if (event.key === 'Enter') onrenamed(event.currentTarget.value, true);
    if (event.key !== 'Escape') return;
    // Échap abandonne la saisie, sans fermer aussi les Préférences.
    event.stopPropagation();
    onrenamed(null, true);
  }
</script>

<li
  class={{ selected, held, concealed: !layer.visible }}
  style:transform={shift ? `translateY(${shift}px)` : undefined}
  oncontextmenu={contextmenu}
>
  <span class={['stratum', layer.kind]} style:--layer="rgb({layer.color.join(' ')})"></span>
  {#if renaming}
    <div class="content">
      <input
        value={layer.name}
        aria-label={m.layer_name_label()}
        spellcheck="false"
        onkeydown={keydown}
        onblur={(event) => onrenamed(event.currentTarget.value, false)}
        {@attach field}
      />
      <span class="detail">{describeLayer(layer)}</span>
    </div>
  {:else}
    <button
      id="layer-{layer.id}"
      class="content"
      aria-pressed={selected}
      onclick={onselect}
      aria-keyshortcuts="F2 Alt+ArrowUp Alt+ArrowDown"
      onkeydown={shortcut}
    >
      <!-- Un nom long est coupé : l'infobulle le donne en entier. -->
      <strong title={layer.name}>{layer.name}</strong>
      <span class="detail">{describeLayer(layer)}</span>
    </button>
  {/if}
  <button
    class="eye"
    aria-label={eyeText}
    aria-describedby="layer-{layer.id}"
    onclick={() => showLayer(layer, !layer.visible)}
  >
    <Icon name={layer.visible ? 'oeil' : 'oeil-barre'} size={20} />
    <span class="tip" aria-hidden="true">{eyeText}</span>
  </button>
</li>

<style>
  li {
    position: relative;
    border-top: 1px solid var(--couleur-filet);
  }

  .content {
    display: grid;
    width: 100%;
    padding: 9px 50px 11px 44px;
    text-align: left;
  }

  button:hover {
    background: var(--couleur-retrait);
  }

  button:focus-visible {
    outline-offset: -2px;
  }

  .selected .content {
    background: var(--couleur-choix);
  }

  /* Aligné sur le bouton d'ajout du panneau, de même taille. */
  .eye {
    position: absolute;
    top: calc(50% - 18px);
    right: 10px;
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
  }

  .tip {
    right: calc(100% + 2px);
  }

  /* Tenue par la souris, elle passe au-dessus des autres. */
  .held {
    z-index: 1;
    box-shadow: var(--ombre-panneau);
  }

  .held .content {
    background: var(--couleur-choix);
  }

  strong {
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* Le champ prend exactement la place du nom : la ligne ne bouge pas. */
  input {
    width: calc(100% + 6px);
    height: 18px;
    margin-left: -6px;
    padding: 0 5px;
    border: 0;
    outline: 1px solid var(--couleur-filet-fort);
    background: var(--couleur-surface);
    color: inherit;
    font: 600 var(--texte-interface) var(--police-texte);
  }

  .concealed strong {
    color: var(--couleur-texte-2);
    font-weight: 400;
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
    pointer-events: none;
  }

  .lines {
    background: linear-gradient(var(--layer), var(--layer)) center / 4px 100% no-repeat;
  }

  .points {
    background: radial-gradient(circle at center, var(--layer) 6px, transparent 6.5px);
  }
</style>
