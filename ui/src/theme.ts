// Thème de l'interface, clair ou sombre. Le choix est gardé d'une session à l'autre.
import { invoke } from '@tauri-apps/api/core';

export type Theme = 'light' | 'dark';

const KEY = 'gisele.theme';

export function getTheme(): Theme {
  return localStorage.getItem(KEY) === 'dark' ? 'dark' : 'light';
}

/** Applique le thème à la page, à la carte, puis à la barre de titre. */
function apply(theme: Theme) {
  document.documentElement.dataset.theme = theme === 'dark' ? 'sombre' : 'clair';
  void invoke('set_map_dark', { dark: theme === 'dark' });
  // Un échec ne touche que la barre de titre : la page, elle, a déjà le bon thème.
  invoke('set_theme', { theme }).catch(() => {});
}

export function setTheme(theme: Theme) {
  localStorage.setItem(KEY, theme);
  apply(theme);
}

/** À appeler avant le premier affichage, pour ne pas montrer un instant le mauvais thème. */
export function startTheme() {
  apply(getTheme());
}
