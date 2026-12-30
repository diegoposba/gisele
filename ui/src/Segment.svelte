<script lang="ts" generics="T extends string">
  // Choix entre quelques valeurs, toutes visibles.
  import Icon from './Icon.svelte';

  type Props = {
    label: string;
    /** Avec une image ou une icône, le texte passe dans l'infobulle. */
    options: { value: T; text: string; image?: string; icon?: string }[];
    value: T;
    onchoose: (value: T) => void;
    id?: string;
    hint?: string;
    /** Au bout d'une ligne de réglage. */
    compact?: boolean;
  };
  let { label, options, value, onchoose, id, hint, compact = false }: Props = $props();
</script>

<div {id} class={{ compact }} role="group" aria-label={label} title={hint}>
  {#each options as option (option.value)}
    <button
      aria-pressed={option.value === value}
      onclick={() => onchoose(option.value)}
      title={option.image || option.icon ? option.text : undefined}
      aria-label={option.icon && option.text}
    >
      {#if option.image}
        <img src={option.image} alt={option.text} />
      {:else if option.icon}
        <Icon name={option.icon} />
      {:else}
        {option.text}
      {/if}
    </button>
  {/each}
</div>

<style>
  div {
    display: inline-flex;
    gap: 2px;
    padding: 2px;
    border: 1px solid var(--couleur-filet-fort);
  }

  button {
    padding: 3px 12px;
    font-size: 13px;
    line-height: 20px;
  }

  .compact {
    gap: 0;
    padding: 1px;
  }

  .compact button {
    padding: 0 6px;
    font-size: 12px;
  }

  img {
    display: block;
    height: 18px;
    margin: 1px 0;
  }

  button:hover {
    background: var(--couleur-retrait);
  }

  [aria-pressed='true'],
  [aria-pressed='true']:hover {
    background: var(--couleur-accent);
    color: var(--couleur-sur-accent);
    font-weight: 600;
  }
</style>
