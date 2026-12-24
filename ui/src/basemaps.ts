// Fonds de carte proposés, dans l'ordre d'affichage. Un nouveau fond s'ajoute ici, avec sa vignette.
// « no-inline » : la page n'accepte que des fichiers, pas d'images intégrées au code (voir la CSP).
import osm from '../../design/source/carte.webp?no-inline';
import { m } from './paraglide/messages.js';

/** Même liste que `Basemap`, dans src-tauri/src/map_view.rs. */
export type BasemapId = 'osm' | 'osm-original' | 'none';
export type Basemap = {
  id: BasemapId;
  name: () => string;
  detail: () => string;
  /** Sans image : la couleur de la carte vide. */
  image: string | null;
  /** Teintes adoucies, et assombries en thème sombre. */
  soft: boolean;
};

export const basemaps: Basemap[] = [
  {
    id: 'osm',
    name: () => 'OpenStreetMap',
    detail: m.basemap_osm_detail,
    image: osm,
    soft: true,
  },
  {
    id: 'osm-original',
    name: () => 'OpenStreetMap',
    detail: m.basemap_original_detail,
    image: osm,
    soft: false,
  },
  { id: 'none', name: m.basemap_none, detail: m.basemap_none_detail, image: null, soft: true },
];
