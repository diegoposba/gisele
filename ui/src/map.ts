// Commandes envoyées à la carte. Rust possède la caméra : ici, on ne fait que transmettre.
import { invoke } from '@tauri-apps/api/core';
import type { BasemapId } from './basemaps';

/** Haut des panneaux, en pixels, sous la barre. */
export const PANEL_TOP = 84;
/** Vide laissé autour des données quand la carte se cadre dessus. */
const FIT_MARGIN = 40;
/** Ce qu'un panneau couvre sur un côté, avec sa marge. */
const PANEL_WIDTH = 336;
/** Ce que la barre d'état couvre en bas. */
export const COVERED_BOTTOM = 29;
/** Une bande de carte plus étroite, comme entre deux panneaux, ne montre rien d'utile. */
const LEAST_ZONE = 20;

/** Zone de la fenêtre, en pixels : gauche, haut, droite, bas. */
export type Zone = [number, number, number, number];

let coveredLeft = PANEL_WIDTH;
let coveredRight = 0;
/** Place de la table d'attributs. */
let table: Zone | null = null;

/** À appeler quand un panneau s'ouvre ou se ferme : le centre de la carte visible change. */
export function setPanels(left: boolean, right: boolean, place: Zone | null) {
  coveredLeft = left ? PANEL_WIDTH : 0;
  coveredRight = right ? PANEL_WIDTH : 0;
  table = place;
  showCenter();
}

/** Sans la souris sur la carte, les coordonnées lues sont celles du centre, qui a pu bouger. */
function showCenter() {
  if (!cursor) setCursor(null);
}

window.addEventListener('resize', showCenter);

function bottom(): number {
  return table ? table[1] : window.innerHeight - COVERED_BOTTOM;
}

let gesture = { dx: 0, dy: 0, zoom: 0, x: 0, y: 0 };
let gesturePending = false;
let turn = { dx: 0, dy: 0 };
let turnPending = false;
let cursor: [number, number] | null = null;
let cursorPending = false;
let scheduled = false;

/** Pendant une mesure : horloge de Rust, et heure du premier geste pas encore envoyé. */
let clock: (() => number) | null = null;
let at: number | null = null;

export function setClock(next: (() => number) | null) {
  clock = next;
  at = null;
}

/** Regroupe les gestes : un seul envoi par image, quel que soit le rythme de la souris. */
function schedule() {
  if (scheduled) return;
  scheduled = true;
  requestAnimationFrame(() => {
    scheduled = false;
    flush();
  });
}

/** Envoie tout de suite ce qui est en attente. */
export function flush() {
  if (gesturePending) {
    void invoke('map_gesture', { gesture: { ...gesture, at } });
    gesture = { ...gesture, dx: 0, dy: 0, zoom: 0 };
    gesturePending = false;
  }
  if (turnPending) {
    void invoke('map_turn', { ...turn, anchor: visibleCenter(), at });
    turn = { dx: 0, dy: 0 };
    turnPending = false;
  }
  at = null;
  if (cursorPending) {
    void invoke('map_cursor', { position: cursor ?? visibleCenter() });
    cursorPending = false;
  }
}

/** Centre de la partie visible de la carte, entre les panneaux. */
function visibleCenter(): [number, number] {
  return [(coveredLeft + window.innerWidth - coveredRight) / 2, (PANEL_TOP + bottom()) / 2];
}

/** Déplace la carte de `dx`, `dy` pixels ; `x`, `y` : position de la souris après ce déplacement. */
export function panBy(dx: number, dy: number, x: number, y: number) {
  gesture.dx += dx;
  gesture.dy += dy;
  gesture.x = x;
  gesture.y = y;
  gesturePending = true;
  at ??= clock?.() ?? null;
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
  at ??= clock?.() ?? null;
  schedule();
}

export function show3d(show: boolean) {
  void invoke('show_3d', { show, anchor: visibleCenter() });
}

/** Remet le nord en haut, sans changer l'inclinaison. */
export function northUp() {
  void invoke('north_up', { anchor: visibleCenter() });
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
  at ??= clock?.() ?? null;
  schedule();
}

/** Zoome sur le centre de la partie visible de la carte. */
export function zoomCenter(delta: number) {
  zoomBy(delta, ...visibleCenter());
}

/** Lieu dont on lit les coordonnées : sous la souris ou, sans elle, au centre de la carte visible. */
export function setCursor(position: [number, number] | null) {
  cursor = position;
  cursorPending = true;
  schedule();
}

/**
 * Amène au centre de la carte visible le lieu qui a cette première (`0`) ou seconde (`1`)
 * coordonnée. L'autre ne change pas.
 */
export function goTo(axis: 0 | 1, value: number) {
  void invoke('go_to', { axis, value, anchor: visibleCenter() });
}

export function resetView() {
  void invoke('reset_view');
}

export function showBasemap(basemap: BasemapId) {
  void invoke('show_basemap', { basemap });
}

/** Partie de la carte que les panneaux laissent libre, d'un seul tenant. */
export function freeArea(): Zone {
  return [
    coveredLeft + FIT_MARGIN,
    PANEL_TOP + FIT_MARGIN,
    window.innerWidth - coveredRight - FIT_MARGIN,
    bottom() - FIT_MARGIN,
  ];
}

/** Ce qui reste d'une zone une fois un panneau posé dessus. */
function uncover(zone: Zone, [left, top, right, bottom]: Zone): Zone[] {
  const [l, t, r, b] = zone;
  if (left >= r || right <= l || top >= b || bottom <= t) return [zone];
  const [high, low] = [Math.max(t, top), Math.min(b, bottom)];
  const rest: Zone[] = [
    [l, t, r, top],
    [l, bottom, r, b],
    [l, high, left, low],
    [right, high, r, low],
  ];
  return rest.filter(([l, t, r, b]) => r - l >= LEAST_ZONE && b - t >= LEAST_ZONE);
}

/** Toutes les zones où la carte se voit, y compris sous un panneau qui ne va pas jusqu'en bas. */
export function visibleZones(): Zone[] {
  let zones: Zone[] = [[0, 0, window.innerWidth, window.innerHeight]];
  if (table) zones = uncover(zones[0], table);
  // La fiche et les messages ne font que passer.
  for (const panel of document.querySelectorAll('.panel:not([data-passing] *, [data-passing])')) {
    const { left, top, right, bottom } = panel.getBoundingClientRect();
    zones = zones.flatMap((zone) => uncover(zone, [left, top, right, bottom]));
  }
  return zones;
}

/** Cadre la carte sur des couches, dans la partie que les panneaux laissent libre. */
export function showLayers(ids: number[]) {
  void invoke('show_layers', { ids, area: freeArea() });
}
