// Commandes envoyées à la carte. Rust possède la caméra : ici, on ne fait que transmettre.
import { invoke } from '@tauri-apps/api/core';

/** Largeur du panneau, en pixels : il couvre la gauche de la carte. */
export const PANEL_WIDTH = 300;

let gesture = { dx: 0, dy: 0, zoom: 0, x: 0, y: 0 };
let gesturePending = false;
let turn = { dx: 0, dy: 0 };
let turnPending = false;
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
    if (turnPending) {
      void invoke('map_turn', { ...turn, anchor: visibleCenter() });
      turn = { dx: 0, dy: 0 };
      turnPending = false;
    }
    if (cursorPending) {
      void invoke('map_cursor', { position: cursor });
      cursorPending = false;
    }
  });
}

/** Centre de la partie visible de la carte, à droite du panneau. */
function visibleCenter(): [number, number] {
  return [(PANEL_WIDTH + window.innerWidth) / 2, window.innerHeight / 2];
}

/** Déplace la carte de `dx`, `dy` pixels ; `x`, `y` : position de la souris après ce déplacement. */
export function panBy(dx: number, dy: number, x: number, y: number) {
  gesture.dx += dx;
  gesture.dy += dy;
  gesture.x = x;
  gesture.y = y;
  gesturePending = true;
  schedule();
}

/** Déplace la carte depuis le centre de sa partie visible, pour le clavier. */
export function panCenter(dx: number, dy: number) {
  panBy(dx, dy, ...visibleCenter());
}

/** Tourne (`dx`) et incline (`dy`) la vue, en pixels de souris. */
export function turnBy(dx: number, dy: number) {
  turn.dx += dx;
  turn.dy += dy;
  turnPending = true;
  schedule();
}

export function show3d(show: boolean) {
  void invoke('show_3d', { show, anchor: visibleCenter() });
}

/** Amène la vue sur les volumes de démonstration. */
export function showDemo() {
  void invoke('show_demo', { anchor: visibleCenter() });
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
  zoomBy(delta, ...visibleCenter());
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
