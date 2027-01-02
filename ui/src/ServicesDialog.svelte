<script lang="ts">
  // Flux : services en ligne que l'on peut ajouter à la carte, ou mettre en fond.
  import ConnectionForm from './ConnectionForm.svelte';
  import Dialog from './Dialog.svelte';
  import Icon from './Icon.svelte';
  import { counted } from './layers';
  import { m } from './paraglide/messages.js';
  import ServiceAbout from './ServiceAbout.svelte';
  import ServiceLayers from './ServiceLayers.svelte';
  import ServiceRow from './ServiceRow.svelte';
  import {
    addFeatures,
    addImages,
    explainTrouble,
    hostOf,
    importConnections,
    isSame,
    isServer,
    pinConnection,
    removeConnection,
    services,
    showService,
    type Connection,
    type Features,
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
  /** Service dont on voit les couches. */
  let entered = $state<number | null>(null);
  /** Couche choisie dans ce service. */
  let offered = $state.raw<Which | null>(null);
  /** Données choisies dans ce service. */
  let wanted = $state.raw<Features | null>(null);
  /** Connexion que l'on écrit : une nouvelle si elle n'a pas de numéro. */
  // svelte-ignore state_referenced_locally (au départ seulement)
  let editing = $state.raw<Partial<Connection> | null>(locked && whole(locked));
  let message = $state<{ text: string; failed: boolean } | null>(null);
  /** Connexion à supprimer si l'utilisateur le confirme, et où on le lui demande. */
  let removing = $state.raw<{ id: number; where: 'list' | 'about' } | null>(null);

  const connections = $derived(services.connections);
  const inside = $derived(connections.find(({ id }) => id === entered));
  /** Un service entier s'ouvre, au lieu de se choisir. */
  const single = $derived(connections.filter((own) => !isServer(own)));
  const current = $derived(single.find(({ id }) => id === chosen) ?? single[0]);
  const which = $derived<Which | null>(
    inside ? offered : current ? { connection: current.id } : null,
  );

  /** La clé d'une couche est celle de son service : c'est lui que l'on modifie. */
  function whole(own: Named): Partial<Connection> {
    if (!own.server) return own;
    const { server: address, user, referer } = own;
    const known = services.connections.find((other) => isSame(other, { ...own, address }));
    return known ?? { address, user, referer };
  }

  function choose(id: number | null) {
    chosen = id;
    entered = null;
    message = null;
    removing = null;
  }

  function enter(id: number) {
    choose(null);
    offered = null;
    wanted = null;
    entered = id;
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
    if (isServer(connection)) enter(connection.id);
    else choose(connection.id);
    editing = null;
    // Il ne manquait que la clé : la couche ou le fond se montre déjà.
    if (locked) onclose();
  }

  async function use(act: () => Promise<unknown>) {
    try {
      await act();
      onclose();
    } catch (code) {
      fail(code);
    }
  }

  function add() {
    if (inside && wanted) void use(() => addFeatures(wanted!));
    else if (which) void use(() => addImages(which));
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
{:else if !connections.length}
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
    <div class={['columns', { one: !inside && !current }]}>
      {#if inside}
        <ServiceLayers
          connection={inside}
          bind:which={offered}
          bind:wanted
          onback={() => choose(null)}
          onedit={() => (editing = inside)}
          onadd={add}
        />
      {:else}
        <div class="list">
          <ul>
            {#each connections as connection (connection.id)}
              {const { id, name, pinned } = $derived(connection)}
              {const server = $derived(isServer(connection))}
              {const pin = $derived(pinned ? m.services_unpin() : m.services_pin())}
              <li>
                {#if removing?.id === id && removing.where === 'list'}
                  <div class="asked">
                    <strong>{name}</strong>
                    {@render confirm(id)}
                  </div>
                {:else}
                  <ServiceRow
                    {name}
                    detail={hostOf(connection)}
                    pressed={server ? undefined : id === current?.id}
                    onclick={() => (server ? enter(id) : choose(id))}
                    ondblclick={() => !server && (editing = connection)}
                  >
                    {#snippet tools()}
                      <button
                        aria-label={m.services_remove()}
                        title={m.services_remove()}
                        onclick={() => (removing = { id, where: 'list' })}
                      >
                        <Icon name="supprimer" />
                      </button>
                      {#if server}
                        <span class="leads"><Icon name="chevron-bas" /></span>
                      {:else}
                        <button
                          class={{ pinned }}
                          aria-label={pin}
                          title={pin}
                          onclick={() => pinConnection(id, !pinned)}
                        >
                          <Icon name="epingler" />
                        </button>
                      {/if}
                    {/snippet}
                  </ServiceRow>
                {/if}
              </li>
            {/each}
          </ul>
        </div>
        {#if current}
          <ServiceAbout
            which={{ connection: current.id }}
            address={current.address}
            name={current.name}
          >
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
          </ServiceAbout>
        {/if}
      {/if}
    </div>
    {@render said()}
    {#snippet action()}
      {#if !inside}
        <div class="more">
          <button onclick={() => (editing = {})}>{m.services_new()}</button>
          <button onclick={bring}>{m.services_import()}</button>
        </div>
      {/if}
      <button
        class="button"
        disabled={!which}
        onclick={() => which && use(() => showService(which))}
      >
        {m.services_as_basemap()}
      </button>
      <button class="button main" disabled={!which && !(inside && wanted)} onclick={add}>
        {m.services_add()}
      </button>
    {/snippet}
  </Dialog>
{/if}

<style>
  .columns {
    /* Hauteur d'une rangée, trait compris. */
    --rangee: 53px;

    display: grid;
    grid-template-columns: minmax(0, 1fr) 286px;
    /* Huit rangées entières : sinon, un filet de vide reste sous la dernière. */
    height: calc(8 * var(--rangee));
    min-height: 0;
    border-top: 1px solid var(--couleur-filet);
    font: 400 var(--texte-interface) var(--police-texte);
  }

  /* Rien à montrer à droite. */
  .one {
    grid-template-columns: minmax(0, 1fr);
  }

  .list {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }

  ul {
    flex: 1;
    min-height: 0;
    /* Le trait de la dernière rangée se confond avec celui du bandeau. */
    margin-bottom: -1px;
    overflow: auto;
    scrollbar-width: thin;
  }

  li {
    height: var(--rangee);
    border-bottom: 1px solid var(--couleur-filet);
  }

  .asked {
    display: grid;
    align-content: center;
    height: 100%;
    padding: 0 22px;
  }

  strong {
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  button:focus-visible {
    outline-offset: -2px;
  }

  /* En face des boutons qui valident, sur le même bandeau. */
  .more {
    display: flex;
    gap: 20px;
    align-items: center;
    margin-right: auto;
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

  .address {
    color: var(--couleur-texte-2);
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
