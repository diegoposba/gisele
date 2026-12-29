<script lang="ts">
  // Relier un tableau à une couche : quels champs se correspondent, ce que cela donne, et quelles
  // colonnes ajouter. Rien ne change avant le bouton du bas.
  import { untrack } from 'svelte';
  import Dialog from './Dialog.svelte';
  import { formatValue } from './feature.svelte';
  import Icon from './Icon.svelte';
  import { joinFields, setJoin, tryJoin, type JoinFields, type Trial } from './joins';
  import { counted, describeError, isFiltered, type Layer } from './layers';
  import Menu from './Menu.svelte';
  import { m } from './paraglide/messages.js';
  import { getLocale } from './paraglide/runtime.js';

  type Props = { layer: Layer; table: Layer; onclose: () => void };
  let { layer, table, onclose }: Props = $props();

  /** Déjà reliés : la fenêtre montre et change ce qui les relie. */
  const known = untrack(() => layer.joins.find((join) => join.table === table.id));

  let found = $state.raw<JoinFields | null>(null);
  let field = $state(known?.field ?? null);
  let key = $state(known?.key ?? null);
  /** Colonnes cochées. `null` : toutes, sauf celle qui répète le champ de la couche. */
  let checked = $state.raw(known?.columns ?? null);
  /** L'ancien résultat reste affiché tant que le nouveau n'est pas prêt. */
  let trial = $state.raw<Trial | null>(null);
  let error = $state<string | null>(null);
  /** Liste de champs ouverte, et le bouton qui l'a ouverte. */
  let picking = $state.raw<{ side: 'field' | 'key'; opener: HTMLElement } | null>(null);
  let turn = 0;

  const names = $derived(found?.keys.map(({ name }) => name) ?? []);
  const usual = $derived(names.filter((name) => name !== key));
  const columns = $derived(checked ? names.filter((name) => checked!.includes(name)) : usual);
  const all = $derived(columns.length === names.length);
  const sides = $derived([
    { side: 'field', label: m.join_field(), value: field, options: found?.fields ?? [] },
    { side: 'key', label: m.join_key(), value: key, options: found?.keys ?? [] },
  ] as const);

  function fail(code: unknown) {
    error = describeError({ file: `${layer.name}, ${table.name}`, code: String(code) });
  }

  async function test(field: string, key: string) {
    const mine = ++turn;
    try {
      const result = await tryJoin(layer.id, table.id, field, key);
      if (mine === turn) [trial, error] = [result, null];
    } catch (code) {
      if (mine !== turn) return;
      trial = null;
      fail(code);
    }
  }

  $effect(() => {
    joinFields(layer.id, table.id).then((read) => {
      found = read;
      if (!field && !key && read.likely) [field, key] = read.likely;
    }, fail);
  });

  $effect(() => {
    if (field && key) void test(field, key);
  });

  function choose(side: 'field' | 'key', name: string) {
    if (side === 'field') field = name;
    else key = name;
  }

  function open(event: MouseEvent, side: 'field' | 'key') {
    if (!found) return;
    const opener = event.currentTarget as HTMLElement;
    picking = picking?.side === side ? null : { side, opener };
  }

  function check(name: string, on: boolean) {
    checked = on ? [...columns, name] : columns.filter((column) => column !== name);
  }

  function apply() {
    if (!field || !key) return;
    // Comme d'habitude : une colonne ajoutée plus tard au tableau suivra.
    const same = columns.length === usual.length && usual.every((name) => columns.includes(name));
    setJoin(layer.id, table.id, { field, key, columns: same ? null : columns });
    onclose();
  }

  function undo() {
    setJoin(layer.id, table.id, null);
    onclose();
  }

  function linked({ linked, count }: Trial): string {
    const all = count.toLocaleString(getLocale());
    return counted(
      linked,
      ({ count }) => m.join_linked_one({ count, all }),
      ({ count }) => m.join_linked_many({ count, all }),
    );
  }
</script>

