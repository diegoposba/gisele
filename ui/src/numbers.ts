// Nombres écrits à la main.
import { getLocale } from './paraglide/runtime.js';

/** Lit un nombre avec ou sans unité, à virgule ou à point. `null` : ce n'en est pas un. */
export function readNumber(text: string): number | null {
  let plain = text
    .replace(/\s/g, '')
    .replace('−', '-')
    .replace(/(°|%|px|k?m)$/i, '');
  // En anglais, la virgule sépare aussi les milliers.
  if (getLocale() === 'en' && /^[-+]?\d{1,3}(,\d{3})+(\.\d*)?$/.test(plain)) {
    plain = plain.replaceAll(',', '');
  }
  plain = plain.replace(',', '.');
  return /^[-+]?(\d+\.?\d*|\.\d+)$/.test(plain) ? Number(plain) : null;
}
