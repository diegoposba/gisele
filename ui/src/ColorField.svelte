<script lang="ts">
  // Une couleur : son code, et de quoi la changer juste en dessous.
  import { defaultColors, fromHex, sameColor, toHex, type Rgb } from './color';
  import ColorPicker from './ColorPicker.svelte';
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
  const defaults = defaultColors();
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
</script>

<div class="row">
  <span class="name" aria-hidden="true">{label}</span>
  <div class="field">
    <button
      aria-label={m.color_of({ section, code: toHex(color) })}
      aria-expanded={open}
      aria-controls="{id}-chooser"
      onclick={ontoggle}
    >
      <span class="sample" style:background="rgb({color.join(' ')})"></span>
      <span class={['chevron', { open }]}><Icon name="chevron-bas" size={14} /></span>
    </button>
    <!-- Posé sur le bouton : le clic déplie aussi le choix. -->
    <input
      class="mono"
      aria-label={m.color_code({ section })}
      value={code}
      maxlength="9"
      spellcheck="false"
      autocomplete="off"
      onclick={() => open || ontoggle()}
      onfocus={(event) => event.currentTarget.select()}
      oninput={type}
      onblur={typed}
      onkeydown={keydown}
    />
  </div>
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
    <div class="defaults" role="group" aria-label={m.color_defaults()}>
      {#each defaults as choice, i (i)}
        <button
          aria-label={m.color_default({ rank: i + 1, code: toHex(choice) })}
          aria-pressed={sameColor(choice, color)}
          style:background="rgb({choice.join(' ')})"
          onclick={() => oncolor(choice)}
        ></button>
      {/each}
    </div>
    <ColorPicker {color} {oncolor} />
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

  .field {
    position: relative;
    flex: 1;
    min-width: 0;
  }

  .field button {
    display: flex;
    align-items: center;
    justify-content: space-between;
    width: 100%;
    padding: 3px 7px 3px 3px;
    border: 1px solid var(--couleur-filet-fort);
  }

  .field:hover button {
    background: var(--couleur-retrait);
  }

  .field input {
    position: absolute;
    inset: 1px 30px 1px 46px;
    padding: 0 6px;
    border: 0;
    background: none;
    color: inherit;
    font-size: 12px;
    user-select: text;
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

  .chooser {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
    padding: 10px;
    background: var(--couleur-retrait);
    font: 400 var(--texte-legende) var(--police-texte);
  }

  .match {
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
  }

  .defaults {
    display: flex;
    gap: 4px;
  }

  .defaults button {
    flex: 1;
    height: 22px;
    box-shadow: inset 0 0 0 1px rgb(0 0 0 / 0.1);
  }

  .defaults button:hover {
    outline: 1px solid var(--couleur-texte);
  }

  .defaults [aria-pressed='true'],
  .defaults button:focus-visible {
    outline: 2px solid var(--couleur-texte);
    outline-offset: 1px;
  }

  .defaults button:focus-visible {
    outline-color: var(--couleur-accent-texte);
  }

  @media (prefers-reduced-motion: reduce) {
    .chevron {
      transition: none;
    }
  }
</style>
