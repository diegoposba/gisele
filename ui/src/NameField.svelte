<script lang="ts">
  // Saisie du nom d'une couche ou d'un groupe, à la place de ce nom.
  type Props = {
    name: string;
    label: string;
    /** Fin de la saisie. `null` : abandonnée. `refocus` : rendre le clavier à la ligne. */
    onrenamed: (name: string | null, refocus: boolean) => void;
  };
  let { name, label, onrenamed }: Props = $props();

  function field(input: HTMLInputElement) {
    input.focus();
    input.select();
  }

  function keydown(event: KeyboardEvent & { currentTarget: HTMLInputElement }) {
    if (event.key === 'Enter') {
      // Sans quoi la même touche appuierait aussi sur la ligne, qui reprend le clavier.
      event.preventDefault();
      onrenamed(event.currentTarget.value, true);
    }
    if (event.key !== 'Escape') return;
    // Échap abandonne la saisie, sans fermer aussi les Préférences.
    event.stopPropagation();
    onrenamed(null, true);
  }
</script>

<input
  value={name}
  aria-label={label}
  spellcheck="false"
  onkeydown={keydown}
  onblur={(event) => onrenamed(event.currentTarget.value, false)}
  {@attach field}
/>

<style>
  /* Le champ prend exactement la place du nom : la ligne ne bouge pas. */
  input {
    width: calc(100% + 6px);
    height: 18px;
    margin-left: -6px;
    padding: 0 5px;
    border: 0;
    outline: 1px solid var(--couleur-filet-fort);
    background: var(--couleur-surface);
    color: inherit;
    font: 600 var(--texte-interface) var(--police-texte);
  }
</style>
