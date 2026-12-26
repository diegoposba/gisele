// Couches ouvertes. Rust les lit et les garde : ici, seulement de quoi les présenter.
import { invoke } from '@tauri-apps/api/core';
import { m } from './paraglide/messages.js';
import { getLocale } from './paraglide/runtime.js';

/** Mêmes champs que `LayerInfo`, dans src-tauri/src/layers.rs. */
export type Layer = {
  id: number;
  name: string;
  color: [number, number, number];
  kind: 'points' | 'lines' | 'polygons' | 'mixed';
  features: number;
};

export type LayerList = {
  /** De bas en haut, comme elles sont dessinées. */
  layers: Layer[];
  /** Fichiers en attente ou en cours de lecture. */
  loading: number;
};

export type LayerError = { file: string; code: string };

export function chooseLayers() {
  void invoke('choose_layers', { title: m.layers_add(), filter: m.layers_file_type() });
}

export function describeLayer({ kind, features }: Layer): string {
  const kinds = {
    points: m.layer_points,
    lines: m.layer_lines,
    polygons: m.layer_polygons,
    mixed: m.layer_mixed,
  };
  const count = features.toLocaleString(getLocale());
  return `${kinds[kind]()}, ${features === 1 ? m.layer_feature({ count }) : m.layer_features({ count })}`;
}

export function describeError({ file, code }: LayerError): string {
  const reasons: Record<string, (inputs: { file: string }) => string> = {
    file: m.error_layer_file,
    format: m.error_layer_format,
    content: m.error_layer_content,
    crs: m.error_layer_crs,
    empty: m.error_layer_empty,
    too_large: m.error_layer_too_large,
  };
  return (reasons[code] ?? m.error_layer_content)({ file });
}
