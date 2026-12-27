<script lang="ts">
  // Curseur entre deux valeurs, avec son nom et la valeur écrite, que l'on peut aussi réécrire.
  import ValueField from './ValueField.svelte';

  type Props = {
    label: string;
    value: number;
    min?: number;
    max: number;
    step?: number;
    /** Valeur telle qu'on l'écrit. */
    text: string;
    onvalue: (value: number) => void;
  };
  let { label, value, min = 0, max, step = 1, text, onvalue }: Props = $props();
  const id = $props.id();

  /** Une valeur écrite peut tomber entre deux crans du curseur. */
  function write(value: number) {
    const rounded = Number(value.toFixed(step < 1 ? 1 : 0));
    onvalue(Math.min(max, Math.max(min, rounded)));
  }
</script>

<div class="field">
  <label for={id}>{label}</label>
  <input
    {id}
    type="range"
    {min}
    {max}
    {step}
    {value}
    aria-valuetext={text}
    oninput={(event) => onvalue(event.currentTarget.valueAsNumber)}
  />
  <span class="mono"><ValueField {label} {text} onvalue={write} /></span>
</div>

<style>
  .field {
    display: flex;
    align-items: center;
    gap: 10px;
    font: 400 var(--texte-legende) var(--police-texte);
  }

  label {
    width: var(--nom-largeur, auto);
  }

  .mono {
    --valeur-largeur: 50px;

    display: flex;
    text-align: right;
  }

  input {
    flex: 1;
    min-width: 0;
    height: 18px;
    margin: 0;
    appearance: none;
    background: none;
    cursor: pointer;
  }

  input::-webkit-slider-runnable-track {
    height: 3px;
    background: var(--couleur-filet-fort);
  }

  input::-webkit-slider-thumb {
    width: 12px;
    height: 16px;
    margin-top: -6.5px;
    appearance: none;
    border: 2px solid var(--couleur-surface);
    outline: 1px solid var(--couleur-accent-texte);
    background: var(--couleur-accent);
  }
</style>
