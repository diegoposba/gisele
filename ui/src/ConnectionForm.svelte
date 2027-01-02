<script lang="ts">
  // Écrire une connexion : des images en XYZ, ou un service entier. La clé se met dans l'adresse, comme dans QGIS : elle y est masquée dès
  // qu'elle est écrite.
  import Dialog from './Dialog.svelte';
  import SecretField from './SecretField.svelte';
  import { m } from './paraglide/messages.js';
  import {
    explainTrouble,
    hideKeys,
    isPassing,
    masked,
    revealConnection,
    revealed,
    saveConnection,
    ZOOMS,
    type Connection,
  } from './services.svelte';

  type Props = {
    /** Sans numéro : une nouvelle, peut-être déjà remplie. */
    connection: Partial<Connection>;
    /** Sa clé ou son mot de passe manque : rien à masquer, tout à écrire. */
    locked?: boolean;
    onsaved: (connection: Connection) => void;
    onclose: () => void;
  };
  let { connection, locked = false, onsaved, onclose }: Props = $props();
  const form = $props.id();

  // Au départ seulement : ensuite, c'est l'utilisateur qui écrit.
  // svelte-ignore state_referenced_locally
  const first = connection;
  // svelte-ignore state_referenced_locally
  const stored = first.id !== undefined && !locked;
  /** L'adresse, quand ses clés ont été masquées pour la dernière fois. */
  let shown = $state.raw(masked(first.address ?? '', stored));
  let name = $state(first.name ?? '');
  // svelte-ignore state_referenced_locally
  let address = $state(shown.text);
  let least = $state<number | null>(first.zooms?.[0] || null);
  let most = $state<number | null>(
    first.zooms && first.zooms[1] < ZOOMS[1] ? first.zooms[1] : null,
  );
  let user = $state(first.user ?? '');
  let password = $state('');
  let referer = $state(first.referer ?? '');
  let credit = $state(first.credit ?? '');
  let code = $state<unknown>(null);
  let busy = $state(false);

  /** Un service entier dit lui-même les zooms de chaque couche. */
  const server = $derived(Boolean(address.trim()) && !/\{[xyzq]/.test(address));

  /** Certains de ces réglages servent déjà. */
  const more = [first.user, first.referer, first.credit, first.zooms?.[0]].some(Boolean);

  /** Clés et mot de passe du coffre. Lus une seule fois, et seulement pour les montrer. */
  let secrets: ReturnType<typeof revealConnection> | undefined;
  const reveal = () =>
    (secrets ??=
      first.id === undefined
        ? Promise.resolve({ keys: [], password: '' })
        : revealConnection(first.id));

  /** Masque la clé de l'adresse, sauf si l'utilisateur veut la voir. */
  async function hide() {
    const written = address;
    const next = await hideKeys(written, shown);
    // Il a pu écrire la suite entre-temps.
    if (address !== written) return;
    shown = next;
    address = next.text;
  }

  async function showKey(visible: boolean) {
    if (!visible) return hide();
    await hide();
    const { keys } = await reveal();
    address = revealed(shown, keys);
  }

  async function showPassword(visible: boolean) {
    if (visible && !password) password = (await reveal()).password;
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    busy = true;
    // Un service muet peut s'enregistrer quand même, au second essai.
    const test = !isPassing(code);
    code = null;
    try {
      // Ce que montre le champ ne change pas : l'utilisateur regarde peut-être sa clé.
      const safe = await hideKeys(address, shown);
      const zooms: [number | null, number | null] = [least, most];
      const draft = {
        id: first.id ?? null,
        name,
        address: safe.text,
        keys: safe.held,
        zooms,
        dense: first.dense ?? false,
        referer: referer || null,
        user: user || null,
        password: password || null,
        credit: credit || null,
      };
      onsaved(await saveConnection(draft, test));
    } catch (error) {
      code = error;
    } finally {
      busy = false;
    }
  }
</script>

{#snippet field(label: string, id: string)}
  <label for="{form}-{id}">{label}</label>
{/snippet}

<Dialog
  title={first.id === undefined ? m.service_new_title() : m.service_edit_title()}
  dismissable={false}
  {onclose}
>
  <form id={form} onsubmit={submit} autocomplete="off">
    {@render field(m.service_name(), 'name')}
    <input id="{form}-name" type="text" spellcheck="false" bind:value={name} />
    {@render field(m.service_address(), 'address')}
    <SecretField
      id="{form}-address"
      bind:value={address}
      secret={shown.held.length > 0}
      placeholder={m.service_address_kinds()}
      show={m.service_key_show()}
      hide={m.service_key_hide()}
      onwrite={(finished) => {
        code = null;
        if (finished) void hide();
      }}
      onreveal={showKey}
    />
    <details open={more}>
      <summary>{m.service_more()}</summary>
      <div class="grid">
        {#if !server}
          {@render field(m.service_zooms(), 'least')}
          <div class="pair">
            <input
              id="{form}-least"
              type="number"
              min="0"
              max={ZOOMS[1]}
              placeholder="0"
              bind:value={least}
            />
            <span>{m.service_zooms_to()}</span>
            <input
              type="number"
              min="0"
              max={ZOOMS[1]}
              placeholder={String(ZOOMS[1])}
              aria-label={m.service_zoom_max()}
              bind:value={most}
            />
          </div>
        {/if}
        {@render field(m.service_user(), 'user')}
        <input id="{form}-user" type="text" spellcheck="false" bind:value={user} />
        {@render field(m.service_password(), 'password')}
        <SecretField
          id="{form}-password"
          bind:value={password}
          secret={Boolean(password || (stored && first.user))}
          dots
          placeholder={stored && first.user ? '••••••••' : ''}
          show={m.service_password_show()}
          hide={m.service_password_hide()}
          onreveal={showPassword}
        />
        {@render field(m.service_referer(), 'referer')}
        <input id="{form}-referer" type="text" spellcheck="false" bind:value={referer} />
        {@render field(m.service_credit(), 'credit')}
        <input id="{form}-credit" type="text" placeholder={name} bind:value={credit} />
      </div>
    </details>
    {#if code}<p class="error" role="alert">{explainTrouble(code)}</p>{/if}
  </form>
  {#snippet action()}
    <button class="button" onclick={onclose}>{m.cancel()}</button>
    <button class="button main" {form} disabled={busy || !address.trim()}>
      {busy ? m.service_testing() : isPassing(code) ? m.service_save_anyway() : m.service_save()}
    </button>
  {/snippet}
</Dialog>

<style>
  form,
  .grid {
    display: grid;
    grid-template-columns: 92px minmax(0, 1fr);
    gap: 10px 12px;
    align-items: start;
    font: 400 var(--texte-interface) var(--police-texte);
  }

  form {
    min-height: 0;
    padding: 4px 22px 18px;
    overflow: auto;
    scrollbar-width: thin;
  }

  label {
    padding-top: 6px;
  }

  input {
    width: 100%;
    height: 32px;
    padding: 0 9px;
    border: 1px solid var(--couleur-filet-fort);
    background: none;
    color: inherit;
    font: inherit;
    user-select: text;
  }

  ::placeholder {
    color: var(--couleur-texte-2);
  }

  details,
  .error {
    grid-column: 1 / -1;
  }

  summary {
    width: fit-content;
    color: var(--couleur-accent-texte);
    font-size: 13px;
    font-weight: 600;
    cursor: pointer;
  }

  .grid {
    padding-top: 12px;
  }

  .pair {
    display: flex;
    gap: 10px;
    align-items: center;
  }

  .pair input {
    width: 74px;
  }

  .error {
    color: var(--couleur-alerte);
    font-size: 13px;
    line-height: 18px;
  }
</style>
