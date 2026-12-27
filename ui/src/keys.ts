// Raccourcis du clavier : Ctrl sous Windows, Cmd sur Mac.
import { m } from './paraglide/messages.js';
import { newProject, openProject, saveProject } from './project.svelte';

const mac = navigator.userAgent.includes('Mac');

/** « Ctrl+Maj+S », ou « ⇧⌘S » sur Mac. */
export function keyName(letter: string, shift = false): string {
  if (mac) return `${shift ? '⇧' : ''}⌘${letter}`;
  return ['Ctrl', ...(shift ? [m.key_shift()] : []), letter].join('+');
}

/** Raccourcis du projet, valables partout sauf pendant une question. */
export function projectKeys(event: KeyboardEvent) {
  if (event.altKey || !(mac ? event.metaKey : event.ctrlKey)) return;
  const key = event.key.toLowerCase();
  if (event.shiftKey && key !== 's') return;
  const run = {
    n: newProject,
    o: openProject,
    s: () => void saveProject(event.shiftKey),
  }[key];
  if (!run) return;
  // Sinon, la page s'enregistrerait elle-même.
  event.preventDefault();
  // La table agrandie n'est pas une question.
  const question = document.querySelector('dialog:modal:not([data-passing])');
  if (!event.repeat && !question) run();
}
