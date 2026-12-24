// Fonds de carte proposés, dans l'ordre d'affichage. Un nouveau fond s'ajoute ici, avec sa vignette.
// « no-inline » : la page n'accepte que des fichiers, pas d'images intégrées au code (voir la CSP).
import osm from '../../design/source/carte.webp?no-inline';
import { m } from './paraglide/messages.js';

export type BasemapId = 'osm' | 'none';
export type Basemap = {
  id: BasemapId;
  name: () => string;
  detail: () => string;
  /** Sans image : la couleur de la carte vide. */
  image: string | null;
};

export const basemaps: Basemap[] = [
  { id: 'osm', name: () => 'OpenStreetMap', detail: m.basemap_osm_detail, image: osm },
  { id: 'none', name: m.basemap_none, detail: m.basemap_none_detail, image: null },
];
