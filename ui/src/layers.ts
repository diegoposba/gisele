// Couches ouvertes. Rust les lit et les garde : ici, seulement de quoi les présenter.
import { invoke } from '@tauri-apps/api/core';
import type { Categories, Sorting } from './categories';
import type { Bivariate, Crossing } from './bivariate';
import type { Choropleth, Grading } from './choropleth';
import type { Filter } from './filters';
import type { Heatmap, Weighing } from './heatmap';
import type { Gathered, Hexagons, Locating } from './hexagons';
import type { Join } from './joins';
import type { Labels } from './labels';
import type { Look } from './legend';
import { m } from './paraglide/messages.js';
import { getLocale } from './paraglide/runtime.js';
import type { Points } from './points';
import type { Size, Sizing } from './size';
import { describeTrouble, hostOf, services, type Service } from './services.svelte';
import type { LayerStyle } from './style';

/** Où en est la lecture de son fichier : introuvable (`missing`) ou illisible, elle garde sa place.
 *  `locked` : images d'un service dont la clé manque. */
export type LayerState = 'loading' | 'ready' | 'missing' | 'unreadable' | 'locked';

/** Service d'où viennent des données, dont Gisèle garde une copie. `zone` : une partie seulement. */
export type Remote = { zone: boolean; address: string; credit: string | null };

/** Mêmes champs que `LayerInfo`, dans src-tauri/src/layers.rs. */
export type Layer = {
  id: number;
  name: string;
  state: LayerState;
  /** D'où elle vient. `points` : colonnes qui la placent, si c'est un tableau mis sur la carte. */
  source: { file: string; folder: string; points: Points | null; remote: Remote | null };
  style: LayerStyle;
  /** `null` : un tableau, sans géométrie, ou des images. */
  kind: 'points' | 'lines' | 'polygons' | 'mixed' | null;
  /** Service dont elle montre les images. Elle n'a alors ni entités, ni table. */
  images: Service | null;
  features: number;
  visible: boolean;
  /** En pour cent. */
  opacity: number;
  /** Groupe dont elle fait partie. */
  group: number | null;
  /** Code EPSG de ses coordonnées. */
  crs: number;
  /** Augmente quand son fichier est relu, ou quand on annule : ce qui en est affiché est à refaire. */
  edition: number;
  /** Rien de la couche ne tient sur la carte, dans la projection en cours. */
  offMap: boolean;
  filters: Filter[];
  /** Requête, telle qu'elle est écrite. Une entité doit la passer, ainsi que tous les filtres. */
  query: string | null;
  /** Tableaux dont les colonnes s'ajoutent aux siennes. */
  joins: Join[];
  look: Look;
  /** Gardées même quand la couche est représentée autrement. */
  categories: Categories | null;
  /** `null` : Rust range encore les entités. */
  sorting: Sorting | null;
  choropleth: Choropleth | null;
  /** Répartition de ses valeurs. `null` : elle se calcule. */
  grading: Grading | null;
  bivariate: Bivariate | null;
  /** Répartition de ses deux nombres. `null` : elle se calcule. */
  crossing: Crossing | null;
  size: Size | null;
  /** Valeurs dont dépendent les tailles. `null` : elles se calculent. */
  sizing: Sizing | null;
  heatmap: Heatmap | null;
  /** Ce que compte chacune de ses entités. `null` : cela se calcule. */
  weighing: Weighing | null;
  /** Ses hexagones. */
  h3: Hexagons | null;
  /** Où compter chacune de ses entités. `null` : cela se cherche. */
  locating: Locating | null;
  /** Répartition des nombres de ses hexagones. `null` : elle se calcule. */
  gathered: Gathered | null;
  /** Gardées même quand elles sont cachées. */
  labels: Labels | null;
  /** Texte de ses étiquettes. `null` : il se lit. `found` est faux si le champ n'existe plus. */
  lettering: { found: boolean } | null;
  /** Sa légende est dépliée. */
  open: boolean;
  /** Entités que gardent ses filtres et sa requête. `turn` change à chaque nouveau choix. `null` : toutes. */
  kept: { turn: number; count: number } | null;
};

/** Mêmes champs que `LayerGroup`, dans src-tauri/src/groups.rs. Ses couches se suivent toujours. */
export type LayerGroup = { id: number; name: string; visible: boolean; open: boolean };

