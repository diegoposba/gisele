<script lang="ts">
  // Liste de systèmes de coordonnées : un clic choisit.
  import type { CrsChoice } from './crs';

  type Props = {
    title?: string;
    systems: CrsChoice[];
    /** Code du système en cours. */
    current?: number;
    onpick: (crs: CrsChoice) => void;
  };
  let { title, systems, current, onpick }: Props = $props();
</script>

{#if title}
  <h3>{title}</h3>
{/if}
<ul aria-label={title}>
  {#each systems as crs (crs.code)}
    <li>
      <button data-crs aria-pressed={crs.code === current} onclick={() => onpick(crs)}>
        <strong>{crs.name}</strong>
        <span class="mono">EPSG:{crs.code}</span>
        {#if crs.detail}
          <span class="detail">{crs.detail}</span>
        {/if}
      </button>
    </li>
  {/each}
</ul>

<style>
  h3 {
    padding: 14px 22px 6px;
  }

  li {
    border-top: 1px solid var(--couleur-filet);
  }

  button {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 0 14px;
    align-items: baseline;
    width: 100%;
    padding: 8px 22px 9px;
    font-size: 13px;
    line-height: 18px;
    text-align: left;
  }

  button:hover {
    background: var(--couleur-retrait);
  }

  button:focus-visible {
    outline-offset: -2px;
  }

  [aria-pressed='true'],
  [aria-pressed='true']:hover {
    background: var(--couleur-choix);
  }

  strong {
    font-weight: 600;
  }

  .mono {
    color: var(--couleur-texte-2);
  }

  .detail {
    grid-column: 1 / -1;
  }
</style>
