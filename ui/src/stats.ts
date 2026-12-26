import type { BasemapId } from './basemaps';

/** Orientation de la carte, en degrés, envoyée par Rust à chaque image où elle change. */
export type Orientation = {
  /** Direction du haut de l'écran, depuis le nord. */
  bearing: number;
  /** Inclinaison, 0 vue du dessus. */
  pitch: number;
};

/** État de la carte, envoyé par Rust après chaque mouvement. */
export type RenderStats = Orientation & {
  adapter: string;
  backend: string;
  width: number;
  height: number;
  frameMs: number;
  frames: number;
  zoom: number;
  metersPerPixel: number;
  pendingTiles: number;
  networkError: boolean;
  basemap: BasemapId;
  /** Code EPSG de la projection de la carte. */
  crs: number;
  is3d: boolean;
};

/** Lieu sous le curseur, en degrés (WGS 84) et, si le système de la carte est en mètres, dans celui-ci. */
export type CursorPlace = { lon: number; lat: number; meters: [number, number] | null };
