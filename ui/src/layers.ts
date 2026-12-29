// Couches ouvertes. Rust les lit et les garde : ici, seulement de quoi les présenter.
import { invoke } from '@tauri-apps/api/core';
import type { Filter } from './filters';
import { m } from './paraglide/messages.js';
import { getLocale } from './paraglide/runtime.js';
import type { LayerStyle } from './style';

/** Où en est la lecture de son fichier : introuvable (`missing`) ou illisible, elle garde sa place. */
export type LayerState = 'loading' | 'ready' | 'missing' | 'unreadable';

/** Mêmes champs que `LayerInfo`, dans src-tauri/src/layers.rs. */
export type Layer = {
  id: number;
  name: string;
  state: LayerState;
  /** D'où elle vient. */
  source: { file: string; folder: string };
  style: LayerStyle;
  /** Aspect à l'ouverture du fichier. */
  firstStyle: LayerStyle;
  kind: 'points' | 'lines' | 'polygons' | 'mixed';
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
  tables: { name: string; kind: Layer['kind'] | null; features: number }[];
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

/** Un groupe part avec ses couches. Les fichiers ne sont pas touchés : il suffit de les rouvrir. */
export function removeLayer(id: number) {
  void invoke('remove_layer', { id });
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

/** Sans `kind`, le fichier ne dit pas de quelles géométries il s'agit. `kept` : ce qui remplace le
    nombre d'entités, si des filtres en écartent. */
export function describeContent(
  kind: Layer['kind'] | null,
  features: number,
  kept: string | null = null,
): string {
  const kinds = {
    points: m.layer_points,
    lines: m.layer_lines,
    polygons: m.layer_polygons,
    mixed: m.layer_mixed,
  };
  const count = features.toLocaleString(getLocale());
  // « 0 entité » en français, « 0 features » en anglais.
  const single = new Intl.PluralRules(getLocale()).select(features) === 'one';
  const whole = single ? m.layer_feature({ count }) : m.layer_features({ count });
  const total = kept ?? whole;
  return kind ? `${kinds[kind]()}, ${total}` : total;
}

/** « 37 488 sur 690 890 entités ». */
export function describeKept(kept: number, features: number): string {
  const [count, all] = [kept, features].map((n) => n.toLocaleString(getLocale()));
  return m.layer_kept({ count, all });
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
  };
  return states[state]();
}

export function describeLayer(layer: Layer): string {
  const { kind, features, visible, offMap, state, kept } = layer;
  const hidden = visible ? '' : `${m.layer_hidden()}. `;
  if (state !== 'ready') return hidden + describeState(state);
  const off = visible && offMap ? `${m.layer_off_map()}. ` : '';
  const count = kept ? describeKept(kept.count, features) : null;
  return hidden + off + describeContent(kind, features, count);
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
    filter_column: m.error_filter_column,
    query_lost: m.error_query_lost,
    too_large: m.error_layer_too_large,
    curves: m.error_layer_curves,
    project_file: m.error_project_file,
    project_content: m.error_project_content,
    project_newer: m.error_project_newer,
    project_save: m.error_project_save,
  };
  return (reasons[code] ?? m.error_layer_content)({ file });
}
