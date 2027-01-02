// Services en ligne, d'images ou de données : connexions de l'utilisateur, et ce qui ne va pas avec ceux de la
// carte. Rust garde les clés dans le coffre du système, et ne les donne que si l'utilisateur demande à
// les voir.
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { m } from './paraglide/messages.js';
import { fold } from './query';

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
  /** Style de ses images, et tous ceux du service. */
  style?: string;
  styles?: Style[];
  /** Adresse du service dont cette couche fait partie. */
  server?: string;
  /** Ce que couvrent ses images, si le service le dit. */
  region?: [number, number, number, number];
};
export type Named = Service & { name: string };
/** `pinned` : toujours proposée parmi les fonds de carte ; `pins` : celles de ses couches qui le
 *  sont, si c'est un service entier. */
export type Connection = Named & { id: number; pinned: boolean; pins: Pin[] };
/** Couche d'un service, et son nom pour lui. */
export type Pin = Named & { layer: string };

/** `legend` : adresse de l'image de sa légende, s'il en a une. */
export type Style = { id: string; title: string | null; legend?: string };

/** Couche proposée par un service. Mêmes champs que `Glimpse`, dans src-tauri/src/services.rs. */
export type Offer = {
  id: string;
  title: string;
  about: string | null;
  /** Groupes dont elle fait partie. */
  group: string | null;
  keywords: string[];
  /** Le premier est celui du service. */
  styles: Style[];
  /** Code de ce qui empêche de la montrer. */
  trouble: string | null;
};

/** Service dont on parle à Rust : fond de carte, connexion, couche d'un service, épinglée ou non, ou
 *  couche de la carte. */
export type Which =
  | 'basemap'
  | { connection: number }
  | { offer: { connection: number; layer: string; style: string | null } }
  | { pin: { connection: number; layer: string } }
  | { layer: number };

/** Données d'une couche d'un service. `zone` : seulement celles que montre la carte. */
export type Features = { connection: number; layer: string; zone: boolean };

/** Ce que l'on regarde d'un service : ses images, ou ses données. */
export type Side = 'images' | 'data';

/** Données en train d'arriver. Mêmes champs que `Progress`, dans src-tauri/src/downloads.rs. */
export type Download = { id: number; name: string; done: number; total: number | null };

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
let downloads = $state.raw<Download[]>([]);

