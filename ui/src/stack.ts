// Lignes du panneau Couches, et ce que devient la liste quand on en déplace une.
import {
  isJoined,
  moveGroup,
  moveLayer,
  tablesOf,
  type Layer,
  type LayerGroup,
  type LayerList,
} from './layers';

/** De haut en bas. Un groupe déplié s'ouvre par sa ligne et se ferme par une autre, très mince. */
export type Line =
  | { type: 'layer'; id: number; layer: Layer; tables: Joined[] }
  | { type: 'group'; id: number; group: LayerGroup; layers: number }
  | { type: 'end'; id: number };

/** Tableau relié, dans la rangée de sa couche. `again` : une couche au-dessus le montre déjà. */
export type Joined = { table: Layer; again: boolean };

/** Lignes qui se déplacent ensemble. */
export type Block = { start: number; count: number };

export function linesOf({ layers, groups }: LayerList): Line[] {
  const lines: Line[] = [];
  const met = new Set<number>();
  let current: LayerGroup | undefined;
  const close = () => current?.open && lines.push({ type: 'end', id: current.id });
  // La couche du dessus en premier, comme on les voit sur la carte.
  for (const layer of layers.toReversed()) {
    // Un tableau relié n'a pas de ligne à lui, et n'est dans aucun groupe.
    if (isJoined(layer, layers)) continue;
    if (layer.group !== (current?.id ?? null)) {
      close();
      current = groups.find(({ id }) => id === layer.group);
      const inside = layers.filter(({ group }) => group === layer.group).length;
      if (current) lines.push({ type: 'group', id: current.id, group: current, layers: inside });
    }
    if (current && !current.open) continue;
    const tables = tablesOf(layer, layers).map((table) => ({ table, again: met.has(table.id) }));
    for (const { table } of tables) met.add(table.id);
    lines.push({ type: 'layer', id: layer.id, layer, tables });
  }
  close();
  return lines;
}

/** Couches que montre le panneau, tableaux reliés compris : pas celles d'un groupe replié. */
export function shownLayers(list: LayerList): Layer[] {
  const shown = linesOf(list).flatMap((line) =>
    line.type === 'layer' ? [line.layer, ...line.tables.map(({ table }) => table)] : [],
  );
  return [...new Set(shown)];
}

/** Groupe où se trouve une ligne, d'après celles qui l'entourent. */
export function groupAt(lines: Line[], rank: number): LayerGroup | null {
  for (const line of lines.slice(0, rank).reverse()) {
    if (line.type === 'end') return null;
    if (line.type === 'group') return line.group.open ? line.group : null;
  }
  return null;
}

/**
 * Découpage de la liste autour d'une ligne à déplacer. Une couche peut se glisser entre deux
 * lignes quelconques, donc entrer dans un groupe ; un groupe reste hors des autres.
 */
export function blocksFor(lines: Line[], rank: number): { blocks: Block[]; from: number } {
  const moved = lines[rank];
  const blocks: Block[] = [];
  for (let start = 0; start < lines.length;) {
    const { type, id } = lines[start];
    const end = lines.findIndex((line) => line.type === 'end' && line.id === id);
    const whole = moved.type === 'group' && type === 'group' && end >= 0;
    blocks.push({ start, count: whole ? end - start + 1 : 1 });
    start += blocks[blocks.length - 1].count;
  }
  return { blocks, from: blocks.findIndex(({ start }) => start === rank) };
}

/**
 * Déplace un bloc, prévient Rust, et renvoie les lignes telles qu'elles seront. `layers` : la liste
 * de Rust, de bas en haut.
 */
export function moveBlock(
  lines: Line[],
  layers: Layer[],
  blocks: Block[],
  from: number,
  to: number,
): Line[] {
  const order = [...blocks];
  order.splice(to, 0, ...order.splice(from, 1));
  const next = order.flatMap(({ start, count }) => lines.slice(start, start + count));
  const { start, count } = blocks[from];
  const moved = lines[start];
  const rank = next.indexOf(moved);
  // Rust compte toutes les couches qui seront dessous, même celles qui n'ont pas de ligne : un
  // tableau relié, ou l'intérieur d'un groupe replié. Il suffit de trouver la plus haute.
  const others = layers.filter(({ id, group }) => id !== moved.id && group !== moved.id);
  const under = next.slice(rank + count).find(({ type }) => type !== 'end');
  const below =
    1 + others.findLastIndex(({ id, group }) => id === under?.id || group === under?.id);
  if (moved.type === 'layer') moveLayer(moved.id, groupAt(next, rank)?.id ?? null, below);
  else moveGroup(moved.id, below);
  return next;
}
