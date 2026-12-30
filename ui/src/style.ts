// Aspect d'une couche. Rust le garde et le vérifie : ici, de quoi le régler.
import { invoke } from '@tauri-apps/api/core';
import type { Rgb } from './color';
import type { Layer } from './layers';
import { m } from './paraglide/messages.js';

/** Mêmes champs que `LayerStyle`, dans crates/gisele-core/src/style.rs. Tailles en pixels. */
export type LayerStyle = {
  /** Intérieur des polygones, lignes et points. */
  color: Rgb;
  /** Intérieur des polygones, en pour cent. */
  fillOpacity: number;
  /** Contour des polygones. */
  outline: Rgb;
  /** Le contour suit la couleur de la couche : Rust le calcule. */
  outlineMatched: boolean;
  outlineWidth: number;
  lineWidth: number;
  /** Diamètre d'un point, sans son contour. */
  pointSize: number;
  /** Contour des points. */
  ring: Rgb;
  ringWidth: number;
};

export type ColorKey = 'color' | 'outline' | 'ring';
type SizeKey = 'outlineWidth' | 'lineWidth' | 'pointSize' | 'ringWidth';

export type Field = { text: string } & (
  | { type: 'color'; key: ColorKey }
  | { type: 'opacity'; key: 'fillOpacity' }
  | { type: 'size'; key: SizeKey; min: number; max: number }
  /** Contour des lignes de la légende : une couleur chacune, ou la même pour toutes. */
  | { type: 'shared'; key: 'sameOutline' }
);

export type Section = { title: string; fields: Field[] };

/** Ce qui reste à régler quand la légende a ses couleurs. */
export function sharedSections(kind: Layer['kind']): Section[] {
  const shared: Field = { type: 'shared', key: 'sameOutline', text: m.category_same_outline() };
  const outline = m.style_outline();
  const sections = sectionsFor(kind).map(({ title, fields }) => ({
    title,
    fields: [
      ...(title === outline ? [shared] : []),
      ...fields.filter((field) => field.type !== 'color'),
    ],
  }));
  // Une couche qui mélange les géométries n'a pas de section pour ses contours.
  if (kind === 'mixed') sections.unshift({ title: outline, fields: [shared] });
  return sections.filter(({ fields }) => fields.length > 0);
}

/** Réglages utiles, selon ce que contient la couche. Mêmes bornes que dans Rust. */
export function sectionsFor(kind: Layer['kind']): Section[] {
  const color = (key: ColorKey, text = m.style_color()): Field => ({ type: 'color', key, text });
  const opacity: Field = { type: 'opacity', key: 'fillOpacity', text: m.layer_opacity() };
  const size = (key: SizeKey, text: string, min: number, max: number): Field => ({
    type: 'size',
    key,
    text,
    min,
    max,
  });
  const outlineWidth = size('outlineWidth', m.style_width(), 0, 10);
  const lineWidth = size('lineWidth', m.style_width(), 0.5, 20);
  const pointSize = size('pointSize', m.style_size(), 2, 40);
  const ringWidth = size('ringWidth', m.style_width(), 0, 5);
  switch (kind) {
    case 'polygons':
      return [
        { title: m.style_inside(), fields: [color('color'), opacity] },
        { title: m.style_outline(), fields: [color('outline'), outlineWidth] },
      ];
    case 'lines':
      return [{ title: m.style_line(), fields: [color('color'), lineWidth] }];
    case 'points':
      return [
        { title: m.style_point(), fields: [color('color'), pointSize] },
        { title: m.style_outline(), fields: [color('ring'), ringWidth] },
      ];
    case 'mixed':
      return [
        { title: m.style_layer(), fields: [color('color')] },
        {
          title: m.layer_polygons(),
          fields: [opacity, color('outline', m.style_outline()), outlineWidth],
        },
        { title: m.layer_lines(), fields: [lineWidth] },
        {
          title: m.layer_points(),
          fields: [pointSize, color('ring', m.style_outline()), ringWidth],
        },
      ];
    case null:
      return [];
  }
}

export function setLayerStyle(id: number, style: LayerStyle) {
  void invoke('set_layer_style', { id, style });
}
