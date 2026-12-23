// Commandes envoyées à la carte. Rust possède la caméra : ici, on ne fait que transmettre.
import { invoke } from '@tauri-apps/api/core';

/** Largeur du panneau, en pixels : il couvre la gauche de la carte. */
export const PANEL_WIDTH = 300;

let gesture = { dx: 0, dy: 0, zoom: 0, x: 0, y: 0 };
let gesturePending = false;
let cursor: [number, number] | null = null;
let cursorPending = false;
let scheduled = false;

/** Regroupe les gestes : un seul envoi par image, quel que soit le rythme de la souris. */
function schedule() {
  if (scheduled) return;
  scheduled = true;
  requestAnimationFrame(() => {
    scheduled = false;
    if (gesturePending) {
      void invoke('map_gesture', { gesture });
      gesture = { ...gesture, dx: 0, dy: 0, zoom: 0 };
      gesturePending = false;
    }
    if (cursorPending) {
      void invoke('map_cursor', { position: cursor });
      cursorPending = false;
    }
  });
}

/** Déplace la carte de `dx`, `dy` pixels : elle suit le curseur. */
export function panBy(dx: number, dy: number) {
  gesture.dx += dx;
  gesture.dy += dy;
  gesturePending = true;
  schedule();
}

/** Zoome de `delta` niveaux en gardant fixe le point `x`, `y` de l'écran. */
export function zoomBy(delta: number, x: number, y: number) {
  gesture.zoom += delta;
  gesture.x = x;
  gesture.y = y;
  gesturePending = true;
  schedule();
}

/** Zoome sur le centre de la partie visible de la carte. */
export function zoomCenter(delta: number) {
  zoomBy(delta, (PANEL_WIDTH + window.innerWidth) / 2, window.innerHeight / 2);
}

export function setCursor(position: [number, number] | null) {
  cursor = position;
  cursorPending = true;
  schedule();
}

export function resetView() {
  void invoke('reset_view');
}

export function showBasemap(show: boolean) {
  void invoke('show_basemap', { show });
}
