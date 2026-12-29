<script lang="ts">
  // Réglages d'un tableau CSV. Chaque choix se voit aussitôt sur ses premières lignes.
  import {
    previewCsv,
    setCsv,
    type CsvSettings,
    type Encoding,
    type Kind,
    type Preview,
    type Separator,
  } from './csv';
  import Dialog from './Dialog.svelte';
  import { formatValue } from './feature.svelte';
  import Icon from './Icon.svelte';
  import { describeError, type Layer } from './layers';
  import Menu from './Menu.svelte';
  import { m } from './paraglide/messages.js';
  import Segment from './Segment.svelte';

  let { layer, onclose }: { layer: Layer; onclose: () => void } = $props();

  /** Largeur gardée pour la liste des types, au bord droit de l'aperçu. */
  const MENU = 200;

  let preview = $state.raw<Preview | null>(null);
  /** Choix en cours. `null` : ceux du tableau, que le premier aperçu apporte. */
  let settings = $state.raw<CsvSettings | null>(null);
  let error = $state<string | null>(null);
  /** Colonne dont on choisit le type. */
  let picking = $state.raw<{
    name: string;
    kind: Kind;
    opener: HTMLElement;
    left: number;
    top: number;
  } | null>(null);
  let box = $state<HTMLElement>();
  let turn = 0;

  const separators: { value: Separator; text: string }[] = [
    { value: 'semicolon', text: m.csv_semicolon() },
    { value: 'comma', text: m.csv_comma() },
    { value: 'tab', text: m.csv_tab() },
    { value: 'pipe', text: m.csv_pipe() },
  ];
  const encodings: { value: Encoding; text: string }[] = [
    { value: 'utf8', text: 'UTF-8' },
    { value: 'windows', text: 'Windows' },
    { value: 'dos', text: 'MS-DOS' },
  ];
  const kinds: Record<Kind, string> = {
    text: m.csv_text(),
    point: m.csv_number_point(),
    comma: m.csv_number_comma(),
  };

  /** L'ancien aperçu reste affiché tant que le nouveau n'est pas prêt. */
  async function show(next: CsvSettings | null) {
    const mine = ++turn;
    settings = next;
    try {
      const read = await previewCsv(layer.id, next);
      if (mine !== turn) return;
      [preview, settings, error] = [read, read.settings, null];
    } catch (code) {
      if (mine === turn) error = describeError({ file: layer.source.file, code: String(code) });
    }
  }

  function setKind(name: string, kind: Kind) {
    void show({ ...settings, kinds: { ...settings?.kinds, [name]: kind } });
  }

  /** La colonne est retenue ici : au moment du choix, le menu est déjà fermé et `picking` vide. */
  function choices(name: string, current: Kind) {
    return (Object.keys(kinds) as Kind[]).map((kind) => ({
      text: kinds[kind],
      checked: kind === current,
      run: () => setKind(name, kind),
    }));
  }

  function pick(event: MouseEvent, name: string, kind: Kind) {
    const opener = event.currentTarget as HTMLElement;
    if (picking?.name === name || !box) {
      picking = null;
      return;
    }
    const [around, place] = [box, opener].map((element) => element.getBoundingClientRect());
    const left = Math.min(place.left - around.left, around.width - MENU);
    picking = { name, kind, opener, left, top: place.bottom - around.top + 2 };
  }

  function apply() {
    if (settings) setCsv(layer.id, settings);
    onclose();
  }

  $effect(() => void show(null));
</script>

