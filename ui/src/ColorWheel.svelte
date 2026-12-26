<script lang="ts">
  // Cercle colorimétrique : la teinte tourne, la saturation va du centre au bord.
  import { sameColor, toHsv, toRgb, type Hsv, type Rgb } from './color';
  import { formatPercent } from './layers';
  import { m } from './paraglide/messages.js';
  import RangeField from './RangeField.svelte';

  let { color, oncolor }: { color: Rgb; oncolor: (color: Rgb) => void } = $props();

  /** Pas des flèches du clavier, en degrés et en part de la saturation. */
  const TURN = 5;
  const REACH = 0.05;

  /** Dernier choix fait ici. Une couleur noire ou grise ne dit plus sa teinte : lui, si. */
  let chosen = $state<Hsv | null>(null);
  const hsv = $derived(chosen && sameColor(toRgb(chosen), color) ? chosen : toHsv(color));
  const angle = $derived((hsv.hue * Math.PI) / 180);

  function choose(change: Partial<Hsv>) {
    chosen = { ...hsv, ...change };
    oncolor(toRgb(chosen));
  }

  function pick(event: PointerEvent & { currentTarget: HTMLElement }) {
    const { left, top, width } = event.currentTarget.getBoundingClientRect();
    const radius = width / 2;
    const [x, y] = [event.clientX - left - radius, event.clientY - top - radius];
    choose({
      hue: ((Math.atan2(x, -y) * 180) / Math.PI + 360) % 360,
      saturation: Math.min(1, Math.hypot(x, y) / radius),
    });
  }

  function pointerdown(event: PointerEvent & { currentTarget: HTMLElement }) {
    if (event.button !== 0) return;
    // Le geste continue même si la souris sort du cercle.
    event.currentTarget.setPointerCapture(event.pointerId);
    pick(event);
  }

  function pointermove(event: PointerEvent & { currentTarget: HTMLElement }) {
    if (event.currentTarget.hasPointerCapture(event.pointerId)) pick(event);
  }

  function keydown(event: KeyboardEvent) {
    const turn = { ArrowLeft: -TURN, ArrowRight: TURN }[event.key];
    const reach = { ArrowDown: -REACH, ArrowUp: REACH }[event.key];
    if (turn) choose({ hue: (hsv.hue + turn + 360) % 360 });
    else if (reach) choose({ saturation: Math.max(0, Math.min(1, hsv.saturation + reach)) });
    else return;
    event.preventDefault();
  }
</script>

<div
  class="wheel"
  role="slider"
  tabindex="0"
  aria-label={m.color_wheel()}
  aria-valuemin={0}
  aria-valuemax={360}
  aria-valuenow={Math.round(hsv.hue)}
  aria-valuetext={m.color_wheel_value({
    hue: Math.round(hsv.hue),
    saturation: formatPercent(hsv.saturation * 100),
  })}
  style:--dark={1 - hsv.value}
  onpointerdown={pointerdown}
  onpointermove={pointermove}
  onkeydown={keydown}
>
  <span
    style:left="{50 + 50 * hsv.saturation * Math.sin(angle)}%"
    style:top="{50 - 50 * hsv.saturation * Math.cos(angle)}%"
    style:background="rgb({color.join(' ')})"
  ></span>
</div>
<RangeField
  label={m.color_brightness()}
  value={Math.round(hsv.value * 100)}
  max={100}
  text={formatPercent(hsv.value * 100)}
  onvalue={(value) => choose({ value: value / 100 })}
/>

<style>
  /* Seul rond de l'interface avec les points des couches : c'est la forme de l'outil. */
  .wheel {
    position: relative;
    width: 176px;
    height: 176px;
    margin: 4px auto;
    border-radius: 50%;
    background:
      linear-gradient(rgb(0 0 0 / var(--dark)) 0 0),
      radial-gradient(closest-side, #fff, transparent),
      conic-gradient(#f00, #ff0, #0f0, #0ff, #00f, #f0f, #f00);
    cursor: crosshair;
    touch-action: none;
  }

  span {
    position: absolute;
    width: 14px;
    height: 14px;
    border: 2px solid #fff;
    border-radius: 50%;
    outline: 1px solid #000;
    transform: translate(-50%, -50%);
    pointer-events: none;
  }
</style>
