// Services d'images en ligne : connexions de l'utilisateur, et ce qui ne va pas avec ceux de la
// carte. Rust garde les clés dans le coffre du système, et ne les donne que si l'utilisateur demande à
// les voir.
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { m } from './paraglide/messages.js';

/** Mêmes champs que `Service`, dans src-tauri/src/services.rs. */
export type Service = {
  /** Ses clés en sont retirées : « {key} » à la place. */
  address: string;
  zooms: [number, number];
  side?: number;
  dense?: boolean;
  referer?: string;
  /** Nom d'utilisateur, avec un mot de passe. */
  user?: string;
  /** Source à citer sur la carte. */
  credit?: string;
};
export type Named = Service & { name: string };
/** `pinned` : toujours proposée parmi les fonds de carte. */
export type Connection = Named & { id: number; pinned: boolean };

/** Service dont on parle à Rust : photos du monde, fond de carte, connexion ou couche. */
export type Which = 'world' | 'basemap' | { connection: number } | { layer: number };

/** Clé d'une adresse en cours d'écriture : un texte nouveau, ou son rang dans le coffre. */
export type Held = string | number;

/** Mêmes champs que `Draft`, dans src-tauri/src/services.rs. */
export type Draft = {
  id: number | null;
  name: string;
  address: string;
  keys: Held[];
  zooms: [number | null, number | null];
  dense: boolean;
  referer: string | null;
  user: string | null;
  /** `null` : celui du coffre. */
  password: string | null;
  credit: string | null;
};

/** Ce qui tient la place d'une clé pour Rust, puis à l'écran. */
export const KEY = '{key}';
const MASK = '••••••••';
/** Zooms d'un service qui n'en dit rien. Même valeur dans src-tauri/src/services.rs. */
export const ZOOMS = [0, 22];

let troubles = $state.raw<{ base: string | null; layers: Record<number, string> }>({
  base: null,
  layers: {},
});

let connections = $state.raw<Connection[]>([]);

export const services = {
  /** Connexions de l'utilisateur. */
  get connections() {
    return connections;
  },
  /** Code de ce qui ne va pas avec le fond de carte. */
  get base() {
    return troubles.base;
  },
  trouble(layer: number): string | undefined {
    return troubles.layers[layer];
  },
};

/** À garder branché tant que l'application est ouverte. */
export function followServices() {
  void renew();
  const off = listen<typeof troubles>('services-trouble', (e) => (troubles = e.payload));
  return () => void off.then((stop) => stop());
}

/** Relit la liste des connexions, qui vient de changer. */
async function renew() {
  connections = await invoke('connections');
}

/** Adresse telle qu'elle se montre : ses clés y sont masquées. */
export type Shown = { text: string; held: Held[] };

/** `known` : ses clés sont dans le coffre. Sinon, leur place se voit, pour les y écrire. */
export function masked(address: string, known: boolean): Shown {
  if (!known) return { text: address, held: [] };
  const count = address.split(KEY).length - 1;
  return { text: address.replaceAll(KEY, MASK), held: Array.from({ length: count }, (_, i) => i) };
}

/** La même pour Rust. */
const unmasked = (text: string) => text.replace(/•+/g, KEY);

/** Ce qui précède chaque clé masquée : « token= » par exemple. */
const signs = (text: string) => Array.from(text.matchAll(/([^/?&•]*)•+/g), ([, sign]) => sign);

/** Masque les clés qui viennent d'être écrites dans une adresse. `before` : la même avant que
 *  l'utilisateur y touche. */
export async function hideKeys(text: string, before: Shown): Promise<Shown> {
  const known = signs(before.text);
  // Une clé déjà masquée se reconnaît à ce qui la précède. À défaut, il faut qu'elle soit seule.
  const left = signs(text).map(
    (sign) => before.held[known.length === 1 ? 0 : known.indexOf(sign)] as Held | undefined,
  );
  const [address, found] = await invoke<[string, (string | null)[]]>('hide_keys', {
    address: unmasked(text),
  });
  const keys = found.map((key) => key ?? left.shift());
  let rank = 0;
  return {
    text: address.replaceAll(KEY, () => (keys[rank++] === undefined ? KEY : MASK)),
    held: keys.filter((key) => key !== undefined),
  };
}

