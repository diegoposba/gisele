<script lang="ts">
  // Étiquettes, second onglet de la symbologie : le champ à écrire, son texte, sa place.
  import { untrack } from 'svelte';
  import type { Rgb } from './color';
  import ColorField from './ColorField.svelte';
  import { describeFailure } from './feature.svelte';
  import {
    faceCss,
    faceName,
    firstLabels,
    fontCss,
    HALO,
    lineSides,
    nearestFace,
    placementsFor,
    readFonts,
    setLabels,
    sides,
    SIZE,
    usualOrder,
    ZOOM,
    type Font,
    type Labels,
    type Side,
  } from './labels';
  import { formatSize, type Layer } from './layers';
  import { readFields } from './legend';
  import MenuField from './MenuField.svelte';
  import type { Group } from './menus';
  import { m } from './paraglide/messages.js';
  import { getLocale } from './paraglide/runtime.js';
  import RangeField from './RangeField.svelte';
  import Segment from './Segment.svelte';

  let { layer }: { layer: Layer } = $props();

  const edition = $derived(layer.edition);
  const bare = $derived(layer.labels === null);
  // Attendre la réponse de Rust ferait reculer les curseurs : elle ne compte que si autre chose les
  // change, l'annulation par exemple.
  let chosen = $derived.by(() => {
    void edition;
    return untrack(() => layer.labels);
  });
  /** Ce que l'on aura en cochant la case, tant que la couche n'a jamais eu d'étiquettes. */
  let first = $state.raw<Labels | null>(null);
  const labels = $derived(chosen ?? first);
  const shown = $derived(labels?.shown ?? false);
  let fonts = $state.raw<Font[]>([]);
  let error = $state<string | null>(null);
  /** Couleur dont le choix est déplié. */
  let open = $state<'color' | 'halo' | null>(null);

  const placements = $derived(placementsFor(layer.kind));
  const font = $derived(fonts.find(({ name }) => name === labels?.font));
  const missing = $derived(fonts.length > 0 && !font);
  /** Styles proposés. Une police absente prend ceux de celle qui la remplace. */
  const faces = $derived((font ?? fonts[0])?.faces ?? []);
  const face = $derived(labels && faces.length ? nearestFace(faces, labels) : labels);

  const fail = (code: unknown) => (error = describeFailure(String(code)));

  $effect(() => {
    readFonts().then((all) => (fonts = all), fail);
  });

  $effect(() => {
    // Les champs changent avec le fichier, et avec les tableaux reliés.
    void edition;
    if (!bare) return;
    const { id } = untrack(() => layer);
    firstLabels(id).then((labels) => {
      first = labels;
      if (!labels) error = m.labels_no_field();
    }, fail);
  });

  function set(change: Partial<Labels>) {
    chosen = { ...labels!, ...change };
    setLabels(layer.id, chosen);
  }

  async function fields(): Promise<Group[]> {
    const items = (await readFields(layer.id)).map(({ name }) => ({
      text: name,
      checked: name === labels!.field,
      run: () => {
        error = null;
        set({ field: name });
      },
    }));
    return [{ items }];
  }

  async function priorities(): Promise<Group[]> {
    const { priority } = labels!;
    const names = (await readFields(layer.id)).map(({ name }) => name);
    return [
      {
        items: [
          {
            text: usualOrder(layer.kind),
            checked: !priority,
            run: () => set({ priority: null }),
          },
        ],
      },
      {
        items: names.map((field) => ({
          text: field,
          checked: field === priority?.field,
          run: () => set({ priority: { field, ascending: priority?.ascending ?? false } }),
        })),
      },
    ].filter(({ items }) => items.length > 0);
  }

  /** L'un des deux zooms. L'autre le suit s'il le dépasse. */
  function setZoom(rank: 0 | 1, zoom: number) {
    const [from, to] = labels!.zooms;
    set({ zooms: rank ? [Math.min(from, zoom), zoom] : [zoom, Math.max(to, zoom)] });
  }

  const written = (zoom: number) => zoom.toLocaleString(getLocale());

  function families(): Group[] {
    const group = (own: boolean) => ({
      items: fonts
        .filter((font) => font.own === own)
        .map((each) => ({
          text: each.name,
          css: fontCss(each),
          checked: each === font,
          run: () => set({ font: each.name, ...nearestFace(each.faces, labels!) }),
        })),
    });
    return [group(true), group(false)].filter(({ items }) => items.length > 0);
  }

  function styles(): Group[] {
    const name = (font ?? fonts[0]).name;
    const items = faces.map((each) => ({
      text: faceName(each),
      css: faceCss(name, each),
      checked: each === face,
      run: () => set({ ...each }),
    }));
    return [{ items }];
  }

  function toggle(key: typeof open) {
    open = open === key ? null : key;
  }