<Dialog title={m.join_title({ table: table.name, layer: layer.name })} wide {onclose}>
  <div class="fields">
    {#each sides as { side, label, value, options } (side)}
      <div>
        <h3 id="join-{side}">{label}</h3>
        <button
          class="button"
          id="join-{side}-value"
          aria-labelledby="join-{side} join-{side}-value"
          aria-haspopup="menu"
          aria-expanded={picking?.side === side}
          onclick={(event) => open(event, side)}
        >
          <span class={{ detail: !value }}>{value ?? m.join_choose()}</span>
          <Icon name="chevron-bas" size={14} />
        </button>
        {#if picking?.side === side}
          <div class="options">
            <Menu
              {label}
              groups={[
                {
                  items: options.map(({ name }) => ({
                    text: name,
                    checked: name === value,
                    run: () => choose(side, name),
                  })),
                },
              ]}
              focus="current"
              opener={picking.opener}
              onclose={(refocus) => {
                if (refocus) picking?.opener.focus();
                picking = null;
              }}
            />
          </div>
        {/if}
      </div>
    {/each}
  </div>
  <div class="outcome">
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (défile au clavier) -->
    <section tabindex="0" aria-label={m.join_outcome()} aria-live="polite">
      {#if error}
        <p class="error" role="alert">{error}</p>
      {:else if trial}
        <h3 class={{ error: !trial.linked }}>{linked(trial)}</h3>
        {#if isFiltered(table)}<p>{m.join_filtered()}</p>{/if}
        {#if trial.repeated}
          <p>{counted(trial.repeated, m.join_repeated_one, m.join_repeated_many)}</p>
        {/if}
        {#if trial.empty}
          <p>{counted(trial.empty, m.join_empty_one, m.join_empty_many)}</p>
        {/if}
        {#if trial.absent}
          <p>{counted(trial.absent, m.join_absent_one, m.join_absent_many)}</p>
          <ul class="alone">
            {#each trial.alone as value, i (i)}<li>{formatValue(value)}</li>{/each}
            {#if trial.absent > trial.alone.length}<li>…</li>{/if}
          </ul>
        {/if}
      {:else if found && !(field && key)}
        <p>{m.join_none()}</p>
      {/if}
    </section>
    <section>
      <header>
        <h3>{m.join_columns()}</h3>
        {#if names.length}
          <button class="all" onclick={() => (checked = all ? [] : names)}>
            {all ? m.tables_check_none() : m.tables_check_all()}
          </button>
        {/if}
      </header>
      <ul>
        {#each names as name (name)}
          <li>
            <label>
              <input
                type="checkbox"
                checked={columns.includes(name)}
                onchange={(event) => check(name, event.currentTarget.checked)}
              />
              <span title={name}>{name}</span>
            </label>
          </li>
        {/each}
      </ul>
    </section>
  </div>
  {#snippet action()}
    {#if known}<button class="button" onclick={undo}>{m.join_remove()}</button>{/if}
    <button class="button main" disabled={!trial?.linked || !columns.length} onclick={apply}>
      {known ? m.query_apply() : m.join_add()}
    </button>
  {/snippet}
</Dialog>

<style>
  .fields,
  .outcome {
    display: grid;
    grid-template-columns: 1fr 1fr;
  }

  .fields {
    padding: 4px 0 18px;
  }

  .fields > div {
    position: relative;
    display: grid;
    gap: 6px;
    min-width: 0;
    padding: 0 22px;
  }

  .fields button {
    display: flex;
    gap: 10px;
    align-items: center;
    justify-content: space-between;
    min-width: 0;
    font-weight: 400;
    text-align: left;
  }

  .fields button span {
    overflow: hidden;
    font-size: 13px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .options {
    --place: 300px;

    position: absolute;
    z-index: 1;
    top: calc(100% + 4px);
    left: 22px;
  }

  /* Hauteur fixe : la fenêtre ne saute pas d'un champ à l'autre. */
  .outcome {
    height: 292px;
    min-height: 0;
    border-top: 1px solid var(--couleur-filet);
    font-size: 13px;
    line-height: 18px;
  }

  section {
    min-width: 0;
    min-height: 0;
    padding: 12px 22px;
    overflow: auto;
    scrollbar-width: thin;
  }

  section + section {
    display: flex;
    flex-direction: column;
    padding: 0;
    overflow: hidden;
    border-left: 1px solid var(--couleur-filet);
  }

  section:focus-visible {
    outline-offset: -2px;
  }

  section p {
    margin-top: 8px;
  }

  .error {
    color: var(--couleur-alerte);
  }

  section p:first-child {
    margin-top: 0;
  }

  .alone {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 14px;
    margin-top: 4px;
    color: var(--couleur-texte-2);
    overflow-wrap: anywhere;
    user-select: text;
  }

  header {
    display: flex;
    gap: 14px;
    align-items: baseline;
    justify-content: space-between;
    padding: 12px 22px 6px;
  }

  .all {
    flex: none;
    color: var(--couleur-accent-texte);
    font-weight: 600;
  }

  .all:hover {
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  header + ul {
    min-height: 0;
    padding-bottom: 8px;
    overflow: auto;
    scrollbar-width: thin;
  }

  label {
    display: flex;
    gap: 12px;
    align-items: center;
    padding: 5px 22px;
    cursor: pointer;
  }

  label:hover {
    background: var(--couleur-retrait);
  }

  label span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
