import type { BasemapId } from './basemaps';

/** État de la carte, envoyé par Rust après chaque mouvement. */
export type RenderStats = {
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
  /** Direction du haut de l'écran, en degrés depuis le nord. */
  bearing: number;
  pitch: number;
  is3d: boolean;
};

/** Lieu sous le curseur, en degrés (WGS 84) et, si le système de la carte est en mètres, dans celui-ci. */
export type CursorPlace = { lon: number; lat: number; meters: [number, number] | null };
