<script lang="ts">
  // Fichier à plusieurs couches : lesquelles ouvrir ?
  import { tick } from 'svelte';
  import Dialog from './Dialog.svelte';
  import { describeContent, openTables, type FileChoice } from './layers';
  import { m } from './paraglide/messages.js';

  /** Au-delà, rien n'est coché d'avance : tout ouvrir d'un coup serait long. */
  const MANY = 10;

  let { choice }: { choice: FileChoice } = $props();
  const id = $props.id();

  let checked = $derived(
    choice.tables.map(({ features }) => features > 0 && choice.tables.length <= MANY),
  );
  const ranks = $derived(checked.flatMap((on, rank) => (on ? [rank] : [])));
  const all = $derived(ranks.length === checked.length);

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (ranks.length) openTables(choice.id, ranks);
  }
</script>

<Dialog title={m.tables_title()} dismissable={false} onclose={() => openTables(choice.id, [])}>
  <form {id} onsubmit={submit}>
    <p>
      {m.tables_text({ file: choice.file, count: choice.tables.length })}
      <button type="button" class="all" onclick={() => (checked = checked.map(() => !all))}>
        {all ? m.tables_check_none() : m.tables_check_all()}
      </button>
    </p>
    <ul>
      {#each choice.tables as { name, kind, features }, rank (rank)}
        <li>
          <label>
            <input
              type="checkbox"
              checked={checked[rank]}
              onchange={(event) => (checked = checked.with(rank, event.currentTarget.checked))}
            />
            <span>
              <strong>{name}</strong>
              <span class="detail">{describeContent(kind, features)}</span>
            </span>
          </label>
        </li>
      {/each}
    </ul>
  </form>
  {#snippet action()}
    <button
      class="button main"
      form={id}
      disabled={!ranks.length}
      {@attach (button) => void tick().then(() => button.focus())}
    >
      {m.tables_open()}
    </button>
  {/snippet}
</Dialog>

<style>
  form {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  p {
    display: flex;
    gap: 14px;
    align-items: baseline;
    justify-content: space-between;
    padding: 0 22px 14px;
    font: 400 var(--texte-interface) var(--police-texte);
    overflow-wrap: anywhere;
  }

  .all {
    flex: none;
    color: var(--couleur-accent-texte);
    font-size: 13px;
    font-weight: 600;
  }

  .all:hover {
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  ul {
    min-height: 0;
    overflow: auto;
    scrollbar-width: thin;
  }

  li {
    border-top: 1px solid var(--couleur-filet);
  }

  label {
    display: flex;
    gap: 12px;
    align-items: center;
    padding: 8px 22px 9px;
    cursor: pointer;
  }

  label:hover {
    background: var(--couleur-retrait);
  }

  label > span {
    display: grid;
    min-width: 0;
    font-size: 13px;
    line-height: 18px;
    overflow-wrap: anywhere;
  }

  strong {
    font-weight: 600;
  }
</style>
