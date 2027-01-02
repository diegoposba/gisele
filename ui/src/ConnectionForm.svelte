<script lang="ts">
  // Écrire une connexion XYZ. La clé se met dans l'adresse, comme dans QGIS : elle y est masquée dès
  // qu'elle est écrite.
  import { tick } from 'svelte';
  import Dialog from './Dialog.svelte';
  import { m } from './paraglide/messages.js';
  import {
    explainTrouble,
    hideKeys,
    isPassing,
    masked,
    saveConnection,
    ZOOMS,
    type Connection,
  } from './services.svelte';

  type Props = {
    /** Sans numéro : une nouvelle, peut-être déjà remplie. */
    connection: Partial<Connection>;
    onsaved: (connection: Connection) => void;
    onclose: () => void;
  };
  let { connection, onsaved, onclose }: Props = $props();
  const form = $props.id();

  // Au départ seulement : ensuite, c'est l'utilisateur qui écrit.
  // svelte-ignore state_referenced_locally
  const first = connection;
  /** L'adresse, quand ses clés ont été masquées pour la dernière fois. */
  let shown = $state.raw(masked(first.address ?? '', first.id !== undefined));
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

  /** Certains de ces réglages servent déjà. */
  const more = [first.user, first.referer, first.credit, first.zooms?.[0]].some(Boolean);

  async function hide() {
    shown = await hideKeys(address, shown);
    address = shown.text;
  }

  /** Une adresse collée cache sa clé aussitôt. */
  async function paste() {
    await tick();
    await hide();
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    busy = true;
    // Un service muet peut s'enregistrer quand même, au second essai.
    const test = !isPassing(code);
    code = null;
    try {
      await hide();
      const zooms: [number | null, number | null] = [least, most];
      const draft = {
        id: first.id ?? null,
        name,
        address,
        keys: shown.held,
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

  function keydown(event: KeyboardEvent) {
    // Une adresse tient sur une ligne, même longue.
    if (event.key !== 'Enter') return;
    event.preventDefault();
    (event.currentTarget as HTMLTextAreaElement).form?.requestSubmit();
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
    <div>
      <textarea
        id="{form}-address"
        rows="3"
        spellcheck="false"
        placeholder={'https://…/{z}/{x}/{y}.png'}
        aria-describedby="{form}-hint"
        bind:value={address}
        onchange={hide}
        onpaste={paste}
        oninput={() => (code = null)}
        onkeydown={keydown}></textarea>
      <p id="{form}-hint" class="detail">
        {shown.held.length ? m.service_key_held() : m.service_address_hint()}
      </p>
    </div>
    <details open={more}>
      <summary>{m.service_more()}</summary>
      <div class="grid">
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
        {@render field(m.service_user(), 'user')}
        <input id="{form}-user" type="text" spellcheck="false" bind:value={user} />
        {@render field(m.service_password(), 'password')}
        <input
          id="{form}-password"
          type="password"
          autocomplete="new-password"
          placeholder={first.id !== undefined && first.user ? '••••••••' : ''}
          bind:value={password}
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

  input,
  textarea {
    width: 100%;
    min-height: 32px;
    padding: 5px 9px;
    border: 1px solid var(--couleur-filet-fort);
    background: none;
    color: inherit;
    font: inherit;
    user-select: text;
  }

  textarea {
    display: block;
    resize: none;
    font: 400 12px/18px var(--police-mono);
    overflow-wrap: anywhere;
  }

  ::placeholder {
    color: var(--couleur-texte-2);
  }

  .detail {
    margin-top: 5px;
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