/** `test` : seulement si le service répond. Échoue avec un code : voir [`describeTrouble`]. */
export async function saveConnection(draft: Draft, test: boolean): Promise<Connection> {
  const written = { ...draft, address: unmasked(draft.address) };
  const saved = await invoke<Connection>('save_connection', { draft: written, test });
  await renew();
  return saved;
}

/** Clés et mot de passe d'une connexion, pour les montrer. */
export async function revealConnection(id: number): Promise<{ keys: string[]; password: string }> {
  const found = await invoke<[string[], string | null] | null>('reveal_connection', { id });
  return { keys: found?.[0] ?? [], password: found?.[1] ?? '' };
}

/** Adresse avec ses clés en clair. `stored` : celles du coffre. */
export function revealed({ text, held }: Shown, stored: string[]): string {
  let rank = 0;
  return text.replace(/•+/g, (mask) => {
    const key = held[rank++];
    return (typeof key === 'number' ? stored[key] : key) ?? mask;
  });
}

export async function removeConnection(id: number) {
  await invoke('remove_connection', { id });
  await renew();
}

/** Garde une connexion parmi les fonds de carte, ou l'en retire. */
export async function pinConnection(id: number, pinned: boolean) {
  await invoke('pin_connection', { id, pinned });
  await renew();
}

/** Nombre de connexions reprises d'un fichier XML. `null` : l'utilisateur a renoncé. */
export async function importConnections(): Promise<number | null> {
  const count = await invoke<number | null>('import_connections', {
    title: m.services_import_title(),
    filter: m.services_import_filter(),
  });
  await renew();
  return count;
}

/** Les photos du monde prennent leur nom dans la langue de l'interface. */
export function addImages(which: Which) {
  const name = which === 'world' ? m.basemap_world() : null;
  return invoke('add_images', { which, name });
}

export function showService(which: Which) {
  return invoke('show_service', { which });
}

/** D'après leur adresse. */
const previews: Record<string, Promise<ImageBitmap> | undefined> = {};

/** Une image du service, autour du centre de la carte. Elle sert ensuite sans être redemandée. */
export function preview(which: Which, address: string): Promise<ImageBitmap> {
  let image = previews[address];
  if (!image) {
    image = invoke<ArrayBuffer>('service_preview', { which }).then((bytes) =>
      createImageBitmap(new Blob([bytes])),
    );
    previews[address] = image;
    image.catch(() => (previews[address] = undefined));
  }
  return image;
}

/** Le même service, quel que soit le nom qu'on lui donne. */
export const isSame = (a: Service, b: Service) => a.address === b.address && a.user === b.user;

/** Nom du serveur, sans ce qui l'entoure. */
export function hostOf({ address }: Service): string {
  return /^https?:\/\/(?:[^/?]*@)?([^/?]+)/.exec(address)?.[1] ?? address;
}

/** Source à citer sur la carte. */
export const creditOf = ({ credit, name }: Named) => credit ?? name;

/** Quelques mots sur ce qui ne va pas, sous le nom d'une couche. */
export function describeTrouble(code: string): string {
  const reasons: Record<string, () => string> = {
    service_key: m.service_short_key,
    service_refused: m.service_short_refused,
    service_not_image: m.service_short_not_image,
  };
  return (reasons[code] ?? m.service_short_network)();
}

/** Ce qui empêche d'enregistrer une connexion ou d'en montrer l'aperçu. */
export function explainTrouble(code: unknown): string {
  const reasons: Record<string, () => string> = {
    // Ces accolades sont à écrire telles quelles dans l'adresse.
    service_address: () => m.service_error_address({ z: '{z}', x: '{x}', y: '{y}' }),
    service_key: () => m.service_error_key({ key: KEY }),
    service_password: m.service_error_password,
    service_vault: m.service_error_vault,
    service_refused: m.service_error_refused,
    service_not_image: m.service_error_not_image,
    service_nothing: m.service_error_nothing,
    service_file: m.service_error_file,
  };
  return (reasons[String(code)] ?? m.service_error_network)();
}

/** Le service peut marcher plus tard, ou ailleurs : on peut l'enregistrer quand même. */
export const isPassing = (code: unknown) =>
  ['service_network', 'service_nothing', 'service_not_image', 'service_refused'].includes(
    String(code),
  );