export type LayerList = {
  /** De bas en haut, comme elles sont dessinées. */
  layers: Layer[];
  /** Sans ordre : c'est celui de leurs couches qui compte. */
  groups: LayerGroup[];
  /** Fichiers à lire et couches à replacer, en attente ou en cours. */
  loading: number;
  /** Fichiers dont il faut demander le système de coordonnées. */
  unplaced: { id: number; file: string; tables?: undefined }[];
  /** Fichiers dont il faut demander quelles couches ouvrir. */
  choices: FileChoice[];
  /** Ce que l'on peut annuler ou rétablir. */
  history: { undo: boolean; redo: boolean };
};

/** Fichier à plusieurs couches. */
export type FileChoice = {
  id: number;
  file: string;
  tables: { name: string; kind: Layer['kind']; features: number }[];
};

/** Couche ou projet qui n'a pas pu être ouvert ou enregistré. */
export type FileError = { file: string; code: string };

export function chooseLayers() {
  void invoke('choose_layers', { title: m.layers_add(), filter: m.layers_file_type() });
}

export function undo() {
  void invoke('undo');
}

export function redo() {
  void invoke('redo');
}

/** Relit les fichiers de toutes les couches. */
export function refreshLayers() {
  void invoke('refresh_layers');
}

/** `ranks` : rangs des couches à ouvrir. Aucun : le fichier est abandonné. */
export function openTables(id: number, ranks: number[]) {
  void invoke('open_tables', { id, ranks });
}

// Couches et groupes ont des identifiants communs : renommer, montrer et retirer valent pour les deux.

export function renameLayer(id: number, name: string) {
  void invoke('rename_layer', { id, name });
}

export function showLayer(id: number, visible: boolean) {
  void invoke('set_layer_visible', { id, visible });
}

/** Des couches, ou un groupe avec les siennes. Annuler les ramène d'un coup. */
export function removeLayers(ids: number[]) {
  void invoke('remove_layers', { ids });
}

/** Renvoie l'identifiant de la copie, ou rien si la couche vient d'être retirée. */
export function duplicateLayer({ id, name }: Layer): Promise<number | null> {
  return invoke('duplicate_layer', { id, name: m.layer_copy_name({ name }) });
}

/** `opacity` : en pour cent. */
export function setLayerOpacity(id: number, opacity: number) {
  void invoke('set_layer_opacity', { id, opacity });
}

/** `to` : nombre de couches qui seront dessous. */
export function moveLayer(id: number, group: number | null, to: number) {
  void invoke('move_layer', { id, group, to });
}

/** `to` : nombre de couches qui seront dessous. */
export function moveGroup(id: number, to: number) {
  void invoke('move_group', { id, to });
}

export function joinGroup(id: number, group: number) {
  void invoke('join_group', { id, group });
}

/** Crée un groupe autour d'une couche. Renvoie son identifiant, sauf si elle vient d'être retirée. */
export function newGroup(id: number): Promise<number | null> {
  return invoke('new_group', { id, name: m.group_new() });
}

export function ungroup(id: number) {
  void invoke('ungroup', { id });
}

/** Vaut aussi pour la légende d'une couche. */
export function openGroup(id: number, open: boolean) {
  void invoke('open_group', { id, open });
}

/** « 55 % » en français, « 55% » en anglais. */
export function formatPercent(percent: number): string {
  const options = { style: 'percent', maximumFractionDigits: 0 } as const;
  return (percent / 100).toLocaleString(getLocale(), options);
}

export function formatSize(pixels: number): string {
  return `${pixels.toLocaleString(getLocale())} px`;
}

const KINDS = {
  points: m.layer_points,
  lines: m.layer_lines,
  polygons: m.layer_polygons,
  mixed: m.layer_mixed,
};

type Counted = (inputs: { count: string }) => string;

/** « 0 entité » en français, « 0 features » en anglais. */
export function counted(number: number, one: Counted, many: Counted): string {
  const single = new Intl.PluralRules(getLocale()).select(number) === 'one';
  return (single ? one : many)({ count: number.toLocaleString(getLocale()) });
}

/** Sans `kind`, le fichier ne dit pas de quelles géométries il s'agit. */
export function describeContent(kind: Layer['kind'], features: number): string {
  const total = formatFeatures(features);
  return kind ? `${KINDS[kind]()}, ${total}` : total;
}

/** « 151 entités », ou « 37 488 sur 690 890 » si des filtres en écartent. */
export function describeCount(layer: Layer): string {
  const { features, kept } = layer;
  if (kept) {
    const [count, all] = [kept.count, features].map((n) => n.toLocaleString(getLocale()));
    return m.layer_kept({ count, all });
  }
  return isTable(layer) ? counted(features, m.table_row, m.table_rows) : formatFeatures(features);
}

