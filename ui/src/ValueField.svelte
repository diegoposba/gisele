<script lang="ts">
  // Valeur que l'on peut réécrire. Elle garde l'aspect d'un texte, même pendant la saisie.
  import { readNumber } from './numbers';
  import { m } from './paraglide/messages.js';

  type Props = {
    label: string;
    /** Valeur telle qu'on la lit. */
    text: string;
    /** `written` : la même, telle qu'elle est écrite. */
    onvalue: (value: number, written: string) => void;
  };
  let { label, text, onvalue }: Props = $props();

  /** Ce qui est en train d'être écrit. Pendant ce temps, `text` peut changer sans gêner. */
  let draft = $state<string | null>(null);
  let first = '';
  const shown = $derived(draft ?? text);

  function focus(event: FocusEvent & { currentTarget: HTMLInputElement }) {
    first = draft = text;
    event.currentTarget.select();
  }

  /** Valide, ou revient à la valeur d'avant si ce n'est pas un nombre. */
  function finish() {
    const written = draft === null || draft === first ? '' : draft;
    const value = readNumber(written);
    draft = null;
    if (value !== null) onvalue(value, written);
  }

  function keydown(event: KeyboardEvent & { currentTarget: HTMLInputElement }) {
    if (event.key === 'Escape') draft = null;
    else if (event.key !== 'Enter') return;
    // Ni Échap ni Entrée ne doivent agir sur le panneau autour.
    event.preventDefault();
    event.stopPropagation();
    event.currentTarget.blur();
  }

  /** Au premier clic, tout est choisi : il n'y a plus qu'à écrire. */
  function mousedown(event: MouseEvent & { currentTarget: HTMLInputElement }) {
    if (document.activeElement === event.currentTarget) return;
    event.preventDefault();
    event.currentTarget.focus();
  }
</script>

<input
  type="text"
  inputmode="decimal"
  autocomplete="off"
  spellcheck="false"
  aria-label={label}
  title={m.value_hint()}
  value={shown}
  style:--longueur={shown.length}
  onfocus={focus}
  oninput={(event) => (draft = event.currentTarget.value)}
  onblur={finish}
  onkeydown={keydown}
  onmousedown={mousedown}
/>

<style>
  /* Chiffres à largeur fixe : un caractère vaut un `ch`. */
  input {
    width: max(var(--valeur-largeur, 0px), calc(var(--longueur) * 1ch));
    margin-bottom: -1px;
    padding: 0;
    border: 0 solid transparent;
    border-bottom-width: 1px;
    background: none;
    color: inherit;
    font: inherit;
    text-align: inherit;
    user-select: text;
  }

  input:hover {
    border-color: var(--couleur-filet-fort);
  }

  input:focus {
    outline: none;
    border-color: var(--couleur-accent-texte);
  }
</style>
