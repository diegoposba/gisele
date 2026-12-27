// Projet en cours. Rust l'ouvre et l'enregistre, et sait s'il a changé ; ici, on demande quoi faire
// des modifications avant de passer à autre chose.
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { m } from './paraglide/messages.js';

/** Mêmes champs que `ProjectInfo`, dans src-tauri/src/session.rs. */
type ProjectInfo = {
  /** `null` : il n'a jamais été enregistré. */
  name: string | null;
  modified: boolean;
  /** Du plus récent au plus ancien. */
  recents: { name: string; folder: string; path: string }[];
};

let info = $state.raw<ProjectInfo>({ name: null, modified: false, recents: [] });
/** Ce qui attend une réponse au sujet des modifications. */
let waiting = $state.raw<(() => void) | null>(null);
/** Une fenêtre du système est ouverte : il n'en faut pas une seconde. */
let busy = false;

export const project = {
  get name() {
    return info.name;
  },
  get recents() {
    return info.recents;
  },
  /** Il faut demander s'il faut enregistrer. */
  get asking() {
    return waiting !== null;
  },
  /** Titre de la fenêtre. L'étoile : il y a quelque chose à enregistrer. */
  get title() {
    if (info.name === null && !info.modified) return 'Gisèle';
    return `${info.modified ? '*' : ''}${info.name ?? m.project_untitled()} - Gisèle`;
  },
};

/** À garder branché tant que l'application est ouverte. */
export function followProject() {
  const offs = [
    listen<ProjectInfo>('project-changed', (e) => (info = e.payload)),
    listen('project-dropped', () => leave(() => void invoke('open_dropped'))),
    listen('window-closing', () => leave(() => void invoke('close_window'))),
  ];
  void Promise.all(offs)
    .then(() => invoke<ProjectInfo>('project_info'))
    .then((first) => (info = first));
  return () => {
    for (const off of offs) void off.then((stop) => stop());
  };
}

/** Passe à autre chose, une fois réglé le sort des modifications. */
function leave(next: () => void) {
  if (info.modified) waiting = next;
  else next();
}

export async function answer(choice: 'save' | 'discard' | 'cancel') {
  const next = waiting;
  waiting = null;
  if (choice === 'cancel') return;
  if (choice === 'save' && !(await saveProject())) return;
  next?.();
}

async function alone<T>(ask: () => Promise<T>): Promise<T | undefined> {
  if (busy) return undefined;
  busy = true;
  try {
    return await ask();
  } finally {
    busy = false;
  }
}

export function newProject() {
  leave(() => void invoke('new_project'));
}

export function openProject() {
  const prompt = { title: m.project_open_title(), filter: m.project_file_type() };
  leave(() => void alone(() => invoke('choose_project', prompt)));
}

export function openRecent(path: string) {
  leave(() => void invoke('open_recent', { path }));
}

/** `elsewhere` : dans un autre fichier. Faux si rien n'a été enregistré. */
export async function saveProject(elsewhere = false): Promise<boolean> {
  const prompt = {
    title: m.project_save_title(),
    filter: m.project_file_type(),
    name: m.project_untitled(),
  };
  const saved = await alone(() => invoke<boolean>('save_project', { elsewhere, prompt }));
  return saved ?? false;
}

/** Demande où se trouve le fichier d'une couche. Rust cherche les autres au même endroit. */
export function locateFile(id: number, file: string) {
  const prompt = { title: m.layer_locate_title({ file }), filter: m.layers_file_type() };
  void alone(() => invoke('locate_file', { id, ...prompt }));
}