export const services = {
  /** Connexions de l'utilisateur. */
  get connections() {
    return connections;
  },
  get downloads() {
    return downloads;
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
  const off = [
    listen<typeof troubles>('services-trouble', (e) => (troubles = e.payload)),
    listen<Download[]>('downloads', (e) => (downloads = e.payload)),
  ];
  return () => off.forEach((one) => void one.then((stop) => stop()));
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

/** Vrai si cette connexion mène à un service entier, avec ses couches, et non à des images. */
export const isServer = ({ address }: Service) => !/\{[zq]\}/.test(address);

/** Ce que l'on regardait de chaque service, tant que l'application est ouverte. */
const sides: Record<number, Side | undefined> = {};

export const sideOf = ({ id, address }: Connection): Side =>
  sides[id] ?? (/[?&]service=wfs/i.test(address) ? 'data' : 'images');

export function keepSide({ id }: Connection, side: Side) {
  sides[id] = side;
}

/** Couches d'un service, par ordre alphabétique s'il ne les a pas groupées. Il peut mettre longtemps à répondre la première
 *  fois ; ensuite, sa liste est gardée. `again` : la lui redemander. */
export async function readLayers(id: number, side: Side, again: boolean): Promise<Offer[]> {
  const offers = await invoke<Offer[]>('service_layers', { id, side, again });
  if (offers.some(({ group }) => group)) return offers;
  const order = new Intl.Collator(undefined, { numeric: true });
  return offers.sort((a, b) => order.compare(a.title, b.title));
}

/** Garde une couche d'un service parmi les fonds de carte, ou l'en retire. */
export async function pinLayer(id: number, layer: string, style: string | null, pinned: boolean) {
  await invoke('pin_layer', { id, layer, style, pinned });
  await renew();
}

/** Ce que l'on cherche dans une couche, du plus important au moins important. */
const places = new WeakMap<Offer, string[]>();
function placesOf(offer: Offer): string[] {
  let own = places.get(offer);
  if (!own) {
    const title = fold(offer.title);
    const named = `${title} ${fold(offer.id)} ${fold([offer.group, ...offer.keywords].join(' '))}`;
    own = [title, named, `${named} ${fold(offer.about ?? '')}`];
    places.set(offer, own);
  }
  return own;
}

/** Couches qui contiennent tous les mots cherchés : dans leur titre d'abord, puis ailleurs. */
export function searchOffers(offers: Offer[], query: string): Offer[] {
  const words = fold(query).split(/\s+/).filter(Boolean);
  if (!words.length) return offers;
  const rank = (offer: Offer) =>
    placesOf(offer).findIndex((text) => words.every((word) => text.includes(word)));
  const ranked = offers.map((offer) => ({ offer, rank: rank(offer) }));
  return [0, 1, 2].flatMap((wanted) =>
    ranked.filter(({ rank }) => rank === wanted).map(({ offer }) => offer),
  );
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

export function addImages(which: Which) {
  return invoke('add_images', { which });
}

/** `null` : le service ne sait pas le dire. */
export function countFeatures(features: Features) {
  return invoke<number | null>('count_features', features);
}

/** Télécharge des données, puis les ajoute à la carte. */
export function addFeatures(features: Features) {
  return invoke('add_features', features);
}

export function stopDownload(id: number) {
  void invoke('stop_download', { id });
}

/** Redemande à leur service les données d'une couche. `zone` : celles que montre la carte, au lieu
 *  des mêmes. */
export function renewFeatures(id: number, zone: boolean) {
  void invoke('renew_features', { id, zone });
}

export function showService(which: Which) {
  return invoke('show_service', { which });
}

/** D'après leur adresse. */
const previews: Record<string, Promise<ImageBitmap> | undefined> = {};

/** Ce qui distingue les images d'une couche, dont son style. */
export const imagesOf = ({ address, style, user }: Service) => [address, style, user].join(' ');

/** Une image que donne Rust. Elle sert ensuite sans être redemandée : `which` et `address` doivent
 *  toujours désigner la même. */
function picture(command: string, which: Which, address: string): Promise<ImageBitmap> {
  const key = `${command} ${address}`;
  let image = previews[key];
  if (!image) {
    image = invoke<ArrayBuffer>(command, { which }).then((bytes) =>
      createImageBitmap(new Blob([bytes])),
    );
    previews[key] = image;
    image.catch(() => (previews[key] = undefined));
  }
  return image;
}

/** Une image du service, autour du centre de la carte. */
export const preview = (which: Which, address: string) =>
  picture('service_preview', which, address);

/** Image de la légende d'une couche. */
export const legendImage = (which: Which, address: string) =>
  picture('service_legend', which, address);

/** Adresse de la légende d'une couche, dans son style. */
export const legendOf = ({ styles, style }: Service) =>
  styles?.find(({ id }) => id === style)?.legend;

/** Montre une couche d'images dans un autre style de son service. */
export function setImagesStyle(id: number, style: string) {
  void invoke('set_images_style', { id, style });
}

/** Le même service, quel que soit le nom qu'on lui donne. */
export const isSame = (a: Service, b: Service) =>
  a.address === b.address && a.user === b.user && a.style === b.style;

/** Nom du serveur, sans ce qui l'entoure. */
export function hostOf({ address }: Pick<Service, 'address'>): string {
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
    service_list: () => m.service_error_list({ z: '{z}', x: '{x}', y: '{y}' }),
    service_format: m.service_error_format,
    service_grid: m.service_error_grid,
    service_json: m.service_error_json,
    service_data: m.service_error_data,
    service_no_data: m.service_error_no_data,
    service_no_images: m.service_error_no_images,
  };
  return (reasons[String(code)] ?? m.service_error_network)();
}

/** Le service peut marcher plus tard, ou ailleurs : on peut l'enregistrer quand même. */
export const isPassing = (code: unknown) =>
  ['service_network', 'service_nothing', 'service_not_image', 'service_refused'].includes(
    String(code),
  );
