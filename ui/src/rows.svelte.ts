// Rangées de la table d'attributs. Rust lit le fichier : ici, on ne garde que les rangées proches
// de celles qui se voient, même pour une couche de plusieurs centaines de milliers d'entités.
import { invoke } from '@tauri-apps/api/core';
import { SvelteMap } from 'svelte/reactivity';
import { formatValue, type Value } from './feature.svelte';
import type { Layer } from './layers';
import { visibleZones } from './map';

/** Mêmes champs que `Column`, dans crates/gisele-io/src/attributes.rs. */
export type Column = { name: string; numeric: boolean };

/** Mêmes champs que `Row`, dans src-tauri/src/table.rs. `feature` : rang dans la couche. */
export type Row = { feature: number; values: Value[] };

/** Mêmes champs que `Sort` et `Survey`, au même endroit. */
export type Sort = { column: string; descending: boolean };
type Survey = { turn: number | null; count: number };

/** Rangées lues à la fois, et nombre de paquets gardés. */
const BLOCK = 100;
const KEPT = 40;
/** Marges d'une cellule, et largeurs possibles d'une colonne, en pixels. */
export const PADDING = 22;
/** En plus, à droite des nombres : leur titre laisse là une place au bouton du filtre. */
export const GUTTER = 18;
/** Place prise dans un titre par le bouton du filtre et la flèche du tri. */
const TOOLS = 36;
export const NARROWEST = 52;
export const WIDEST = 900;

let canvas: CanvasRenderingContext2D | null = null;

/** Largeur d'un texte de la table, en pixels. Un 1 compte comme un 0, bien plus large : d'autres
    nombres et d'autres dates tiendront aussi. */
export function textWidth(text: string, kind: 'head' | 'text' | 'mono'): number {
  canvas ??= document.createElement('canvas').getContext('2d');
  if (!canvas) return text.length * 8;
  const style = getComputedStyle(document.documentElement);
  const [weight, size, family] = {
    head: [600, 13, '--police-texte'] as const,
    text: [400, 13, '--police-texte'] as const,
    mono: [400, 12.1, '--police-mono'] as const,
  }[kind];
  canvas.font = `${weight} ${size}px ${style.getPropertyValue(family)}`;
  return canvas.measureText(text.replace(/\d/g, '0')).width;
}

export class Rows {
  readonly layer: number;
  /** Relevé de ses rangées. `null` : toute la couche, dans l'ordre du fichier. */
  readonly turn: number | null;
  readonly count: number;
  /** Change quand les rangées sont rangées ou filtrées autrement. */
  readonly order: string;
  columns = $state.raw<Column[]>([]);
  /** Pourquoi les rangées manquent. */
  error = $state<string | null>(null);
  #blocks = new SvelteMap<number, Row[]>();
  #wanted: number[] = [];
  #reading = false;

  constructor(layer: number, { turn, count }: Survey, order: string) {
    this.layer = layer;
    this.turn = turn;
    this.count = count;
    this.order = order;
  }

  /** `undefined` : elle n'est pas encore lue. */
  at(position: number): Row | undefined {
    return this.#blocks.get(Math.floor(position / BLOCK))?.[position % BLOCK];
  }

  /** Rang d'une entité dans la couche, d'après sa place dans la table. */
  featureAt(position: number): number | undefined {
    if (position < 0 || position >= this.count) return undefined;
    return this.turn === null ? position : this.at(position)?.feature;
  }

  /** Place d'une entité dans la table, si elle y est. */
  async find(feature: number): Promise<number | null> {
    if (this.turn === null) return feature;
    return invoke('table_position', { turn: this.turn, feature });
  }

  /** Largeur qui montre en entier le nom et les premières valeurs d'une colonne. */
  fit(rank: number): number {
    const { name, numeric } = this.columns[rank];
    let longest = '';
    for (const { values } of this.#blocks.values().next().value ?? []) {
      const value = values[rank] ?? null;
      const text = value === null ? '' : formatValue(value);
      if (text.length > longest.length) longest = text;
    }
    const head = textWidth(name, 'head') + TOOLS;
    const wanted = Math.max(
      head,
      numeric ? textWidth(longest, 'mono') + GUTTER : textWidth(longest, 'text'),
    );
    // Un autre texte aussi long peut avoir des lettres un peu plus larges.
    return Math.round(Math.max(NARROWEST, Math.min(wanted * 1.04 + PADDING, WIDEST)));
  }

  /** Lit les rangées de `first` à `last`. Une demande remplace la précédente. */
  async need(first: number, last: number) {
    const start = Math.floor(Math.max(first, 0) / BLOCK);
    const end = Math.floor(Math.max(Math.min(last, this.count - 1), 0) / BLOCK);
    this.#wanted = Array.from({ length: Math.max(end - start, 0) + 1 }, (_, i) => start + i);
    // Une seule lecture à la fois : elle passe d'elle-même aux dernières rangées demandées.
    if (this.#reading) return;
    this.#reading = true;
    await this.#read();
    this.#reading = false;
  }

  async #read() {
    for (;;) {
      const block = this.#wanted.find((wanted) => !this.#blocks.has(wanted));
      if (block === undefined || this.error) return;
      try {
        const { columns, rows } = await invoke<{ columns: Column[]; rows: Row[] }>('table_rows', {
          layer: this.layer,
          turn: this.turn,
          start: block * BLOCK,
          count: BLOCK,
        });
        if (!this.columns.length) this.columns = columns;
        this.#blocks.set(block, rows);
      } catch (code) {
        // Un relevé remplacé par un autre : la table va changer.
        if (code !== 'outdated') this.error = String(code);
        return;
      }
      for (const old of this.#blocks.keys()) {
        if (this.#blocks.size <= KEPT) break;
        if (!this.#wanted.includes(old)) this.#blocks.delete(old);
      }
    }
  }
}

/** Relève les rangées de la table d'une couche. `seen` : seulement ce qui se voit sur la carte. */
export async function surveyRows(
  { id, kept }: Layer,
  seen: boolean,
  sort: Sort | undefined,
): Promise<Rows> {
  const zones = seen ? visibleZones() : null;
  const order = JSON.stringify([kept?.turn, sort]);
  try {
    const survey = await invoke<Survey>('survey_features', { layer: id, zones, sort });
    return new Rows(id, survey, order);
  } catch (code) {
    const rows = new Rows(id, { turn: null, count: 0 }, order);
    rows.error = String(code);
    return rows;
  }
}
