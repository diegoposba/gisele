// Lignes du panneau Couches, et ce que devient la liste quand on en déplace une.
import { moveGroup, moveLayer, type Layer, type LayerGroup, type LayerList } from './layers';

/** De haut en bas. Un groupe déplié s'ouvre par sa ligne et se ferme par une autre, très mince. */
export type Line =
  | { type: 'layer'; id: number; layer: Layer }
  | { type: 'group'; id: number; group: LayerGroup; layers: number }
  | { type: 'end'; id: number };

/** Lignes qui se déplacent ensemble. */
export type Block = { start: number; count: number };

export function linesOf({ layers, groups }: LayerList): Line[] {
  const lines: Line[] = [];
  let current: LayerGroup | undefined;
  const close = () => current?.open && lines.push({ type: 'end', id: current.id });
  // La couche du dessus en premier, comme on les voit sur la carte.
  for (const layer of layers.toReversed()) {
    if (layer.group !== (current?.id ?? null)) {
      close();
      current = groups.find(({ id }) => id === layer.group);
      const inside = layers.filter(({ group }) => group === layer.group).length;
      if (current) lines.push({ type: 'group', id: current.id, group: current, layers: inside });
    }
    if (!current || current.open) lines.push({ type: 'layer', id: layer.id, layer });
  }
  close();
  return lines;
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

/** Déplace un bloc, prévient Rust, et renvoie les lignes telles qu'elles seront. */
export function moveBlock(lines: Line[], blocks: Block[], from: number, to: number): Line[] {
  const order = [...blocks];
  order.splice(to, 0, ...order.splice(from, 1));
  const next = order.flatMap(({ start, count }) => lines.slice(start, start + count));
  const { start, count } = blocks[from];
  const moved = lines[start];
  const rank = next.indexOf(moved);
  // Rust compte les couches depuis le bas, celles d'un groupe replié comprises.
  const below = next.slice(rank + count).reduce((total, line) => {
    if (line.type === 'layer') return total + 1;
    return line.type === 'group' && !line.group.open ? total + line.layers : total;
  }, 0);
  if (moved.type === 'layer') moveLayer(moved.id, groupAt(next, rank)?.id ?? null, below);
  else moveGroup(moved.id, below);
  return next;
}
