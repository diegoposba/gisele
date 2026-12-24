// Thème de l'interface : clair, sombre ou celui du système. Le choix est gardé d'une session à l'autre.
import { invoke } from '@tauri-apps/api/core';

export const themes = ['system', 'light', 'dark'] as const;
export type Theme = (typeof themes)[number];

const KEY = 'gisele.theme';
const systemDark = window.matchMedia('(prefers-color-scheme: dark)');

export function getTheme(): Theme {
  const saved = localStorage.getItem(KEY);
  return themes.find((theme) => theme === saved) ?? 'system';
}

function paint() {
  const theme = getTheme();
  const dark = theme === 'dark' || (theme === 'system' && systemDark.matches);
  document.documentElement.dataset.theme = dark ? 'sombre' : 'clair';
  void invoke('set_map_dark', { dark });
}

/** Applique le thème à la page, puis à la barre de titre. */
function apply() {
  paint();
  const theme = getTheme();
  // Un échec ne touche que la barre de titre : la page, elle, a déjà le bon thème.
  invoke('set_theme', { theme: theme === 'system' ? null : theme }).catch(() => {});
}

export function setTheme(theme: Theme) {
  localStorage.setItem(KEY, theme);
  apply();
}

/** À appeler avant le premier affichage, pour ne pas montrer un instant le mauvais thème. */
export function startTheme() {
  systemDark.addEventListener('change', paint);
  apply();
}
