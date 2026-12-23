<script lang="ts">
  // Zone transparente au-dessus de la carte : elle capte la souris et transmet les gestes à Rust.
  import { invoke } from '@tauri-apps/api/core';
  import { m } from './paraglide/messages.js';

  let gesture = { dx: 0, dy: 0, zoom: 0, x: 0, y: 0 };
  let scheduled = false;
  let last: { id: number; x: number; y: number } | null = null;
  let dragging = $state(false);

  /** Regroupe les gestes : un seul message par image, quel que soit le rythme de la souris. */
  function schedule() {
    if (scheduled) return;
    scheduled = true;
    requestAnimationFrame(() => {
      scheduled = false;
      void invoke('map_gesture', { gesture });
      gesture = { ...gesture, dx: 0, dy: 0, zoom: 0 };
    });
  }

  function down(event: PointerEvent & { currentTarget: HTMLElement }) {
    if (event.button !== 0 || last) return;
    // La carte continue de suivre même si le curseur passe sur le panneau ou sort de la fenêtre.
    event.currentTarget.setPointerCapture(event.pointerId);
    last = { id: event.pointerId, x: event.clientX, y: event.clientY };
    dragging = true;
  }

  function move(event: PointerEvent) {
    if (last?.id !== event.pointerId) return;
    gesture.dx += event.clientX - last.x;
    gesture.dy += event.clientY - last.y;
    last = { id: event.pointerId, x: event.clientX, y: event.clientY };
    schedule();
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
    gesture.zoom -= (event.deltaY * pixels) / (event.ctrlKey ? 60 : 200);
    gesture.x = event.clientX;
    gesture.y = event.clientY;
    schedule();
  }

  /** Écouteur non passif : nécessaire pour empêcher la page de zoomer elle-même. */
  function captureWheel(node: HTMLElement) {
    node.addEventListener('wheel', wheel, { passive: false });
    return () => node.removeEventListener('wheel', wheel);
  }
</script>

<div
  class={['map', { dragging }]}
  role="application"
  aria-label={m.map_label()}
  onpointerdown={down}
  onpointermove={move}
  onpointerup={up}
  onlostpointercapture={up}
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

  .dragging {
    cursor: grabbing;
  }
</style>
