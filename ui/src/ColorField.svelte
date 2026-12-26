<script module lang="ts">
  /** Cercle déplié : il le reste d'une couleur à l'autre. */
  let wheelOpen = $state(false);
</script>

<script lang="ts">
  // Une couleur : son code, et de quoi la changer juste en dessous.
  import { tick } from 'svelte';
  import { fromHex, palettes, sameColor, toHex, type Rgb } from './color';
  import ColorWheel from './ColorWheel.svelte';
  import Icon from './Icon.svelte';
  import { m } from './paraglide/messages.js';

  type Props = {
    label: string;
    /** Ce que la couleur colore, pour les lecteurs d'écran. */
    section: string;
    color: Rgb;
    open: boolean;
    /** Présent si la couleur peut suivre celle de la couche. */
    matched?: boolean;
    ontoggle: () => void;
    oncolor: (color: Rgb) => void;
    onmatch?: (matched: boolean) => void;
  };
  let { label, section, color, open, matched, ontoggle, oncolor, onmatch }: Props = $props();

  const id = $props.id();
  const all = palettes();
  let wheel = $state<HTMLElement>();
  /** Code en cours de saisie. */
  let draft = $state<string | null>(null);
  const code = $derived(draft ?? toHex(color));

  function type(event: Event & { currentTarget: HTMLInputElement }) {
    draft = event.currentTarget.value;
    // Trois chiffres peuvent être le début de six : ils attendent la fin de la saisie.
    const typed = draft.replace('#', '').trim().length === 6 ? fromHex(draft) : null;
    if (typed) oncolor(typed);
  }

  function typed() {
    const color = draft === null ? null : fromHex(draft);
    draft = null;
    if (color) oncolor(color);
  }

  function keydown(event: KeyboardEvent) {
    if (event.key === 'Enter') typed();
    if (event.key !== 'Escape' || draft === null) return;
    // Échap abandonne la saisie, sans fermer aussi le panneau.
    event.stopPropagation();
    draft = null;
  }

  async function toggleWheel() {
    wheelOpen = !wheelOpen;
    await tick();
    wheel?.scrollIntoView({ block: 'nearest' });
  }
</script>

<div class="row">
  <span class="name" aria-hidden="true">{label}</span>
  <button
    class="current"
    aria-label={m.color_of({ section, code: toHex(color) })}
    aria-expanded={open}
    aria-controls="{id}-chooser"
    onclick={ontoggle}
  >
    <span class="sample" style:background="rgb({color.join(' ')})"></span>
    <span class="mono">{toHex(color)}</span>
    <span class={['chevron', { open }]}><Icon name="chevron-bas" size={14} /></span>
  </button>
</div>

{#if open}
  <div id="{id}-chooser" class="chooser" role="group" aria-label={section}>
    {#if matched !== undefined}
      <label class="match">
        <input
          type="checkbox"
          checked={matched}
          onchange={(event) => onmatch?.(event.currentTarget.checked)}
        />
        {m.style_match()}
      </label>
    {/if}
    <div class="palettes">
      {#each all as { id: palette, name, colors } (palette)}
        <div class={['palette', { apart: palette === 'categorie' }]} role="group" aria-label={name}>
          {#each colors as swatch, i (i)}
            <button
              aria-label={m.color_swatch({ palette: name, rank: i + 1 })}
              title={m.color_swatch({ palette: name, rank: i + 1 })}
              aria-pressed={sameColor(swatch, color)}
              style:background="rgb({swatch.join(' ')})"
              onclick={() => oncolor(swatch)}
            ></button>
          {/each}
        </div>
      {/each}
      <label class="code">
        {m.color_code()}
        <input
          class="mono"
          value={code}
          maxlength="9"
          spellcheck="false"
          autocomplete="off"
          onfocus={(event) => event.currentTarget.select()}
          oninput={type}
          onblur={typed}
          onkeydown={keydown}
        />
      </label>
    </div>
    <button class="toggle" aria-expanded={wheelOpen} onclick={toggleWheel}>
      {m.color_wheel()}
      <span class={['chevron', { open: wheelOpen }]}><Icon name="chevron-bas" size={14} /></span>
    </button>
    {#if wheelOpen}
      <div class="wheel" bind:this={wheel}><ColorWheel {color} {oncolor} /></div>
    {/if}
  </div>
{/if}

<style>
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    font: 400 var(--texte-legende) var(--police-texte);
  }

  .name {
    width: var(--nom-largeur, auto);
  }

  .current {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 9px;
    padding: 3px 7px 3px 3px;
    border: 1px solid var(--couleur-filet-fort);
  }

  .current:hover {
    background: var(--couleur-retrait);
  }

  .sample {
    width: 40px;
    height: 20px;
    /* Une couleur proche de celle du panneau doit rester visible. */
    box-shadow: inset 0 0 0 1px rgb(0 0 0 / 0.18);
  }

  .chevron {
    transition: transform 120ms ease-out;
  }

  .chevron.open {
    transform: rotate(180deg);
  }

  .current .chevron {
    margin-left: auto;
  }

  .chooser {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 10px;
    margin-top: 2px;
    padding: 12px;
    background: var(--couleur-retrait);
    font: 400 var(--texte-legende) var(--police-texte);
  }

  .match {
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
  }

  .palettes {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px 10px;
  }

  /* D'un seul tenant, comme les strates du panneau Couches. */
  .palette {
    display: flex;
    height: 24px;
  }

  .palette.apart {
    grid-column: 1 / -1;
    gap: 4px;
    height: 26px;
  }

  .palette button {
    position: relative;
    flex: 1;
    box-shadow: inset 0 0 0 1px rgb(0 0 0 / 0.1);
  }

  .palette button:hover {
    z-index: 1;
    outline: 1px solid var(--couleur-texte);
  }

  .palette [aria-pressed='true'],
  .palette button:focus-visible {
    z-index: 1;
    outline: 2px solid var(--couleur-texte);
    outline-offset: 1px;
  }

  .palette button:focus-visible {
    outline-color: var(--couleur-accent-texte);
  }

  /* À côté des neutres, dans la case qui reste. */
  .code {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .code input {
    flex: 1;
    min-width: 0;
    height: 24px;
    padding: 0 7px;
    border: 1px solid var(--couleur-filet-fort);
    background: var(--couleur-surface);
    color: inherit;
    font-size: 12px;
    user-select: text;
  }

  .toggle {
    display: flex;
    align-items: center;
    justify-content: space-between;
    color: var(--couleur-accent-texte);
    font-weight: 600;
  }

  .toggle:hover {
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .wheel {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
  }

  @media (prefers-reduced-motion: reduce) {
    .chevron {
      transition: none;
    }
  }
</style>
