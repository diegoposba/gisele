<script lang="ts">
  // Placer les lignes d'un tableau sur la carte : quelles colonnes, dans quel système de
  // coordonnées, et combien de lignes y trouvent leur place. Rien ne change avant le bouton du bas.
  import { untrack } from 'svelte';
  import ColumnSelect from './ColumnSelect.svelte';
  import { crsHints, withUsualName, type CrsChoice } from './crs';
  import CrsPicker from './CrsPicker.svelte';
  import Dialog from './Dialog.svelte';
  import { counted, describeError, type Layer } from './layers';
  import { m } from './paraglide/messages.js';
  import { getLocale } from './paraglide/runtime.js';
  import { pointColumns, setPoints, tryPoints, type PointTrial } from './points';

  type Props = {
    layer: Layer;
    /** Relié à une couche, le tableau le reste : les points sont une couche de plus. */
    joined: boolean;
    onclose: () => void;
  };
  let { layer, joined, onclose }: Props = $props();

  /** Déjà sur la carte : la fenêtre montre et change la façon dont elle y est. */
  const known = untrack(() => layer.source.points);

  let columns = $state.raw<string[]>([]);
  let read = $state(false);
  let x = $state(known?.x ?? null);
  let y = $state(known?.y ?? null);
  /** Résultat, et les colonnes qui l'ont donné. L'ancien reste affiché en attendant le nouveau. */
  let trial = $state.raw<(PointTrial & { x: string; y: string }) | null>(null);
  let error = $state<string | null>(null);
  /** Système de la couche à l'ouverture de la fenêtre. */
  let before = $state.raw<CrsChoice | null>(null);
  /** Choisi dans la liste, pour ces colonnes. */
  let picked = $state.raw<CrsChoice | null>(null);
  let turn = 0;

  const ready = $derived(trial !== null && trial.x === x && trial.y === y);
  const same = $derived(known !== null && known.x === x && known.y === y);
  const likely = $derived((trial?.suggested ?? []).map(withUsualName));
  const crs = $derived(picked ?? (same ? before : null) ?? likely.at(0) ?? null);

  function fail(code: unknown) {
    error = describeError({ file: layer.source.file, code: String(code) });
  }

  async function test(x: string, y: string) {
    const mine = ++turn;
    try {
      const result = await tryPoints(layer.id, { x, y });
      if (mine === turn) [trial, error] = [{ ...result, x, y }, null];
    } catch (code) {
      if (mine !== turn) return;
      trial = null;
      fail(code);
    }
  }

  $effect(() => {
    pointColumns(layer.id).then((found) => {
      columns = found.columns;
      // Celles de la couche ne sont peut-être plus dans le fichier.
      [x, y, read] = [found.points?.x ?? null, found.points?.y ?? null, true];
    }, fail);
    if (known) {
      void crsHints(layer.id).then(({ current }) => (before = current && withUsualName(current)));
    }
  });

  $effect(() => {
    if (read && x && y) void test(x, y);
  });

  function choose(side: 'x' | 'y', name: string) {
    if (side === 'x') x = name;
    else y = name;
    picked = null;
  }

  function swap() {
    [x, y, picked] = [y, x, null];
  }

  function apply() {
    if (!x || !y || !crs) return;
    setPoints(layer.id, { x, y }, crs.code);
    onclose();
  }

  function undo() {
    setPoints(layer.id, null, layer.crs);
    onclose();
  }

  function placed({ placed, count }: PointTrial): string {
    const all = count.toLocaleString(getLocale());
    return counted(
      placed,
      ({ count }) => m.points_placed_one({ count, all }),
      ({ count }) => m.points_placed_many({ count, all }),
    );
  }
</script>

<Dialog title={m.points_title({ name: layer.name })} wide {onclose}>
  <div class="fields">
    <ColumnSelect
      label={m.points_x()}
      value={x}
      options={columns}
      onchoose={(name) => choose('x', name)}
    />
    <ColumnSelect
      label={m.points_y()}
      value={y}
      options={columns}
      onchoose={(name) => choose('y', name)}
    />
  </div>
  <div class="outcome">
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (défile au clavier) -->
    <section tabindex="0" aria-label={m.join_outcome()} aria-live="polite">
      {#if error}
        <p class="error" role="alert">{error}</p>
      {:else if trial}
        <h3 class={{ error: !trial.placed }}>{placed(trial)}</h3>
        {#if joined && trial.placed}<p>{m.points_joined()}</p>{/if}
        {#if trial.empty}
          <p>{counted(trial.empty, m.points_empty_one, m.points_empty_many)}</p>
        {/if}
        {#if trial.odd}
          <p>{counted(trial.odd, m.points_odd_one, m.points_odd_many)}</p>
          <ul class="examples">
            {#each trial.examples as value (value)}<li>{value}</li>{/each}
          </ul>
        {/if}
        {#if ready && trial.swapped}
          <p>
            {m.points_swapped()}
            <button class="swap" onclick={swap}>{m.points_swap()}</button>
          </p>
        {:else if ready && trial.placed && !crs}
          <p>{m.points_unknown()}</p>
        {/if}
      {:else if read && !(x && y)}
        <p>{m.points_none()}</p>
      {/if}
    </section>
    <section>
      <header>
        <h3>{m.crs_title()}</h3>
        <span class="detail">{crs?.name}</span>
      </header>
      <CrsPicker {likely} current={crs?.code} onpick={(crs) => (picked = crs)} />
    </section>
  </div>
  {#snippet action()}
    {#if known}<button class="button" onclick={undo}>{m.points_remove()}</button>{/if}
    <button class="button main" disabled={!ready || !trial?.placed || !crs} onclick={apply}>
      {known ? m.query_apply() : m.points_add()}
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

  /* Hauteur fixe : la fenêtre ne saute pas d'une colonne à l'autre. */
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
    display: grid;
    grid-template-rows: auto 1fr;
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

  section p:first-child {
    margin-top: 0;
  }

  .error {
    color: var(--couleur-alerte);
  }

  .swap {
    color: var(--couleur-accent-texte);
    font-weight: 600;
  }

  .swap:hover {
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .examples {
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
    padding: 12px 22px 10px;
  }

  header h3 {
    flex: none;
  }

  header span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
