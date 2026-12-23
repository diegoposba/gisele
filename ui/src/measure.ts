// Mesure de fluidité : la carte suit un trajet fixe, par le même chemin que les gestes de la souris.
import { invoke } from '@tauri-apps/api/core';
import { flush, panCenter, resetView, setClock, show3d, showDemo, turnBy, zoomCenter } from './map';

export type Report = {
  summary: {
    frames: number;
    fps: number;
    slowFrameMs: number;
    worstFrameMs: number;
    delayMs: number;
    slowDelayMs: number;
    workMs: number;
  };
  memory: { appMb: number; webviewMb: number | null };
  platform: string;
  version: string;
  debug: boolean;
};

/** Étape du trajet. `move` reçoit l'avancement (0 à 1) et ce qui a été parcouru depuis l'image précédente. */
type Step = { seconds: number; start?: () => void; move: (at: number, done: number) => void };

/** Un tour de cercle : la carte revient à son point de départ. */
function circle(radius: number): Step['move'] {
  const x = (p: number) => radius * Math.sin(2 * Math.PI * p);
  const y = (p: number) => radius * (1 - Math.cos(2 * Math.PI * p));
  return (at, done) => panCenter(x(at) - x(at - done), y(at) - y(at - done));
}

const zoom = (levels: number): Step['move'] => {
  return (_, done) => zoomCenter(levels * done);
};
const turn = (pixels: number): Step['move'] => {
  return (_, done) => turnBy(pixels * done, 0);
};

const PATH: Step[] = [
  { seconds: 3, move: circle(400) },
  { seconds: 5, move: zoom(6) },
  { seconds: 3, move: circle(600) },
  { seconds: 1.5, start: () => show3d(true), move: circle(100) },
  { seconds: 5, move: turn(900) },
  { seconds: 3, move: circle(600) },
  { seconds: 4, move: zoom(-5) },
  { seconds: 1.5, start: () => show3d(false), move: circle(100) },
  { seconds: 5, start: showDemo, move: turn(900) },
];

const nextFrame = () => new Promise<number>((resolve) => requestAnimationFrame(resolve));
const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

/** Horloge de Rust, estimée en mesurant l'aller-retour le plus rapide. */
async function rustClock(): Promise<() => number> {
  let best = { trip: Infinity, offset: 0 };
  for (let i = 0; i < 20; i++) {
    const before = performance.now();
    const rust = await invoke<number>('clock');
    const after = performance.now();
    if (after - before < best.trip) {
      best = { trip: after - before, offset: rust - (before + after) / 2 };
    }
  }
  return () => performance.now() + best.offset;
}

/** Fréquence de l'écran, telle que la page la perçoit au repos. */
async function screenRate(): Promise<number> {
  const intervals: number[] = [];
  let last = await nextFrame();
  for (let i = 0; i < 60; i++) {
    const now = await nextFrame();
    intervals.push(now - last);
    last = now;
  }
  intervals.sort((a, b) => a - b);
  return 1000 / intervals[30];
}

/** Lance le trajet. Renvoie `null` si `signal` l'interrompt. */
export async function measure(
  signal: AbortSignal,
): Promise<{ report: Report; screenHz: number } | null> {
  resetView();
  await wait(1500);
  const screenHz = await screenRate();
  setClock(await rustClock());
  await invoke('measure_start');
  try {
    for (const { seconds, start, move } of PATH) {
      start?.();
      const from = performance.now();
      let at = 0;
      while (at < 1 && !signal.aborted) {
        await nextFrame();
        const next = Math.min((performance.now() - from) / (seconds * 1000), 1);
        move(next, next - at);
        at = next;
        // Comme un vrai geste, reçu juste avant l'image : envoi immédiat.
        flush();
      }
    }
  } finally {
    setClock(null);
  }
  // Toujours arrêter la mesure côté Rust, même après une interruption.
  const report = await invoke<Report>('measure_stop');
  resetView();
  return signal.aborted ? null : { report, screenHz };
}
