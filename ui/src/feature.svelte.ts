// Entité choisie, d'un clic sur la carte ou dans la table. Rust la cherche et la montre sur la
// carte ; ici, de quoi remplir sa fiche et la garder accrochée au lieu du clic.
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { Cell } from './hexagons';
import { flush, freeArea } from './map';
import { m } from './paraglide/messages.js';
import { getLocale } from './paraglide/runtime.js';

/** Même forme que `Value`, dans crates/gisele-io/src/attributes.rs. */
export type Value = null | boolean | number | string | { size: number };
export type Field = { name: string; value: Value };

/** Mêmes champs que `Hit`, dans src-tauri/src/selection.rs. */
type Hit = {
  layer: number;
  feature: number;
  hexagon?: boolean;
  /** Réponse du service, si c'est une couche d'images. */
  info?: Field[];
};

/** Mêmes champs que `Picked`, au même endroit. */
type Picked = {
  place: [number, number];
  hits: Hit[];
  /** Couches d'images dont le service sait dire ce qu'il y a là. */
  images: number[];
};

type Chosen = {
  hits: Hit[];
  /** `null` : elle vient de la table, qui montre déjà ses attributs. */
  place: Picked['place'] | null;
  /** Rang de l'entité montrée, parmi celles du clic. */
  rank: number;
  fields: Field[];
  /** Ce que contient l'hexagone, si c'en est un. */
  cell: Cell | null;
  /** Pourquoi ses attributs manquent. */
  error: string | null;
  /** Un service n'a pas encore répondu, et il n'y a rien d'autre à montrer. */
  waiting?: boolean;
};

let chosen = $state.raw<Chosen | null>(null);
/** Où se trouve le lieu du clic, en pixels. `null` : hors de vue, en 3D. */
let position = $state.raw<[number, number] | null>(null);
/** Une réponse qui arrive après un autre clic est ignorée. */
let turn = 0;
/** Numéro du clic : un service peut répondre longtemps après, quand un autre a pris sa place. */
let click = 0;
/** Tout ce que l'on a trouvé sous le clic, services compris. */
let under: Hit[] = [];
/** Attente d'un service qui ne se montre pas encore, en millisecondes. */
const PATIENCE = 400;

export const feature = {
  get chosen() {
    return chosen;
  },
  /** L'entité elle-même, ou un hexagone, et sa couche. */
  get hit() {
    return chosen && chosen.hits[chosen.rank];
  },
  /** Rang de l'entité dans la table de cette couche. */
  rowIn(layer: number | undefined): number | null {
    const hit = this.hit;
    return hit && hit.layer === layer && !hit.hexagon && !hit.info ? hit.feature : null;
  },
  get position() {
    return position;
  },
};

/** Cherche ce qui se trouve sous un point de l'écran. */
export async function pickAt(x: number, y: number) {
  const mine = ++turn;
  const own = ++click;
  flush();
  const picked = await invoke<Picked | null>('pick_features', { position: [x, y] });
  if (mine !== turn) return;
  under = picked?.hits ?? [];
  if (picked?.images.length) void ask(picked, own);
  if (picked?.hits.length) await show(picked.place, 0);
  else clear();
}

/** Demande aux services de la carte ce qu'ils ont là. Leurs réponses suivent le reste. */
async function ask({ place, images }: Picked, own: number) {
  const late = setTimeout(() => {
    if (own === click && !chosen) void wait(place, images[0]);
  }, PATIENCE);
  let failure: unknown = null;
  await Promise.all(
    images.map(async (layer) => {
      let found: Field[][] = [];
      try {
        found = await invoke('ask_images', { layer, place });
      } catch (code) {
        failure = code;
      }
      if (own !== click || !found.length) return;
      under = [...under, ...found.map((info, feature) => ({ layer, feature, info }))];
      if (chosen && !chosen.waiting) chosen = { ...chosen, hits: under };
      else await show(place, 0);
    }),
  );
  clearTimeout(late);
  // Une attente qui s'est montrée ne finit pas sans rien dire.
  if (own === click && chosen?.waiting) {
    chosen = { ...chosen, waiting: false, error: failure ? String(failure) : 'nothing' };
  }
}

async function wait(place: Picked['place'], layer: number) {
  const mine = ++turn;
  await invoke('select_place', { layer, place });
  if (mine !== turn) return;
  const hits = [{ layer, feature: 0 }];
  chosen = { place, hits, rank: 0, fields: [], cell: null, error: null, waiting: true };
}

/** Passe à une autre entité du même clic. */
export function step(by: number) {
  if (!chosen?.place) return;
  const { place, hits, rank } = chosen;
  void show(place, (rank + by + hits.length) % hits.length);
}

async function show(place: Picked['place'], rank: number) {
  const mine = ++turn;
  let fields: Field[] = [];
  let cell: Cell | null = null;
  let error: string | null = null;
  try {
    const { layer, feature, hexagon, info } = under[rank];
    const wanted = { layer, feature, place };
    if (info) {
      await invoke('select_place', { layer, place });
      fields = info;
    } else if (hexagon) cell = await invoke<Cell>('select_hexagon', wanted);
    else fields = await invoke<Field[]>('select_feature', wanted);
  } catch (code) {
    error = String(code);
  }
  // La fiche s'ouvre déjà remplie : elle ne change pas de taille sous les yeux.
  if (mine === turn) chosen = { place, hits: under, rank, fields, cell, error };
}

/** Des couches ont reçu ou perdu des colonnes : la fiche ouverte se remplit à nouveau. */
export function reread(layers: number[]) {
  const hit = feature.hit;
  if (chosen?.place && hit && !hit.info && layers.includes(hit.layer)) {
    void show(chosen.place, chosen.rank);
  }
}

/** Entité de la table que la carte doit encore montrer. */
let waiting: { hit: Hit; zoom: boolean } | null = null;
let showing = false;

/** Choisit une entité dans la table. La carte glisse jusqu'à elle si elle ne se voit pas.
    `zoom` : la cadrer dans tous les cas. */
export async function chooseRow(hit: Hit, zoom: boolean) {
  turn += 1;
  click += 1;
  chosen = { place: null, hits: [hit], rank: 0, fields: [], cell: null, error: null };
  waiting = { hit, zoom };
  // Une demande à la fois, sinon une flèche gardée enfoncée les ferait arriver dans le désordre.
  if (showing) return;
  showing = true;
  while (waiting) {
    const next: { hit: Hit; zoom: boolean } = waiting;
    waiting = null;
    flush();
    // Une couche retirée entre-temps : la table se ferme d'elle-même.
    const { hit, zoom } = next;
    await invoke('select_row', { ...hit, area: freeArea(), zoom }).catch(() => {});
  }
  showing = false;
  if (!chosen) unselect();
}

export function unselect() {
  click += 1;
  clear();
}

function clear() {
  turn += 1;
  chosen = null;
  waiting = null;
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

export const NAME = /^(nom|name|libell?e|label|titre|title)(?![a-z])/i;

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
    nothing: m.feature_nothing,
    service_network: m.service_short_network,
    service_key: m.service_short_key,
  };
  return (reasons[code] ?? m.feature_error_content)();
}
