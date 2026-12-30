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
    HALO,
    nearestFace,
    placementsFor,
    readFonts,
    setLabels,
    sides,
    SIZE,
    type Font,
    type Labels,
  } from './labels';
  import { formatSize, type Layer } from './layers';
  import { readFields } from './legend';
  import MenuField from './MenuField.svelte';
  import type { Group } from './menus';
  import { m } from './paraglide/messages.js';
  import RangeField from './RangeField.svelte';

  let { layer }: { layer: Layer } = $props();

  // Attendre la réponse de Rust ferait reculer les curseurs : elle ne compte que si autre chose les
  // change, l'annulation par exemple.
  let labels = $derived.by(() => {
    void layer.edition;
    return untrack(() => layer.labels);
  });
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

  function set(change: Partial<Labels>) {
    labels = { ...labels!, ...change };
    setLabels(layer.id, labels);
  }

  async function show(input: HTMLInputElement) {
    if (labels) return set({ shown: input.checked });
    try {
      labels = await firstLabels(layer.id);
      if (labels) setLabels(layer.id, labels);
      else error = m.labels_no_field();
    } catch (code) {
      fail(code);
    }
    input.checked = labels !== null;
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

  function families(): Group[] {
    const group = (own: boolean) => ({
      items: fonts
        .filter((font) => font.own === own)
        .map(({ name, faces }) => ({
          text: name,
          checked: name === labels!.font,
          run: () => set({ font: name, ...nearestFace(faces, labels!) }),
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
    open={open === key}
    ontoggle={() => toggle(key)}
    oncolor={(picked) => set({ [key]: picked })}
  />
{/snippet}

<section class="first" aria-label={m.style_labels()}>
  <label>
    <input
      disabled={layer.kind === 'lines'}
      type="checkbox"
      checked={labels?.shown ?? false}
      onchange={({ currentTarget }) => show(currentTarget)}
    />
    {m.labels_show()}
  </label>
  {#if layer.kind === 'lines'}<p class="detail">{m.soon()}</p>{/if}
  {#if labels?.shown}
    <MenuField label={m.category_field()} read={fields} onerror={fail}>
      <span title={labels.field}>{labels.field}</span>
    </MenuField>
  {/if}
  {#if error || (labels?.shown && layer.lettering?.found === false)}
    <p class="error">{error ?? m.category_lost()}</p>
  {/if}
</section>
{#if labels?.shown}
  <section aria-label={m.labels_text()}>
    <h3>{m.labels_text()}</h3>
    <MenuField label={m.labels_font()} read={families}>
      <span title={labels.font}>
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
      <MenuField
        label={m.labels_side()}
        read={() => [
          {
            items: sides().map(({ side, text }) => ({
              text,
              checked: side === labels!.side,
              run: () => set({ side }),
            })),
          },
        ]}
      >
        <span>{sides().find(({ side }) => side === labels!.side)?.text}</span>
      </MenuField>
    {/if}
    {#if placements.polygons}
      <label>
        <input
          type="checkbox"
          checked={labels.fits}
          onchange={({ currentTarget }) => set({ fits: currentTarget.checked })}
        />
        {m.labels_fits()}
      </label>
    {/if}
  </section>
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

  label {
    display: flex;
    align-items: center;
    justify-self: start;
    gap: 8px;
    font: 400 var(--texte-legende) var(--police-texte);
    cursor: pointer;
  }

  .error {
    color: var(--couleur-alerte);
    font: 400 var(--texte-legende) var(--police-texte);
  }
</style>
