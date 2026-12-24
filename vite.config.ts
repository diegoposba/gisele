import { paraglideVitePlugin } from '@inlang/paraglide-js';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vite';

export default defineConfig({
  // Les chemins ci-dessous sont relatifs à ce dossier.
  root: 'ui',
  clearScreen: false,
  plugins: [
    paraglideVitePlugin({
      project: './project.inlang',
      outdir: './src/paraglide',
      strategy: ['localStorage', 'preferredLanguage', 'baseLocale'],
    }),
    svelte(),
  ],
  server: {
    port: 5173,
    strictPort: true,
    // Les tokens et les polices sont dans design/, à côté de ui/.
    fs: { allow: ['..'] },
    // La webview garde son cache d'un lancement à l'autre : une page périmée resterait vide.
    headers: { 'Cache-Control': 'no-store' },
    // Les erreurs de l'interface s'affichent dans le terminal.
    forwardConsole: true,
  },
  build: { outDir: '../dist', emptyOutDir: true },
});
