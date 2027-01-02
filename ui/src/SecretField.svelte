<script lang="ts">
  // Champ qui contient une clé ou un mot de passe : masqué, avec un œil pour le voir.
  import { tick } from 'svelte';
  import Icon from './Icon.svelte';

  type Props = {
    id: string;
    value: string;
    /** Il contient quelque chose à cacher : l'œil paraît. */
    secret: boolean;
    /** Tout y est caché, comme un mot de passe. Sinon, la page masque elle-même ce qu'il faut. */
    dots?: boolean;
    placeholder?: string;
    /** Ce que fait l'œil. */
    show: string;
    hide: string;
    /** `finished` : un texte collé, ou le champ que l'on quitte, et rien ne doit s'y voir. */
    onwrite?: (finished: boolean) => void;
    onreveal: (visible: boolean) => Promise<void>;
  };
  let {
    id,
    value = $bindable(),
    secret,
    dots = false,
    placeholder = '',
    show,
    hide,
    onwrite,
    onreveal,
  }: Props = $props();

  let visible = $state(false);
  let field = $state<HTMLInputElement>();

  async function toggle() {
    visible = !visible;
    await onreveal(visible);
    await tick();
    // Dans une longue adresse, la clé est souvent tout au bout.
    if (field) field.scrollLeft = visible ? field.scrollWidth : 0;
  }

  function input(event: Event) {
    // L'événement « paste » arrive avant le texte : c'est celui-ci qui l'apporte.
    const how = (event as InputEvent).inputType;
    onwrite?.(!visible && ['insertFromPaste', 'insertFromDrop'].includes(how));
  }
</script>

<div class={{ secret }}>
  <input
    bind:this={field}
    {id}
    type={dots && !visible ? 'password' : 'text'}
    autocomplete={dots ? 'new-password' : 'off'}
    spellcheck="false"
    {placeholder}
    bind:value
    oninput={input}
    onchange={() => onwrite?.(!visible)}
  />
  {#if secret}
    <button
      type="button"
      aria-label={visible ? hide : show}
      title={visible ? hide : show}
      aria-pressed={visible}
      onclick={toggle}
    >
      <Icon name={visible ? 'oeil' : 'oeil-barre'} />
    </button>
  {/if}
</div>

<style>
  div {
    position: relative;
    min-width: 0;
  }

  input {
    width: 100%;
    height: 32px;
    padding: 0 9px;
    border: 1px solid var(--couleur-filet-fort);
    background: none;
    color: inherit;
    /* Sans points de suspension : un champ défilé jusqu'au bout paraîtrait vide. */
    font: inherit;
    user-select: text;
  }

  .secret input {
    padding-right: 38px;
  }

  ::placeholder {
    color: var(--couleur-texte-2);
  }

  /* L'œil du navigateur ferait double emploi. */
  input::-ms-reveal {
    display: none;
  }

  button {
    position: absolute;
    inset: 1px 1px 1px auto;
    display: grid;
    place-items: center;
    width: 34px;
  }

  button:hover {
    background: var(--couleur-retrait);
  }

  button:focus-visible {
    outline-offset: -2px;
  }
</style>
