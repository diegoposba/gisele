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
  /** La même chose en un lieu fixe : seul le zoom la change. */
  scale: number;
  pendingTiles: number;
  networkError: boolean;
  basemap: BasemapId;
  /** Code EPSG de la projection de la carte. */
  crs: number;
  is3d: boolean;
};

/** Coordonnées dans le système de la carte : en mètres ou, pour le WGS 84, en degrés. */
export type CursorPlace = [number, number];