<Dialog title={m.csv_title()} wide {onclose}>
  <div class="fields">
    <div>
      <h3>{m.csv_separator()}</h3>
      <!-- D'autres colonnes : leurs types ne valent plus. -->
      <Segment
        label={m.csv_separator()}
        options={separators}
        value={settings?.separator ?? preview?.separator ?? 'semicolon'}
        onchoose={(separator) => void show({ ...settings, separator, kinds: {} })}
      />
    </div>
    <div>
      <h3>{m.csv_encoding()}</h3>
      <Segment
        label={m.csv_encoding()}
        options={encodings}
        value={settings?.encoding ?? preview?.encoding ?? 'utf8'}
        onchoose={(encoding) => void show({ ...settings, encoding })}
      />
    </div>
  </div>
  <div class="preview" bind:this={box}>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (défile au clavier) -->
    <div
      class="scroller"
      tabindex="0"
      role="region"
      aria-label={m.csv_preview()}
      onscroll={() => (picking = null)}
    >
      {#if preview}
        <table>
          <thead>
            <tr>
              {#each preview.columns as { name, kind } (name)}
                <th scope="col" class={{ numeric: kind !== 'text' }}>
                  <strong title={name}>{name}</strong>
                  <button
                    aria-label={m.csv_kind({ column: name, kind: kinds[kind] })}
                    aria-haspopup="menu"
                    aria-expanded={picking?.name === name}
                    onclick={(event) => pick(event, name, kind)}
                  >
                    {kinds[kind]}<Icon name="chevron-bas" size={12} />
                  </button>
                </th>
              {/each}
            </tr>
          </thead>
          <tbody>
            {#each preview.rows as row, i (i)}
              <tr>
                {#each row as value, j (j)}
                  {const numeric = $derived(preview.columns[j].kind !== 'text')}
                  <td class={{ numeric, mono: numeric }}>
                    {value === null ? '' : formatValue(value)}
                  </td>
                {/each}
              </tr>
            {/each}
          </tbody>
        </table>
      {/if}
    </div>
    {#if picking}
      {const { name, kind, opener, left, top } = $derived(picking)}
      <div class="kinds" style:left="{left}px" style:top="{top}px">
        <Menu
          label={m.csv_kind({ column: name, kind: kinds[kind] })}
          groups={[{ items: choices(name, kind) }]}
          focus="current"
          {opener}
          onclose={(refocus) => {
            if (refocus) picking?.opener.focus();
            picking = null;
          }}
        />
      </div>
    {/if}
  </div>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#snippet action()}
    <button class="button main" disabled={!preview || error !== null} onclick={apply}>
      {m.query_apply()}
    </button>
  {/snippet}
</Dialog>

<style>
  .fields {
    display: flex;
    flex-wrap: wrap;
    gap: 14px 32px;
    padding: 4px 22px 18px;
  }

  .fields > div {
    display: grid;
    justify-items: start;
    gap: 6px;
  }

  .preview {
    position: relative;
    min-height: 0;
    border-top: 1px solid var(--couleur-filet);
  }

  /* Hauteur fixe : la fenêtre ne saute pas d'un réglage à l'autre. */
  .scroller {
    height: 292px;
    overflow: auto;
    font-size: 13px;
    line-height: 18px;
    scrollbar-width: thin;
  }

  .scroller:focus-visible,
  th button:focus-visible {
    outline-offset: -2px;
  }

  table {
    border-collapse: collapse;
  }

  th,
  td {
    max-width: 240px;
    padding: 5px 11px 4px;
    overflow: hidden;
    border-bottom: 1px solid var(--couleur-filet);
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  td {
    height: 28px;
  }

  :is(th, td):first-child {
    padding-left: 22px;
  }

  th {
    padding-block: 7px 3px;
    border-color: var(--couleur-filet-fort);
    vertical-align: bottom;
  }

  th strong {
    display: block;
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
  }

  .numeric {
    text-align: right;
  }

  th button {
    display: inline-flex;
    gap: 3px;
    align-items: center;
    margin: 0 -5px;
    padding: 2px 5px;
    color: var(--couleur-texte-2);
    font-size: 12px;
    font-weight: 400;
  }

  th button:is(:hover, [aria-expanded='true']) {
    background: var(--couleur-retrait);
    color: var(--couleur-texte);
  }

  .kinds {
    position: absolute;
    z-index: 1;
  }

  .error {
    padding: 10px 22px;
    border-top: 1px solid var(--couleur-filet);
    color: var(--couleur-alerte);
    font-size: 13px;
  }
</style>
