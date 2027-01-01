// Ménage des restes de compilation, que Cargo n'efface jamais. Lancé avant chaque `pnpm tauri`, il
// les pèse une fois par jour et ne fait rien tant qu'ils restent sous la limite. `pnpm clean` les
// efface tous, tout de suite.
//
// Seuls `target/debug` et `target/release` sont touchés. Ne pas lancer `cargo clean` sans option : il
// efface tout `target`, y compris les fichiers d'essai de `target/essais`.
import { spawnSync } from 'node:child_process';
import { closeSync, openSync, statSync, writeFileSync } from 'node:fs';
import { readdir, stat } from 'node:fs/promises';
import { join } from 'node:path';

/** En gigaoctets. */
const LIMIT = 12;
const DAY = 24 * 3600 * 1000;
const PROFILES = { debug: 'dev', release: 'release' };
/** Sa date est celle de la dernière pesée. */
const STAMP = join('target', '.menage');

/** Taille d'un dossier, en octets. Ce qui n'existe pas, ou plus, ne compte pas. */
async function weigh(folder) {
  const entries = await readdir(folder, { withFileTypes: true }).catch(() => []);
  const sizes = entries.map((entry) => {
    const path = join(folder, entry.name);
    if (entry.isDirectory()) return weigh(path);
    return stat(path).then(
      ({ size }) => size,
      () => 0,
    );
  });
  return (await Promise.all(sizes)).reduce((sum, size) => sum + size, 0);
}

async function total() {
  const sizes = await Promise.all(Object.keys(PROFILES).map((name) => weigh(join('target', name))));
  return sizes.reduce((sum, size) => sum + size, 0) / 1e9;
}

const written = (size) => `${size.toFixed(1).replace('.', ',')} Go`;

function weighedToday() {
  try {
    return Date.now() - statSync(STAMP).mtimeMs < DAY;
  } catch {
    return false;
  }
}

/** Windows refuse de toucher à un programme ouvert. */
function isOpen(folder) {
  try {
    closeSync(openSync(join('target', folder, 'gisele.exe'), 'r+'));
    return false;
  } catch (error) {
    return error.code !== 'ENOENT';
  }
}

function clean(...options) {
  for (const profile of Object.values(PROFILES)) {
    spawnSync('cargo', ['clean', '--quiet', '--profile', profile, ...options], {
      stdio: 'inherit',
    });
  }
}

const all = process.argv.includes('--all');
if (all || !weighedToday()) {
  const before = await total();
  const heavy = all || before > LIMIT;
  if (heavy && Object.keys(PROFILES).some(isOpen)) {
    console.log(`Restes de compilation : ${written(before)}. Fermez Gisèle pour les effacer.`);
  } else {
    if (heavy) {
      // D'abord ceux de Gisèle, vite refaits. Les bibliothèques seulement s'il le faut.
      if (!all) clean('--workspace');
      if (all || (await total()) > LIMIT) clean();
      const freed = before - (await total());
      console.log(`Ménage : ${written(freed)} de restes de compilation effacés.`);
    }
    // Sans compilation, `target` n'existe pas encore.
    if (before) writeFileSync(STAMP, '');
  }
}
