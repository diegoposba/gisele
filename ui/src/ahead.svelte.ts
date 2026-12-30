// Ce qui vient d'être envoyé à Rust, ligne par ligne d'une légende : attendre sa réponse ferait
// reculer la couleur que l'on est en train de choisir.
import type { Layer } from './layers';
import { legendOf, setEntry, type Entry, type Line, type Look } from './legend';

export class Ahead {
  #entries = $state.raw<Record<string, Entry>>({});
  readonly #layer: () => Layer;
  readonly #look: Look;

  /** `look` : type de la légende. */
  constructor(layer: () => Layer, look: Look) {
    this.#layer = layer;
    this.#look = look;
    // Rust a changé autre chose : l'annulation, un autre champ, une autre palette.
    $effect(() => {
      const legend = legendOf(this.#layer(), look);
      // Une densité n'a pas de lignes.
      if (!legend || 'spreading' in legend) return;
      let fields: string;
      if ('axes' in legend) fields = JSON.stringify(legend.axes);
      else if ('grid' in legend) fields = JSON.stringify([legend.value, legend.statistic]);
      else fields = legend.field;
      void [this.#layer().edition, fields, legend.palette, legend.reversed];
      this.#entries = {};
    });
  }

  latest(line: Line): Line {
    const entry = this.#entries[String(line.rank)];
    return entry ? { ...line, entry } : line;
  }

  change({ rank, entry }: Line, part: Partial<Entry>) {
    const next = { ...entry, ...part };
    this.#entries = { ...this.#entries, [String(rank)]: next };
    setEntry(this.#layer().id, this.#look, rank, next);
  }
}