</script>

{#snippet color(key: 'color' | 'halo', section: string, value: Rgb)}
  <ColorField
    label={m.style_color()}
    {section}
    color={value}
    open={shown && open === key}
    ontoggle={() => toggle(key)}
    oncolor={(picked) => set({ [key]: picked })}
  />
{/snippet}

{#snippet side(
  label: string,
  choices: { side: Side; text: string }[],
  value: Side,
  run: (side: Side) => void,
)}
  <MenuField
    {label}
    read={() => [
      {
        items: choices.map(({ side, text }) => ({
          text,
          checked: side === value,
          run: () => run(side),
        })),
      },
    ]}
  >
    <span>{choices.find(({ side }) => side === value)?.text}</span>
  </MenuField>
{/snippet}

{#snippet option(text: string, checked: boolean, run: (checked: boolean) => void)}
  <label>
    <input type="checkbox" {checked} onchange={({ currentTarget }) => run(currentTarget.checked)} />
    {text}
  </label>
{/snippet}

<section class="first" aria-label={m.style_labels()}>
  <label>
    <input
      disabled={!labels}
      type="checkbox"
      checked={shown}
      onchange={({ currentTarget }) => set({ shown: currentTarget.checked })}
    />
    {m.labels_show()}
  </label>
  {#if labels}
    <fieldset disabled={!shown}>
      <MenuField label={m.category_field()} read={fields} onerror={fail}>
        <span title={labels.field}>{labels.field}</span>
      </MenuField>
    </fieldset>
  {/if}
  {#if error || (shown && layer.lettering?.found === false)}
    <p class="error">{error ?? m.category_lost()}</p>
  {/if}
</section>
{#if labels}
  <fieldset disabled={!shown}>
    <section aria-label={m.labels_text()}>
      <h3>{m.labels_text()}</h3>
      <MenuField label={m.labels_font()} read={families}>
        <span title={labels.font} style={font && fontCss(font)}>
          {missing ? m.labels_font_missing({ name: labels.font }) : labels.font}
        </span>
      </MenuField>
      <MenuField label={m.labels_face()} read={styles}>
        <span style={font && face ? faceCss(font.name, face) : undefined}>
          {face && faceName(face)}
        </span>
      </MenuField>
      <RangeField
        label={m.style_size()}
        value={labels.size}
        min={SIZE[0]}
        max={SIZE[1]}
        log
        text={formatSize(labels.size)}
        onvalue={(size) => set({ size })}
      />
      {@render color('color', m.labels_text(), labels.color)}
    </section>
    <section aria-label={m.style_outline()}>
      <h3>{m.style_outline()}</h3>
      {@render color('halo', m.style_outline(), labels.halo)}
      <RangeField
        label={m.style_width()}
        value={labels.haloWidth}
        min={HALO[0]}
        max={HALO[1]}
        step={0.5}
        text={formatSize(labels.haloWidth)}
        onvalue={(haloWidth) => set({ haloWidth })}
      />
    </section>
    <section aria-label={m.labels_placement()}>
      <h3>{m.labels_placement()}</h3>
      {#if placements.points}
        {@render side(
          layer.kind === 'mixed' ? m.layer_points() : m.labels_side(),
          sides(),
          labels.side,
          (side) => set({ side }),
        )}
      {/if}
      {#if placements.lines}
        {@render side(
          layer.kind === 'mixed' ? m.layer_lines() : m.labels_side(),
          lineSides(),
          labels.lineSide,
          (lineSide) => set({ lineSide }),
        )}
        {@render option(m.labels_curved(), labels.curved, (curved) => set({ curved }))}
        {@render option(m.labels_repeated(), labels.repeated, (repeated) => set({ repeated }))}
      {/if}
      {#if placements.polygons}
        {@render option(m.labels_fits(), labels.fits, (fits) => set({ fits }))}
      {/if}
    </section>
    <section aria-label={m.labels_visibility()}>
      <h3>{m.labels_visibility()}</h3>
      <MenuField label={m.labels_priority()} read={priorities} onerror={fail}>
        <span title={labels.priority?.field}>
          {labels.priority?.field ?? usualOrder(layer.kind)}
        </span>
      </MenuField>
      {#if labels.priority}
        {const priority = $derived(labels.priority)}
        {#if shown && layer.lettering?.ordered === false}
          <p class="error">{m.category_lost()}</p>
        {/if}
        <div class="row">
          <span class="name">{m.labels_order()}</span>
          <Segment
            compact
            label={m.labels_order()}
            options={[
              { value: 'down', text: m.labels_order_down(), icon: 'trier-decroissant' },
              { value: 'up', text: m.labels_order_up(), icon: 'trier-croissant' },
            ]}
            value={priority.ascending ? 'up' : 'down'}
            onchoose={(way) => set({ priority: { ...priority, ascending: way === 'up' } })}
          />
        </div>
      {/if}
      {#each [m.labels_zoom_min(), m.labels_zoom_max()] as label, rank (rank)}
        {const zoom = $derived(labels.zooms[rank])}
        <RangeField
          {label}
          value={zoom}
          min={ZOOM[0]}
          max={ZOOM[1]}
          step={0.5}
          text={written(zoom)}
          onvalue={(zoom) => setZoom(rank as 0 | 1, zoom)}
        />
      {/each}
    </section>
  </fieldset>
{/if}

<style>
  /* Les graisses que l'interface n'utilise pas, pour montrer chaque style tel qu'il est. */
  @font-face {
    font-family: 'Bricolage Grotesque';
    src: url('../../crates/gisele-render/polices/bricolage-grotesque-200.ttf');
    font-weight: 200;
  }

  @font-face {
    font-family: 'Bricolage Grotesque';
    src: url('../../crates/gisele-render/polices/bricolage-grotesque-300.ttf');
    font-weight: 300;
  }

  @font-face {
    font-family: 'Bricolage Grotesque';
    src: url('../../crates/gisele-render/polices/bricolage-grotesque-800.ttf');
    font-weight: 800;
  }

  section {
    --nom-largeur: 70px;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 9px;
    padding: 10px 0 12px;
    border-top: 1px solid var(--couleur-filet);
  }

  .first {
    padding-top: 0;
    border: 0;
  }

  /* Grisés, les réglages montrent ce que la case permet de changer. */
  fieldset {
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }

  fieldset:disabled {
    opacity: 0.45;
  }

  fieldset:disabled :global(*) {
    pointer-events: none;
  }

  label {
    display: flex;
    align-items: center;
    justify-self: start;
    gap: 8px;
    font: 400 var(--texte-legende) var(--police-texte);
    cursor: pointer;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    font: 400 var(--texte-legende) var(--police-texte);
  }

  .name {
    width: var(--nom-largeur);
  }

  .error {
    color: var(--couleur-alerte);
    font: 400 var(--texte-legende) var(--police-texte);
  }
</style>
