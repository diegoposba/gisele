<script lang="ts">
  // Une couleur : son code, et de quoi la changer juste en dessous.
  import { defaultColors, toHex, type Rgb } from './color';
  import ColorCode from './ColorCode.svelte';
  import ColorChooser from './ColorChooser.svelte';
  import Icon from './Icon.svelte';
  import { m } from './paraglide/messages.js';

  type Props = {
    label: string;
    /** Ce que la couleur colore, pour les lecteurs d'écran. */
    section: string;
    color: Rgb;
    open: boolean;
    /** Couleurs proposées. Sans elles, celles des nouvelles couches. */
    ready?: Rgb[];
    /** Présent si la couleur peut se choisir toute seule, comme le dit `matchText`. */
    matched?: boolean;
    matchText?: string;
    ontoggle: () => void;
    oncolor: (color: Rgb) => void;
    onmatch?: (matched: boolean) => void;
  };
  let {
    label,
    section,
    color,
    open,
    ready = defaultColors(),
    matched,
    matchText = m.style_match(),
    ontoggle,
    oncolor,
    onmatch,
  }: Props = $props();

  const id = $props.id();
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
    <div class="code">
      <ColorCode
        label={m.color_code({ section })}
        {color}
        {oncolor}
        onclick={() => open || ontoggle()}
      />
    </div>
  </div>
</div>

{#if open}
  <ColorChooser id="{id}-chooser" label={section} {color} {ready} {oncolor}>
    {#if matched !== undefined}
      <label class="match">
        <input
          type="checkbox"
          checked={matched}
          onchange={(event) => onmatch?.(event.currentTarget.checked)}
        />
        {matchText}
      </label>
    {/if}
  </ColorChooser>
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

  .code {
    position: absolute;
    inset: 1px 30px 1px 46px;
    display: grid;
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

  .match {
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
  }

  @media (prefers-reduced-motion: reduce) {
    .chevron {
      transition: none;
    }
  }
</style>
