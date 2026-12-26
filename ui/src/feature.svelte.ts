// Entité choisie d'un clic. Rust la cherche et la montre sur la carte ; ici, de quoi remplir sa
// fiche et la garder accrochée au lieu du clic.
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { flush } from './map';
import { m } from './paraglide/messages.js';
import { getLocale } from './paraglide/runtime.js';

/** Même forme que `Value`, dans crates/gisele-io/src/attributes.rs. */
export type Value = null | boolean | number | string | { size: number };
export type Field = { name: string; value: Value };

/** Mêmes champs que `Hit`, dans src-tauri/src/selection.rs. */
type Hit = { layer: number; feature: number };

/** Mêmes champs que `Picked`, au même endroit. */
type Picked = { place: [number, number]; hits: Hit[] };

type Chosen = Picked & {
  /** Rang de l'entité montrée, parmi celles du clic. */
  rank: number;
  fields: Field[];
  /** Pourquoi ses attributs manquent. */
  error: string | null;
};

let chosen = $state.raw<Chosen | null>(null);
/** Où se trouve le lieu du clic, en pixels. `null` : hors de vue, en 3D. */
let position = $state.raw<[number, number] | null>(null);
/** Une réponse qui arrive après un autre clic est ignorée. */
let turn = 0;

export const feature = {
  get chosen() {
    return chosen;
  },
  get position() {
    return position;
  },
};

/** Cherche ce qui se trouve sous un point de l'écran. */
export async function pickAt(x: number, y: number) {
  const mine = ++turn;
  flush();
  const picked = await invoke<Picked | null>('pick_features', { position: [x, y] });
  if (mine !== turn) return;
  if (picked?.hits.length) await show(picked, 0);
  else unselect();
}

/** Passe à une autre entité du même clic. */
export function step(by: number) {
  if (!chosen) return;
  const { place, hits, rank } = chosen;
  void show({ place, hits }, (rank + by + hits.length) % hits.length);
}

async function show({ place, hits }: Picked, rank: number) {
  const mine = ++turn;
  let fields: Field[] = [];
  let error: string | null = null;
  try {
    fields = await invoke<Field[]>('select_feature', { ...hits[rank], place });
  } catch (code) {
    error = String(code);
  }
  // La fiche s'ouvre déjà remplie : elle ne change pas de taille sous les yeux.
  if (mine === turn) chosen = { place, hits, rank, fields, error };
}

export function unselect() {
  turn += 1;
  chosen = null;
  void invoke('unselect_feature');
}

/** La carte dit où est le lieu du clic à chaque image, et quand l'entité n'est plus montrée. */
export function followAnchor(): () => void {
  const off = listen<{ position: [number, number] | null } | null>('anchor', ({ payload }) => {
    if (payload) position = payload.position;
    else chosen = null;
  });
  return () => void off.then((stop) => stop());
}

const NAME = /^(nom|name|libell?e|label|titre|title)(?![a-z])/i;

/** Nom de l'entité, si un de ses champs a l'air d'en être un. */
export function nameOf(fields: Field[]): string | null {
  const field = fields.find(({ name, value }) => NAME.test(name) && typeof value === 'string');
  return field ? String(field.value) : null;
}

/** Sans espace entre les milliers : une année ou un code n'en ont pas. */
export function formatValue(value: Exclude<Value, null>): string {
  if (typeof value === 'string') return value;
  if (typeof value === 'boolean') return value ? m.yes() : m.no();
  if (typeof value === 'number') {
    return getLocale() === 'fr' ? String(value).replace('.', ',') : String(value);
  }
  return m.feature_binary({ size: value.size.toLocaleString(getLocale()) });
}

/** « 1 sur 3 ». */
export function describeRank(rank: number, count: number): string {
  const [first, last] = [rank + 1, count].map((n) => n.toLocaleString(getLocale()));
  return m.feature_rank({ rank: first, count: last });
}

export function describeFailure(code: string): string {
  const reasons: Record<string, () => string> = {
    file: m.feature_error_file,
    changed: m.feature_error_changed,
  };
  return (reasons[code] ?? m.feature_error_content)();
}
