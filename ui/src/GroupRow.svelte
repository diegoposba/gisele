<script lang="ts">
  import EyeButton from './EyeButton.svelte';
  import Icon from './Icon.svelte';
  import { describeGroup, openGroup, type LayerGroup } from './layers';
  import NameField from './NameField.svelte';
  import { m } from './paraglide/messages.js';

  type Props = {
    group: LayerGroup;
    /** Nombre de couches. */
    layers: number;
    renaming: boolean;
    held: boolean;
    shift: number;
    onmenu: (x: number, y: number) => void;
    /** Raccourcis communs aux couches et aux groupes. */
    onkeydown: (event: KeyboardEvent) => void;
    onrenamed: (name: string | null, refocus: boolean) => void;
  };
  let { group, layers, renaming, held, shift, onmenu, onkeydown, onrenamed }: Props = $props();

  const detail = $derived(describeGroup(group, layers));

  function contextmenu(event: MouseEvent) {
    // Dans le champ de saisie, le menu du système reste utile pour coller.
    if (renaming) return;
    event.preventDefault();
    onmenu(event.clientX, event.clientY);
  }
</script>

<li
  class={{ held, concealed: !group.visible }}
  style:transform={shift ? `translateY(${shift}px)` : undefined}
  oncontextmenu={contextmenu}
>
  <span class={['chevron', { open: group.open }]}><Icon name="chevron-bas" /></span>
  {#if renaming}
    <div class="content">
      <NameField name={group.name} label={m.group_name_label()} {onrenamed} />
      <span class="detail">{detail}</span>
    </div>
  {:else}
    <button
      id="layer-{group.id}"
      class="content"
      aria-expanded={group.open}
      aria-keyshortcuts="F2 Alt+ArrowUp Alt+ArrowDown"
      onclick={() => openGroup(group.id, !group.open)}
      {onkeydown}
    >
      <strong title={group.name}>{group.name}</strong>
      <span class="detail">{detail}</span>
    </button>
  {/if}
  <EyeButton id={group.id} visible={group.visible} />
</li>

<style>
  /* Avec la marge de ses couches et la ligne qui le ferme, le groupe forme un cadre. */
  li {
    position: relative;
    border-top: 1px solid var(--couleur-filet);
    background: var(--couleur-retrait);
  }

  .content {
    display: grid;
    width: 100%;
    padding: 9px 50px 11px 44px;
    text-align: left;
  }

  button:hover,
  li :global(button:hover) {
    background: var(--couleur-filet);
  }

  button:focus-visible {
    outline-offset: -2px;
  }

  strong {
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .concealed strong {
    color: var(--couleur-texte-2);
    font-weight: 400;
  }

  .held {
    z-index: 1;
    box-shadow: var(--ombre-panneau);
  }

  .chevron {
    position: absolute;
    top: 18px;
    left: 12px;
    color: var(--couleur-texte-2);
    transform: rotate(-90deg);
    pointer-events: none;
  }

  .open {
    transform: none;
  }
</style>
