<script lang="ts">
  // Choix d'une colonne, dans une fenêtre qui en demande deux.
  import Icon from './Icon.svelte';
  import Menu from './Menu.svelte';
  import { m } from './paraglide/messages.js';

  type Props = {
    label: string;
    value: string | null;
    /** Vide tant que rien n'est lu : le bouton ne fait alors rien. */
    options: string[];
    onchoose: (name: string) => void;
  };
  let { label, value, options, onchoose }: Props = $props();
  const id = $props.id();

  let opener = $state.raw<HTMLElement | null>(null);
</script>

<div class="select">
  <h3 id="{id}-label">{label}</h3>
  <button
    class="button"
    id="{id}-value"
    aria-labelledby="{id}-label {id}-value"
    aria-haspopup="menu"
    aria-expanded={opener !== null}
    onclick={(event) => (opener = opener || !options.length ? null : event.currentTarget)}
  >
    <span class={{ detail: !value }}>{value ?? m.join_choose()}</span>
    <Icon name="chevron-bas" size={14} />
  </button>
  {#if opener}
    <div class="options">
      <Menu
        {label}
        groups={[
          {
            items: options.map((name) => ({
              text: name,
              checked: name === value,
              run: () => onchoose(name),
            })),
          },
        ]}
        focus="current"
        {opener}
        onclose={(refocus) => {
          if (refocus) opener?.focus();
          opener = null;
        }}
      />
    </div>
  {/if}
</div>

<style>
  .select {
    position: relative;
    display: grid;
    gap: 6px;
    min-width: 0;
    padding: 0 22px;
  }

  button {
    display: flex;
    gap: 10px;
    align-items: center;
    justify-content: space-between;
    min-width: 0;
    font-weight: 400;
    text-align: left;
  }

  span {
    overflow: hidden;
    font-size: 13px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .options {
    --place: 300px;

    position: absolute;
    z-index: 1;
    top: calc(100% + 4px);
    left: 22px;
  }
</style>
