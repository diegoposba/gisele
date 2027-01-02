<script lang="ts">
  // Flux : services en ligne que l'on peut ajouter à la carte, ou mettre en fond.
  import ConnectionForm from './ConnectionForm.svelte';
  import Dialog from './Dialog.svelte';
  import Icon from './Icon.svelte';
  import { counted } from './layers';
  import { m } from './paraglide/messages.js';
  import ServiceImage from './ServiceImage.svelte';
  import {
    addImages,
    explainTrouble,
    hostOf,
    importConnections,
    pinConnection,
    removeConnection,
    services,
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

  /** Connexion choisie. `null` : la première. */
  let chosen = $state<number | null>(null);
  /** Connexion que l'on écrit : une nouvelle si elle n'a pas de numéro. */
  // svelte-ignore state_referenced_locally (au départ seulement)
  let editing = $state.raw<Partial<Connection> | null>(locked);
  let message = $state<{ text: string; failed: boolean } | null>(null);
  /** Connexion à supprimer si l'utilisateur le confirme, et où on le lui demande. */
  let removing = $state.raw<{ id: number; where: 'list' | 'about' } | null>(null);

  const connections = $derived(services.connections);
  const current = $derived(connections.find(({ id }) => id === chosen) ?? connections[0]);

  function choose(id: number | null) {
    chosen = id;
    message = null;
    removing = null;
  }

  function fail(code: unknown) {
    message = { text: explainTrouble(code), failed: true };
  }

  async function bring() {
    message = null;
    const known = new Set(connections.map(({ id }) => id));
    try {
      const count = await importConnections();
      if (count === null) return;
      choose(connections.find(({ id }) => !known.has(id))?.id ?? chosen);
      const text = counted(count, m.services_imported_one, m.services_imported_many);
      message = { text, failed: false };
    } catch (code) {
      fail(code);
    }
  }

  async function remove(id: number) {
    await removeConnection(id);
    choose(id === chosen ? null : chosen);
  }

  function saved(connection: Connection) {
    choose(connection.id);
    editing = null;
    // Il ne manquait que la clé : la couche ou le fond se montre déjà.
    if (locked) onclose();
  }

  async function use(act: (which: Which) => Promise<unknown>, { id }: Connection) {
    try {
      await act({ connection: id });
      onclose();
    } catch (code) {
      fail(code);
    }
  }
</script>

{#snippet confirm(id: number)}
  <div class="change">
    <span>{m.services_remove_ask()}</span>
    <button {@attach (button) => button.focus()} onclick={() => remove(id)}>
      {m.services_remove()}
    </button>
    <button onclick={() => (removing = null)}>{m.cancel()}</button>
  </div>
{/snippet}

{#snippet said()}
  {#if message}
    <p class={['message', { failed: message.failed }]} role="status">{message.text}</p>
  {/if}
{/snippet}

{#if editing}
  <ConnectionForm
    connection={editing}
    locked={Boolean(locked)}
    onsaved={saved}
    onclose={() => (locked ? onclose() : (editing = null))}
  />
{:else if !current}
  <Dialog title={m.services_title()} {onclose}>
    <p class="empty">{m.services_empty()}</p>
    {@render said()}
    {#snippet action()}
      <button class="button" onclick={bring}>{m.services_import()}</button>
      <button class="button main" onclick={() => (editing = {})}>{m.services_new()}</button>
    {/snippet}
  </Dialog>
{:else}
  <Dialog title={m.services_title()} wide {onclose}>
    <div class="columns">
      <div class="list">
        <ul>
          {#each connections as connection (connection.id)}
            {const { id, name, pinned } = $derived(connection)}
            {const pin = $derived(pinned ? m.services_unpin() : m.services_pin())}
            <li>
              {#if removing?.id === id && removing.where === 'list'}
                <div class="row">
                  <strong>{name}</strong>
                  {@render confirm(id)}
                </div>
              {:else}
                <button
                  class="row own"
                  aria-pressed={id === current?.id}
                  onclick={() => choose(id)}
                  ondblclick={() => (editing = connection)}
                >
                  <strong title={name}>{name}</strong>
                  <span class="detail">{hostOf(connection)}</span>
                </button>
                <div class="tools">
                  <button
                    aria-label={m.services_remove()}
                    title={m.services_remove()}
                    onclick={() => (removing = { id, where: 'list' })}
                  >
                    <Icon name="supprimer" />
                  </button>
                  <button
                    class={{ pinned }}
                    aria-label={pin}
                    title={pin}
                    onclick={() => pinConnection(id, !pinned)}
                  >
                    <Icon name="epingler" />
                  </button>
                </div>
              {/if}
            </li>
          {/each}
        </ul>
        <div class="more">
          <button onclick={() => (editing = {})}>{m.services_new()}</button>
          <button onclick={bring}>{m.services_import()}</button>
        </div>
      </div>
      <div class="about">
        <ServiceImage which={{ connection: current.id }} address={current.address} />
        <strong>{current.name}</strong>
        <p class="address">{current.address}</p>
        {#if removing?.id === current.id && removing.where === 'about'}
          {@render confirm(current.id)}
        {:else}
          <div class="change">
            <button onclick={() => (editing = current)}>{m.services_edit()}</button>
            <button onclick={() => (removing = { id: current.id, where: 'about' })}>
              {m.services_remove()}
            </button>
          </div>
        {/if}
      </div>
    </div>
    {@render said()}
    {#snippet action()}
      <button class="button" onclick={() => use(showService, current)}>
        {m.services_as_basemap()}
      </button>
      <button class="button main" onclick={() => use(addImages, current)}>
        {m.services_add()}
      </button>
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
    position: relative;
    border-bottom: 1px solid var(--couleur-filet);
  }

  .row {
    display: grid;
    width: 100%;
    padding: 8px 22px 9px;
    text-align: left;
  }

  /* Place des deux icônes, même cachées : le nom ne bouge pas. */
  .own {
    padding-right: 86px;
  }

  button.row:hover,
  li:hover .own {
    background: var(--couleur-retrait);
  }

  li .row[aria-pressed='true'] {
    background: var(--couleur-choix);
  }

  .tools {
    position: absolute;
    inset: 0 12px 0 auto;
    display: flex;
    align-items: center;
  }

  /* Elles paraissent au passage de la souris ou du clavier. Une épingle posée se voit toujours. */
  .tools button {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    color: var(--couleur-texte-2);
    opacity: 0;
  }

  li:hover .tools button,
  li:has(:focus-visible) .tools button,
  .tools .pinned {
    opacity: 1;
  }

  .tools button:hover {
    color: var(--couleur-texte);
  }

  .tools .pinned {
    color: var(--couleur-accent-texte);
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

  .empty {
    padding: 4px 22px 18px;
    font: 400 var(--texte-interface) var(--police-texte);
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
