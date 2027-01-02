<script lang="ts">
  // Données de services en train d'arriver, sous les couches.
  import Icon from './Icon.svelte';
  import { m } from './paraglide/messages.js';
  import { getLocale } from './paraglide/runtime.js';
  import { services, stopDownload, type Download } from './services.svelte';

  function describe({ done, total }: Download): string {
    const [count, all] = [done, total ?? 0].map((n) => n.toLocaleString(getLocale()));
    if (!done) return m.features_waiting();
    // Le total annoncé par un service peut être faux.
    return total && done <= total
      ? m.features_progress({ count, all })
      : m.features_done({ count });
  }
</script>

{#if services.downloads.length}
  <ul>
    {#each services.downloads as download (download.id)}
      {const { id, name, done, total } = $derived(download)}
      <li>
        <strong title={name}>{name}</strong>
        <span class="detail">{describe(download)}</span>
        <button
          aria-label={m.features_stop_title({ name })}
          title={m.features_stop()}
          onclick={() => stopDownload(id)}
        >
          <Icon name="fermer" />
        </button>
        {#if total}
          <progress max={total} value={Math.min(done, total)} aria-label={name}></progress>
        {/if}
      </li>
    {/each}
  </ul>
{/if}

<style>
  ul {
    flex: none;
    max-height: 160px;
    overflow: auto;
    scrollbar-width: thin;
  }

  li {
    position: relative;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 28px;
    align-items: center;
    padding: 8px 10px 9px 18px;
    border-top: 1px solid var(--couleur-filet);
    font: 400 var(--texte-interface) var(--police-texte);
  }

  strong {
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .detail {
    grid-row: 2;
  }

  button {
    display: grid;
    grid-row: 1 / 3;
    grid-column: 2;
    place-items: center;
    width: 28px;
    height: 28px;
  }

  button:hover {
    background: var(--couleur-retrait);
  }

  /* Sur le trait du bas. */
  progress {
    position: absolute;
    right: 0;
    bottom: 0;
    left: 0;
    width: 100%;
    height: 2px;
    border: 0;
    appearance: none;
    background: none;
  }

  progress::-webkit-progress-bar {
    background: none;
  }

  progress::-webkit-progress-value {
    background: var(--couleur-accent);
  }
</style>
