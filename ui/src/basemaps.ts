// Fonds de carte proposés, dans l'ordre d'affichage. Un nouveau fond s'ajoute ici, avec sa vignette.
// « no-inline » : la page n'accepte que des fichiers, pas d'images intégrées au code (voir la CSP).
import osm from '../../design/source/carte.webp?no-inline';
import photos from '../../design/source/photos.jpg?no-inline';
import { m } from './paraglide/messages.js';
import type { Named } from './services.svelte';

/** Même liste que `Basemap`, dans src-tauri/src/map_view.rs. */
export type BasemapId = 'osm' | 'osm-original' | 'world' | 'none';
/** Fond de la carte : un de ceux qui sont proposés, ou un service choisi par l'utilisateur. */
export type Basemap = BasemapId | { service: Named };

export type Choice = {
  id: BasemapId;
  name: () => string;
  detail: () => string;
  /** Sans image : la couleur de la carte vide. */
  image: string | null;
  /** L'image est un extrait de carte, à cadrer. Sinon, elle tient en entier. */
  cropped?: boolean;
  /** Teintes adoucies, et assombries en thème sombre. */
  soft: boolean;
};

export const basemaps: Choice[] = [
  {
    id: 'osm',
    name: () => 'OpenStreetMap',
    detail: m.basemap_osm_detail,
    image: osm,
    cropped: true,
    soft: true,
  },
  {
    id: 'osm-original',
    name: () => 'OpenStreetMap',
    detail: m.basemap_original_detail,
    image: osm,
    cropped: true,
    soft: false,
  },
  {
    id: 'world',
    name: m.basemap_world,
    detail: m.basemap_world_detail,
    image: photos,
    soft: false,
  },
  { id: 'none', name: m.basemap_none, detail: m.basemap_none_detail, image: null, soft: true },
];
