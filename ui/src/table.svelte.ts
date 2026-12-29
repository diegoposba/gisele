// Table d'attributs : ce qui reste quand elle se ferme, ou quand la langue change.
import { COVERED_BOTTOM, PANEL_TOP, type Zone } from './map';
import type { Sort } from './rows.svelte';

const HEIGHT_KEY = 'gisele.table';
/** Bas de la table : au-dessus de la mention d'OpenStreetMap, comme les boutons de zoom. */
const BOTTOM = COVERED_BOTTOM + 16;
/** En dessous, il ne resterait que deux ou trois rangées. */
const LEAST_HEIGHT = 150;
const LEAST_WIDTH = 320;
/** Carte toujours laissée libre au-dessus. */
const LEAST_MAP = 100;

export const table = $state({
  open: false,
  /** En grand, au milieu de la fenêtre. */
  enlarged: false,
  /** Seulement les entités qui se voient sur la carte. */
  onlySeen: false,
  /** Colonne qui range chaque couche. Le projet ne la garde pas. */
  sorts: {} as Record<number, Sort | undefined>,
  /** Couches dont on a montré ou caché le champ de requête. */
  asking: {} as Record<number, boolean | undefined>,
  height: Number(localStorage.getItem(HEIGHT_KEY)) || Math.round(window.innerHeight * 0.34),
});

/** Clic sur un titre : croissant, puis décroissant, puis l'ordre du fichier. */
export function sortBy(layer: number, column: string) {
  const now = table.sorts[layer];
  const same = now?.column === column;
  table.sorts[layer] =
    same && now.descending ? undefined : { column, descending: same && !now.descending };
}

/** Hauteurs possibles dans la fenêtre. */
export function heightLimits(windowHeight: number): [number, number] {
  const most = windowHeight - BOTTOM - PANEL_TOP - LEAST_MAP;
  return [LEAST_HEIGHT, Math.max(most, LEAST_HEIGHT)];
}

export function resize(height: number, windowHeight: number) {
  const [least, most] = heightLimits(windowHeight);
  table.height = Math.round(Math.max(least, Math.min(height, most)));
  localStorage.setItem(HEIGHT_KEY, String(table.height));
}

/** Place de la table entre les panneaux. `left`, `right` : ce qu'ils prennent de chaque côté. */
export function tablePlace(
  left: number,
  right: number,
  windowWidth: number,
  windowHeight: number,
): Zone {
  const [least, most] = heightLimits(windowHeight);
  const height = Math.max(least, Math.min(table.height, most));
  const bottom = windowHeight - BOTTOM;
  // Fenêtre très étroite : la table passe devant les panneaux de droite.
  return [left, bottom - height, Math.max(windowWidth - right, left + LEAST_WIDTH), bottom];
}
