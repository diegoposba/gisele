<script lang="ts">
  // Flux : services en ligne que l'on peut ajouter à la carte, ou mettre en fond.
  import ConnectionForm from './ConnectionForm.svelte';
  import Dialog from './Dialog.svelte';
  import { counted } from './layers';
  import { m } from './paraglide/messages.js';
  import ServiceImage from './ServiceImage.svelte';
  import {
    addImages,
    explainTrouble,
    hostOf,
    importConnections,
    readConnections,
    removeConnection,
    showService,
    type Connection,
    type Named,
    type Which,
  } from './services.svelte';

  type Props = {
    /** Service à ouvrir, dont il manque la clé. */
    locked?: Named | null;
    onclose: () => void;
  };
  let { locked = null, onclose }: Props = $props();

  let connections = $state.raw<Connection[]>([]);
  /** Connexion choisie. `null` : les photos du monde. */
  let chosen = $state<number | null>(null);
  /** Connexion que l'on écrit : une nouvelle si elle n'a pas de numéro. */
  // svelte-ignore state_referenced_locally (au départ seulement)
  let editing = $state.raw<Partial<Connection> | null>(locked);
  let message = $state<{ text: string; failed: boolean } | null>(null);
  let removing = $state(false);

  const current = $derived(connections.find(({ id }) => id === chosen));
  const which = $derived<Which>(current ? { connection: current.id } : 'world');

  async function reload() {
    connections = await readConnections();
  }

  void reload();

  function choose(id: number | null) {
    chosen = id;
    message = null;
    removing = false;
  }

  function fail(code: unknown) {
    message = { text: explainTrouble(code), failed: true };
  }

  async function bring() {
    message = null;
    try {
      const count = await importConnections();
      if (count === null) return;
      const known = new Set(connections.map(({ id }) => id));
      await reload();
      choose(connections.find(({ id }) => !known.has(id))?.id ?? chosen);
      const text = counted(count, m.services_imported_one, m.services_imported_many);
      message = { text, failed: false };
    } catch (code) {
      fail(code);
    }
  }

  async function remove(id: number) {
    await removeConnection(id);
    await reload();
    choose(null);
  }

  async function saved(connection: Connection) {
    await reload();
    choose(connection.id);
    editing = null;
    // Il ne manquait que la clé : la couche ou le fond se montre déjà.
    if (locked) onclose();
  }

  async function use(act: (which: Which) => Promise<unknown>) {
    try {
      await act(which);
      onclose();
    } catch (code) {
      fail(code);
    }
  }
</script>

{#if editing}
  <ConnectionForm
    connection={editing}
    onsaved={saved}
    onclose={() => (locked ? onclose() : (editing = null))}
  />
{:else}
  <Dialog title={m.services_title()} wide {onclose}>
    <div class="columns">
      <div class="list">
        <ul>
          <li>
            <button aria-pressed={!current} onclick={() => choose(null)}>
              <strong>{m.basemap_world()}</strong>
              <span class="detail">{m.services_world_detail()}</span>
            </button>
          </li>
          {#each connections as connection (connection.id)}
            <li>
              <button
                aria-pressed={connection.id === chosen}
                onclick={() => choose(connection.id)}
                ondblclick={() => (editing = connection)}
              >
                <strong title={connection.name}>{connection.name}</strong>
                <span class="detail">{hostOf(connection)}</span>
              </button>
            </li>
          {/each}
        </ul>
        <div class="more">
          <button onclick={() => (editing = {})}>{m.services_new()}</button>
          <button onclick={bring}>{m.services_import()}</button>
        </div>
      </div>
      <div class="about">
        <ServiceImage {which} address={current?.address ?? 'world'} />
        <strong>{current?.name ?? m.basemap_world()}</strong>
        {#if current}
          <p class="address">{current.address}</p>
          <div class="change">
            {#if removing}
              <span>{m.services_remove_ask()}</span>
              <button onclick={() => remove(current.id)}>{m.services_remove()}</button>
              <button onclick={() => (removing = false)}>{m.cancel()}</button>
            {:else}
              <button onclick={() => (editing = current)}>{m.services_edit()}</button>
              <button onclick={() => (removing = true)}>{m.services_remove()}</button>
            {/if}
          </div>
        {:else}
          <p>{m.services_world_text()}</p>
        {/if}
      </div>
    </div>
    {#if message}
      <p class={['message', { failed: message.failed }]} role="status">{message.text}</p>
    {/if}
    {#snippet action()}
      <button class="button" onclick={() => use(showService)}>{m.services_as_basemap()}</button>
      <button class="button main" onclick={() => use(addImages)}>{m.services_add()}</button>
    {/snippet}
  </Dialog>
{/if}

<style>
  .columns {
    display: grid;
    grid-template-columns: 1fr 264px;
    height: 390px;
    min-height: 0;
    border-top: 1px solid var(--couleur-filet);
    font: 400 var(--texte-interface) var(--police-texte);
  }

  .list {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    border-right: 1px solid var(--couleur-filet);
  }

  ul {
    flex: 1;
    min-height: 0;
    overflow: auto;
    scrollbar-width: thin;
  }

  li {
    border-bottom: 1px solid var(--couleur-filet);
  }

  li button {
    display: grid;
    width: 100%;
    padding: 8px 22px 9px;
    text-align: left;
  }

  li button:hover {
    background: var(--couleur-retrait);
  }

  li [aria-pressed='true'] {
    background: var(--couleur-choix);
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

  .more {
    display: flex;
    gap: 20px;
    padding: 11px 22px;
    border-top: 1px solid var(--couleur-filet);
  }

  .more button,
  .change button {
    color: var(--couleur-accent-texte);
    font-size: 13px;
    font-weight: 600;
  }

  .more button:hover,
  .change button:hover {
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .about {
    display: grid;
    align-content: start;
    gap: 6px;
    min-width: 0;
    padding: 16px 22px;
    overflow: auto;
    scrollbar-width: thin;
  }

  .about > :global(.frame) {
    height: 220px;
    margin-bottom: 4px;
  }

  .about p {
    font-size: 13px;
    line-height: 18px;
  }

  .address {
    color: var(--couleur-texte-2);
    overflow-wrap: anywhere;
  }

  .change {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 16px;
    font-size: 13px;
  }

  .message {
    padding: 10px 22px;
    border-top: 1px solid var(--couleur-filet);
    font: 400 13px/18px var(--police-texte);
  }

  .failed {
    color: var(--couleur-alerte);
  }
</style>
