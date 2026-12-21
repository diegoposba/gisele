// Paraglide remplace en silence une traduction absente : on compare donc les clés nous-mêmes.
import { readFileSync } from 'node:fs';

const keys = (locale) =>
  Object.keys(JSON.parse(readFileSync(`ui/messages/${locale}.json`, 'utf8'))).sort();
const fr = keys('fr');
const en = keys('en');
const missing = [
  ...fr.filter((k) => !en.includes(k)).map((k) => `en : ${k}`),
  ...en.filter((k) => !fr.includes(k)).map((k) => `fr : ${k}`),
];
if (missing.length) {
  console.error(`Traductions manquantes :\n${missing.join('\n')}`);
  process.exit(1);
}
console.log(`Traductions complètes (${fr.length - 1} textes).`);
