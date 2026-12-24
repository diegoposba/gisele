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
  pitch: number;
  is3d: boolean;
};

export type LonLat = { lon: number; lat: number };
