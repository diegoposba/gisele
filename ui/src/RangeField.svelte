<script lang="ts">
  // Curseur entre deux valeurs, avec son nom et la valeur écrite.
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
</script>

<label>
  <span class="name">{label}</span>
  <input
    type="range"
    {min}
    {max}
    {step}
    {value}
    aria-valuetext={text}
    oninput={(event) => onvalue(event.currentTarget.valueAsNumber)}
  />
  <span class="mono" aria-hidden="true">{text}</span>
</label>

<style>
  label {
    display: flex;
    align-items: center;
    gap: 10px;
    font: 400 var(--texte-legende) var(--police-texte);
  }

  .name {
    width: var(--nom-largeur, auto);
  }

  .mono {
    width: 50px;
    text-align: right;
    white-space: nowrap;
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