/** Tableaux reliés à une couche : le panneau les montre dans sa rangée. */
export function tablesOf({ joins }: Layer, layers: Layer[]): Layer[] {
  return joins.flatMap(({ table }) => layers.find(({ id }) => id === table) ?? []);
}

/** Ce tableau est relié à une des couches. */
export function isJoined({ id }: Layer, layers: Layer[]): boolean {
  return layers.some(({ joins }) => joins.some(({ table }) => table === id));
}

/** Un tableau n'a rien sur la carte : ni aspect, ni système de coordonnées. */
export function isTable({ kind, images }: Layer): boolean {
  return kind === null && !images;
}

/** On peut cadrer la carte dessus. */
export function isPlaced(layer: Layer): boolean {
  return layer.kind !== null && !layer.offMap;
}

/** Un filtre ou une requête choisit ses entités. */
export function isFiltered({ filters, query }: Layer): boolean {
  return filters.length > 0 || query !== null;
}

/** Son fichier est introuvable ou illisible. */
export function isLost({ state }: Layer): boolean {
  return state === 'missing' || state === 'unreadable';
}

export function describeState(state: Exclude<LayerState, 'ready'>): string {
  const states = {
    loading: m.layer_loading,
    missing: m.layer_missing,
    unreadable: m.layer_unreadable,
    locked: m.service_short_key,
  };
  return states[state]();
}

export function formatFeatures(count: number): string {
  return counted(count, m.layer_feature, m.layer_features);
}

export function describeLayer(layer: Layer): string {
  const { kind, images, visible, offMap, state } = layer;
  if (images) {
    const trouble = visible ? services.trouble(layer.id) : undefined;
    const hidden = visible ? '' : `${m.layer_hidden()}. `;
    if (state !== 'ready') return hidden + describeState(state);
    return trouble ? describeTrouble(trouble) : `${hidden}${m.layer_images()}, ${hostOf(images)}`;
  }
  if (kind === null) {
    return state === 'ready' ? `${m.table_kind()}, ${describeCount(layer)}` : describeState(state);
  }
  const hidden = visible ? '' : `${m.layer_hidden()}. `;
  if (isLost(layer) && layer.source.remote) return m.features_lost();
  if (state !== 'ready') return hidden + describeState(state);
  const off = visible && offMap ? `${m.layer_off_map()}. ` : '';
  return `${hidden}${off}${KINDS[kind]()}, ${describeCount(layer)}`;
}

/** Ce que dit [`describeLayer`] demande l'attention. */
export function isTroubled(layer: Layer): boolean {
  const trouble = layer.visible && services.trouble(layer.id);
  return isLost(layer) || layer.state === 'locked' || Boolean(trouble);
}

/** Un tableau relié tient sur une ligne : « 327 lignes » suffit. */
export function describeTable(table: Layer): string {
  return table.state === 'ready' ? describeCount(table) : describeState(table.state);
}

export function describeGroup({ visible }: LayerGroup, layers: number): string {
  const count = layers.toLocaleString(getLocale());
  const total = layers === 1 ? m.group_layer({ count }) : m.group_layers({ count });
  return visible ? total : `${m.group_hidden()}. ${total}`;
}

export function describeError({ file, code }: FileError): string {
  const reasons: Record<string, (inputs: { file: string }) => string> = {
    file: m.error_layer_file,
    format: m.error_layer_format,
    content: m.error_layer_content,
    empty: m.error_layer_empty,
    changed: m.error_layer_changed,
    no_rows: m.error_table_no_rows,
    encoding: m.error_table_encoding,
    filter_column: m.error_filter_column,
    category_column: m.error_category_column,
    query_lost: m.error_query_lost,
    label_column: m.error_label_column,
    font: m.error_font,
    join_column: m.error_join_column,
    coordinates: m.error_coordinates,
    too_large: m.error_layer_too_large,
    curves: m.error_layer_curves,
    service_network: m.error_service_network,
    service_refused: m.error_service_refused,
    service_data: m.error_service_data,
    service_partial: m.error_service_partial,
    service_empty: m.error_service_empty,
    copy_disk: m.error_copy_disk,
    project_file: m.error_project_file,
    project_content: m.error_project_content,
    project_newer: m.error_project_newer,
    project_save: m.error_project_save,
  };
  return (reasons[code] ?? m.error_layer_content)({ file });
}
