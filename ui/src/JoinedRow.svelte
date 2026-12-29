<script lang="ts">
  // Tableau relié à une couche, sur une ligne dans la rangée de celle-ci, avec qui il se déplace.
  // Pas de bouton : tout passe par le clic droit.
  import Icon from './Icon.svelte';
  import { addsToSelection } from './keys';
  import { describeTable, isLost, type Layer } from './layers';
  import NameField from './NameField.svelte';
  import { m } from './paraglide/messages.js';

  type Props = {
    table: Layer;
    /** Une couche au-dessus le montre déjà. */
    again: boolean;
    selected: boolean;
    renaming: boolean;
    /** `more` : l'ajoute à la sélection, ou l'en retire. */
    onselect: (more: boolean) => void;
    onmenu: (x: number, y: number) => void;
    onrename: () => void;
    onrenamed: (name: string | null, refocus: boolean) => void;
  };
  let { table, again, selected, renaming, onselect, onmenu, onrename, onrenamed }: Props = $props();

  function contextmenu(event: MouseEvent) {
    // Le menu de la couche ne doit pas s'ouvrir à la place.
    event.stopPropagation();
    if (renaming) return;
    event.preventDefault();
    onmenu(event.clientX, event.clientY);
  }

  function keydown(event: KeyboardEvent) {
    if (event.key !== 'F2') return;
    event.preventDefault();
    onrename();
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions (le clavier ouvre le menu depuis la ligne) -->
<div class={['joined', { selected, lost: isLost(table) }]} oncontextmenu={contextmenu}>
  <span class="link"><Icon name="jointure" size={16} /></span>
  {#if renaming}
    <div class="line">
      <NameField name={table.name} label={m.layer_name_label()} {onrenamed} />
    </div>
  {:else}
    <button
      id={again ? undefined : `layer-${table.id}`}
      class="line"
      aria-pressed={selected}
      aria-keyshortcuts="F2"
      onclick={(event) => onselect(addsToSelection(event))}
      onkeydown={keydown}
    >
      <span class="name" title={table.name}>{table.name}</span>
      <span class="detail">{describeTable(table)}</span>
    </button>
  {/if}
</div>

<style>
  /* La colonne de couleur de la couche continue le long du tableau. */
  .joined {
    position: relative;
    margin-left: var(--strate-largeur);
    border-top: 1px solid var(--couleur-filet);
  }

  .line {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 10px;
    width: 100%;
    height: 30px;
    padding: 6px 18px 0 38px;
    text-align: left;
  }

  .line:where(button):hover {
    background: var(--couleur-retrait);
  }

  .selected .line {
    background: var(--couleur-choix);
  }

  button:focus-visible {
    outline-offset: -2px;
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .detail {
    flex: none;
  }

  .lost .detail {
    color: var(--couleur-alerte);
  }

  .link {
    position: absolute;
    top: 7px;
    left: 16px;
    color: var(--couleur-texte-2);
    pointer-events: none;
  }
</style>
