// Refuse toute dépendance npm dont la licence n'est pas dans la liste.
// Les outils de développement ne sont pas livrés : on y tolère en plus la MPL-2.0 (lightningcss).
import { execSync } from 'node:child_process';

const allowed = new Set([
  'MIT',
  'MIT-0',
  'ISC',
  'Apache-2.0',
  'Apache-2.0 WITH LLVM-exception',
  'BSD-2-Clause',
  'BSD-3-Clause',
  '0BSD',
  'BlueOak-1.0.0',
  'CC0-1.0',
  'Unlicense',
  'Python-2.0',
]);
const accepted = (expr, extra) => {
  const clean = expr.replace(/[()]/g, '');
  if (clean.includes(' OR ')) return clean.split(' OR ').some((e) => accepted(e, extra));
  return clean.split(' AND ').every((l) => allowed.has(l.trim()) || extra.includes(l.trim()));
};

let failed = false;
for (const [scope, extra] of [
  ['--prod', []],
  ['--dev', ['MPL-2.0']],
]) {
  const output = execSync(`pnpm licenses list ${scope} --json`, { encoding: 'utf8' });
  const byLicense = JSON.parse(output);
  for (const [license, packages] of Object.entries(byLicense)) {
    if (accepted(license, extra)) continue;
    failed = true;
    console.error(`${scope} ${license} : ${packages.map((p) => p.name).join(', ')}`);
  }
  console.log(`${scope} : ${Object.keys(byLicense).join(', ')}`);
}
if (failed) process.exit(1);
