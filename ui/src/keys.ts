// Raccourcis du clavier : Ctrl sous Windows, Cmd sur Mac.
import { redo, refreshLayers, undo } from './layers';
import { m } from './paraglide/messages.js';
import { newProject, openProject, saveProject } from './project.svelte';

const mac = navigator.userAgent.includes('Mac');

/** « Ctrl+Maj+S », ou « ⇧⌘S » sur Mac. */
export function keyName(letter: string, shift = false): string {
  if (mac) return `${shift ? '⇧' : ''}⌘${letter}`;
  return ['Ctrl', ...(shift ? [m.key_shift()] : []), letter].join('+');
}

/** Raccourcis affichés. Ceux de l'autre système marchent aussi. */
export const REDO_KEY = keyName(mac ? 'Z' : 'Y', mac);
export const REFRESH_KEY = mac ? keyName('R') : 'F5';

/** Ce clic ajoute à la sélection, ou en retire. */
export function addsToSelection(event: MouseEvent): boolean {
  return mac ? event.metaKey : event.ctrlKey;
}

/** Un texte en cours de saisie a sa propre histoire. */
function isWriting({ target }: KeyboardEvent): boolean {
  if (target instanceof HTMLTextAreaElement) return true;
  return (
    target instanceof HTMLInputElement && !['range', 'checkbox', 'radio'].includes(target.type)
  );
}

/** Ce que fait une touche, ou rien. */
function action(event: KeyboardEvent): (() => void) | undefined {
  if (event.key === 'F5') return refreshLayers;
  if (!(mac ? event.metaKey : event.ctrlKey)) return undefined;
  const key = event.key.toLowerCase();
  if (event.shiftKey) {
    return { s: () => void saveProject(true), z: isWriting(event) ? undefined : redo }[key];
  }
  return {
    n: newProject,
    o: openProject,
    s: () => void saveProject(),
    r: refreshLayers,
    z: isWriting(event) ? undefined : undo,
    y: isWriting(event) ? undefined : redo,
  }[key];
}

/** Raccourcis valables partout, sauf pendant une question. */
export function shortcutKeys(event: KeyboardEvent) {
  const run = event.altKey ? undefined : action(event);
  if (!run) return;
  // Sinon, la page s'enregistrerait ou se rechargerait elle-même.
  event.preventDefault();
  // La table agrandie n'est pas une question.
  const question = document.querySelector('dialog:modal:not([data-passing])');
  if (!event.repeat && !question) run();
}
