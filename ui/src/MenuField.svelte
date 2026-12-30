<script lang="ts">
  // Une ligne de réglage dont le bouton ouvre une liste de choix.
  import type { Snippet } from 'svelte';
  import ContextMenu from './ContextMenu.svelte';
  import Icon from './Icon.svelte';
  import type { Group, Item } from './menus';

  type Props = {
    label: string;
    /** Choix proposés, lus à l'ouverture. */
    read: () => Item[] | Promise<Item[]>;
    onerror?: (code: string) => void;
    /** Le choix actuel. */
    children: Snippet;
  };
  let { label, read, onerror, children }: Props = $props();
  const id = $props.id();

  let opener = $state<HTMLElement>();
  let menu = $state.raw<{ groups: Group[]; x: number; y: number } | null>(null);

  async function open() {
    const { left, bottom } = opener!.getBoundingClientRect();
    try {
      menu = { groups: [{ items: await read() }], x: left, y: bottom + 4 };
    } catch (code) {
      onerror?.(String(code));
    }
  }
</script>

<div class="row">
  <span class="name" id="{id}-label">{label}</span>
  <button
    bind:this={opener}
    id="{id}-value"
    aria-labelledby="{id}-label {id}-value"
    aria-haspopup="menu"
    aria-expanded={menu !== null}
    onclick={open}
  >
    {@render children()}
    <Icon name="chevron-bas" size={14} />
  </button>
</div>

{#if menu}
  <ContextMenu
    {label}
    {...menu}
    onclose={(refocus) => {
      menu = null;
      if (refocus) opener?.focus();
    }}
  />
{/if}

<style>
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    font: 400 var(--texte-legende) var(--police-texte);
  }

  .name {
    width: var(--nom-largeur, auto);
  }

  button {
    display: flex;
    flex: 1;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-width: 0;
    height: 28px;
    padding: 0 7px 0 9px;
    border: 1px solid var(--couleur-filet-fort);
    font-size: 13px;
    text-align: left;
  }

  button:hover {
    background: var(--couleur-retrait);
  }

  button > :global(span:first-child) {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
