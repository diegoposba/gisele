<script lang="ts">
  // Sélecteur de couleur : la nuance dans le carré, la teinte sur la barre, ou la pipette.
  import {
    canPickFromScreen,
    pickFromScreen,
    sameColor,
    toHsv,
    toRgb,
    type Hsv,
    type Rgb,
  } from './color';
  import Icon from './Icon.svelte';
  import { formatPercent } from './layers';
  import { m } from './paraglide/messages.js';

  let { color, oncolor }: { color: Rgb; oncolor: (color: Rgb) => void } = $props();

  /** Pas des flèches du clavier. */
  const STEP = 0.02;

  /** Dernier choix fait ici. Une couleur noire ou grise ne dit plus sa teinte : lui, si. */
  let chosen = $state<Hsv | null>(null);
  const hsv = $derived(chosen && sameColor(toRgb(chosen), color) ? chosen : toHsv(color));

  const within = (part: number) => Math.max(0, Math.min(1, part));

  function choose(change: Partial<Hsv>) {
    chosen = { ...hsv, ...change };
    oncolor(toRgb(chosen));
  }

  function pick(event: PointerEvent & { currentTarget: HTMLElement }) {
    const { left, top, width, height } = event.currentTarget.getBoundingClientRect();
    choose({
      saturation: within((event.clientX - left) / width),
      value: within(1 - (event.clientY - top) / height),
    });
  }

  function pointerdown(event: PointerEvent & { currentTarget: HTMLElement }) {
    if (event.button !== 0) return;
    // Le geste continue même si la souris sort du carré.
    event.currentTarget.setPointerCapture(event.pointerId);
    pick(event);
  }

  function pointermove(event: PointerEvent & { currentTarget: HTMLElement }) {
    if (event.currentTarget.hasPointerCapture(event.pointerId)) pick(event);
  }

  function keydown(event: KeyboardEvent) {
    const across = { ArrowLeft: -STEP, ArrowRight: STEP }[event.key];
    const up = { ArrowDown: -STEP, ArrowUp: STEP }[event.key];
    if (across) choose({ saturation: within(hsv.saturation + across) });
    else if (up) choose({ value: within(hsv.value + up) });
    else return;
    event.preventDefault();
  }

  async function fromScreen() {
    const picked = await pickFromScreen();
    if (picked) oncolor(picked);
  }
</script>

<div class="picker" style:--teinte="hsl({hsv.hue} 100% 50%)">
  <div
    class="shades"
    role="slider"
    tabindex="0"
    aria-label={m.color_shade()}
    aria-valuemin={0}
    aria-valuemax={100}
    aria-valuenow={Math.round(hsv.saturation * 100)}
    aria-valuetext={m.color_shade_value({
      saturation: formatPercent(hsv.saturation * 100),
      brightness: formatPercent(hsv.value * 100),
    })}
    onpointerdown={pointerdown}
    onpointermove={pointermove}
    onkeydown={keydown}
  >
    <span
      class="mark"
      style:left="{hsv.saturation * 100}%"
      style:top="{(1 - hsv.value) * 100}%"
      style:background="rgb({color.join(' ')})"
    ></span>
  </div>
  <div class="hue">
    {#if canPickFromScreen}
      <button aria-label={m.color_from_screen()} onclick={fromScreen}>
        <Icon name="pipette" />
        <span class="tip" aria-hidden="true">{m.color_from_screen()}</span>
      </button>
    {/if}
    <input
      type="range"
      min={0}
      max={360}
      value={hsv.hue}
      aria-label={m.color_hue()}
      aria-valuetext="{Math.round(hsv.hue)}°"
      oninput={(event) => choose({ hue: event.currentTarget.valueAsNumber })}
    />
  </div>
</div>

<style>
  .picker {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
  }

  .shades {
    position: relative;
    height: 116px;
    background:
      linear-gradient(to top, #000, transparent), linear-gradient(to right, #fff, var(--teinte));
    cursor: crosshair;
    touch-action: none;
  }

  /* Même repère sur le carré et sur la barre : visible sur toutes les couleurs. */
  .mark {
    position: absolute;
    width: 14px;
    height: 14px;
    border: 2px solid #fff;
    outline: 1px solid rgb(0 0 0 / 0.55);
    transform: translate(-50%, -50%);
    pointer-events: none;
  }

  .hue {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  button {
    position: relative;
    display: grid;
    flex: none;
    place-items: center;
    width: 30px;
    height: 30px;
    margin: -3px 0 -3px -5px;
  }

  button:hover {
    background: var(--couleur-surface);
  }

  .tip {
    bottom: calc(100% + 6px);
    left: 0;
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
    height: 12px;
    background: linear-gradient(to right, #f00, #ff0, #0f0, #0ff, #00f, #f0f, #f00);
  }

  input::-webkit-slider-thumb {
    width: 12px;
    height: 18px;
    margin-top: -3px;
    appearance: none;
    border: 2px solid #fff;
    outline: 1px solid rgb(0 0 0 / 0.55);
    background: var(--teinte);
  }
</style>
