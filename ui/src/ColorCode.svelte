<script lang="ts">
  // Code d'une couleur, que l'on peut réécrire. Il prend la place que lui donne ce qui l'entoure.
  import { fromHex, toHex, type Rgb } from './color';

  type Props = { label: string; color: Rgb; oncolor: (color: Rgb) => void; onclick?: () => void };
  let { label, color, oncolor, onclick }: Props = $props();

  /** Code en cours de saisie. */
  let draft = $state<string | null>(null);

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

<input
  class="mono"
  aria-label={label}
  value={draft ?? toHex(color)}
  maxlength="9"
  spellcheck="false"
  autocomplete="off"
  {onclick}
  onfocus={(event) => event.currentTarget.select()}
  oninput={type}
  onblur={typed}
  onkeydown={keydown}
/>

<style>
  input {
    width: 100%;
    padding: 0 6px;
    border: 0;
    background: none;
    color: inherit;
    font-size: 12px;
    user-select: text;
  }
</style>
