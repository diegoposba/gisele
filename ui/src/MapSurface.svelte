<script lang="ts">
  // Zone transparente au-dessus de la carte : elle capte souris et clavier, puis transmet à Rust.
  import { panBy, panCenter, setCursor, turnBy, zoomBy, zoomCenter } from './map';
  import { m } from './paraglide/messages.js';

  /** Vitesse de déplacement au clavier, en pixels par seconde. */
  const KEY_SPEED = 700;
  /** Sens de déplacement de la carte : aller à droite la fait glisser vers la gauche. */
  const ARROWS: Record<string, [number, number]> = {
    ArrowLeft: [1, 0],
    ArrowRight: [-1, 0],
    ArrowUp: [0, 1],
    ArrowDown: [0, -1],
  };

  let last: { id: number; x: number; y: number; turning: boolean } | null = null;
  let dragging = $state(false);
  let held: string[] = [];
  let lastTick = 0;

  function down(event: PointerEvent & { currentTarget: HTMLElement }) {
    if ((event.button !== 0 && event.button !== 2) || last) return;
    // Bouton droit, ou Ctrl et clic pour les pavés tactiles : tourner et incliner.
    const turning = event.button === 2 || event.ctrlKey;
    // La carte continue de suivre même si le curseur passe sur le panneau ou sort de la fenêtre.
    event.currentTarget.setPointerCapture(event.pointerId);
    last = { id: event.pointerId, x: event.clientX, y: event.clientY, turning };
    dragging = true;
  }

  function move(event: PointerEvent) {
    setCursor([event.clientX, event.clientY]);
    if (last?.id !== event.pointerId) return;
    const [x, y] = [event.clientX, event.clientY];
    if (last.turning) turnBy(x - last.x, y - last.y);
    else panBy(x - last.x, y - last.y, x, y);
    last = { ...last, x, y };
  }

  function up(event: PointerEvent) {
    if (last?.id !== event.pointerId) return;
    last = null;
    dragging = false;
  }

  function wheel(event: WheelEvent) {
    event.preventDefault();
    const pixels = event.deltaMode === WheelEvent.DOM_DELTA_LINE ? 33 : 1;
    // Un cran de molette (100 px) vaut un demi-niveau ; le pincement du pavé tactile envoie moins.
    const delta = -(event.deltaY * pixels) / (event.ctrlKey ? 60 : 200);
    zoomBy(delta, event.clientX, event.clientY);
  }

  /** Écouteur non passif : nécessaire pour empêcher la page de zoomer elle-même. */
  function captureWheel(node: HTMLElement) {
    node.addEventListener('wheel', wheel, { passive: false });
    return () => {
      node.removeEventListener('wheel', wheel);
      held = [];
    };
  }

  function keydown(event: KeyboardEvent) {
    if (event.ctrlKey || event.altKey || event.metaKey) return;
    if (event.key in ARROWS) {
      event.preventDefault();
      if (held.includes(event.key)) return;
      held.push(event.key);
      if (held.length === 1) {
        lastTick = performance.now();
        requestAnimationFrame(tick);
      }
    } else if (event.key === '+' || event.key === '=' || event.key === '-') {
      event.preventDefault();
      zoomCenter(event.key === '-' ? -0.5 : 0.5);
    }
  }

  function keyup(event: KeyboardEvent) {
    held = held.filter((key) => key !== event.key);
  }

  /** Déplacement continu tant qu'une flèche est enfoncée, à la même vitesse sur tous les écrans. */
  function tick(now: number) {
    if (!held.length) return;
    // Un appui bref déplace d'au moins une image ; une page ralentie ne fait pas de bond.
    const step = (KEY_SPEED * Math.min(Math.max(now - lastTick, 8), 50)) / 1000;
    lastTick = now;
    const dx = held.reduce((sum, key) => sum + ARROWS[key][0], 0);
    const dy = held.reduce((sum, key) => sum + ARROWS[key][1], 0);
    panCenter(dx * step, dy * step);
    requestAnimationFrame(tick);
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions (une carte se pilote au clavier) -->
<div
  class={['map', { dragging }]}
  role="application"
  aria-label={m.map_label()}
  tabindex="0"
  onpointerdown={down}
  onpointermove={move}
  onpointerup={up}
  onlostpointercapture={up}
  oncontextmenu={(event) => event.preventDefault()}
  onpointerleave={() => setCursor(null)}
  onkeydown={keydown}
  onkeyup={keyup}
  onblur={() => (held = [])}
  {@attach captureWheel}
></div>

<style>
  .map {
    position: fixed;
    inset: 0;
    cursor: grab;
    touch-action: none;
    user-select: none;
  }

  .map:focus {
    outline: none;
  }

  /* Le panneau couvre la gauche de la zone : le repère du clavier doit rester visible. */
  .map:focus-visible {
    outline: 3px solid Highlight;
    outline-offset: -3px;
  }

  .dragging {
    cursor: grabbing;
  }
</style>
