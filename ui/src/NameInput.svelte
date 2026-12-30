<script lang="ts">
  // Nom que l'on peut réécrire au clic. Comme une valeur (`ValueField`), il garde l'aspect d'un
  // texte. Effacé, il redevient celui d'origine.
  import { m } from './paraglide/messages.js';

  type Props = {
    label: string;
    /** Écrit à la main. `null` : celui d'origine. */
    name: string | null;
    usual: string;
    onname: (name: string | null) => void;
  };
  let { label, name, usual, onname }: Props = $props();

  /** Ce qui est en train d'être écrit. */
  let draft = $state<string | null>(null);
  const text = $derived(name ?? usual);

  function finish() {
    const written = draft?.trim();
    draft = null;
    if (written === undefined || written === text) return;
    onname(written === '' || written === usual ? null : written);
  }

  function keydown(event: KeyboardEvent & { currentTarget: HTMLInputElement }) {
    if (event.key === 'Escape') draft = null;
    else if (event.key !== 'Enter') return;
    // Ni Échap ni Entrée ne doivent agir sur le panneau autour.
    event.preventDefault();
    event.stopPropagation();
    event.currentTarget.blur();
  }

  /** Au premier clic, tout est choisi : il n'y a plus qu'à écrire. Le clic droit, lui, n'ouvre pas
   *  la saisie : il est pour la couche. */
  function mousedown(event: MouseEvent & { currentTarget: HTMLInputElement }) {
    if (document.activeElement === event.currentTarget) return;
    event.preventDefault();
    if (event.button === 0) event.currentTarget.focus();
  }
</script>

<input
  type="text"
  autocomplete="off"
  spellcheck="false"
  aria-label={label}
  title={draft === null ? `${text}\n${m.name_hint()}` : undefined}
  value={draft ?? text}
  onfocus={(event) => {
    draft = text;
    event.currentTarget.select();
  }}
  oninput={(event) => (draft = event.currentTarget.value)}
  onblur={finish}
  onkeydown={keydown}
  onmousedown={mousedown}
/>

<style>
  input {
    width: 100%;
    min-width: 0;
    height: 22px;
    padding: 0;
    border: 0 solid transparent;
    border-width: 1px 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: inherit;
    text-overflow: ellipsis;
    user-select: text;
  }

  input:focus {
    outline: none;
    border-bottom-color: var(--couleur-accent-texte);
  }
</style>
