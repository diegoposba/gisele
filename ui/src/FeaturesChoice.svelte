<script lang="ts">
  // Données d'un service : toute la couche, ou seulement ce que montre la carte.
  import { formatFeatures } from './layers';
  import { m } from './paraglide/messages.js';
  import { countFeatures, explainTrouble, type Features } from './services.svelte';

  type Props = {
    connection: number;
    layer: string;
    /** Ce qui sera demandé au service. `null` : rien à cet endroit. */
    wanted: Features | null;
  };
  let { connection, layer, wanted = $bindable() }: Props = $props();

  /** Au-delà, c'est la zone affichée qui est proposée d'abord. */
  const SMALL = 20_000;
  /** Au-delà, le téléchargement se compte en minutes. */
  const MANY = 500_000;

  /** Nombre d'entités de chaque choix. `undefined` : pas encore connu ; `null` : impossible à savoir. */
  let counts = $state<{ zone?: number | null; whole?: number | null }>({});
  let error = $state<unknown>(null);
  /** Ce que l'utilisateur a choisi lui-même. */
  let own = $state<boolean | null>(null);

  const zone = $derived(own ?? !(counts.whole != null && counts.whole <= SMALL));
  const count = $derived(zone ? counts.zone : counts.whole);

  $effect(() => {
    const [of, id] = [connection, layer];
    counts = {};
    error = null;
    own = null;
    let left = false;
    const ask = async (which: 'zone' | 'whole') => {
      try {
        const count = await countFeatures({ connection: of, layer: id, zone: which === 'zone' });
        if (!left) counts[which] = count;
      } catch (code) {
        if (left) return;
        counts[which] = null;
        error = code;
      }
    };
    // Les flèches passent vite d'une couche à l'autre : on ne compte que celle où l'on s'arrête.
    const timer = setTimeout(() => {
      void ask('whole');
      void ask('zone');
    }, 250);
    return () => {
      left = true;
      clearTimeout(timer);
    };
  });

  $effect(() => {
    wanted = count === 0 ? null : { connection, layer, zone };
  });

  const describe = (count: number | null | undefined) =>
    count === undefined
      ? m.features_counting()
      : count === null
        ? m.features_uncounted()
        : formatFeatures(count);
</script>

<div class="choices" role="group" aria-label={m.features_which()}>
  {#each [true, false] as part (part)}
    <button aria-pressed={zone === part} onclick={() => (own = part)}>
      <span>{part ? m.features_zone() : m.features_whole()}</span>
      <span class="detail" role="status">{describe(part ? counts.zone : counts.whole)}</span>
    </button>
  {/each}
</div>
{#if error}
  <p class="error" role="alert">{explainTrouble(error)}</p>
{:else if count != null && count > MANY}
  <p>{m.features_many()}</p>
{/if}

<style>
  .choices {
    display: grid;
    margin: 6px 0;
    border: 1px solid var(--couleur-filet-fort);
  }

  button {
    display: grid;
    padding: 7px 12px 8px;
    text-align: left;
  }

  button + button {
    border-top: 1px solid var(--couleur-filet);
  }

  button:hover {
    background: var(--couleur-retrait);
  }

  [aria-pressed='true'],
  [aria-pressed='true']:hover {
    background: var(--couleur-choix);
  }

  [aria-pressed='true'] > :first-child {
    font-weight: 600;
  }

  button:focus-visible {
    outline-offset: -2px;
  }

  .error {
    color: var(--couleur-alerte);
  }
</style>
