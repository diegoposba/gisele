// Lignes d'une longue légende. Les premières viennent avec la couche ; les autres se demandent à
// Rust, et se relisent quand les catégories changent.
import { lineOf, readCategories } from './categories';
import type { Layer } from './layers';
import type { Line } from './legend';

/** Lignes lues d'un coup. Il y en a deux fois plus à chaque suite. */
const PAGE = 200;

export class CategoryLines {
  /** Ce que les lignes doivent contenir. */
  search = $state('');
  /** Toutes les lignes sont demandées, et non les premières seulement. */
  whole = $state(false);
  #wanted = $state(PAGE);
  #read = $state.raw<{ field: string; search: string; lines: Line[]; total: number } | null>(null);
  readonly #layer: () => Layer;

  constructor(layer: () => Layer) {
    this.#layer = layer;
    $effect(() => {
      const categories = this.#layer().categories;
      const { id } = this.#layer();
      const [field, turn, wanted] = [categories?.field, categories?.turn, this.#wanted];
      const search = this.search.trim();
      if (field === undefined || turn === undefined || !(this.whole || search)) return;
      let stale = false;
      const read = async () => {
        const page = await readCategories(id, search, wanted).catch(() => null);
        if (stale || !page) return;
        this.#read = { field, search, lines: page.rows.map(lineOf), total: page.total };
      };
      // Le temps d'écrire un mot.
      const delay = setTimeout(read, search && search !== this.#read?.search ? 120 : 0);
      return () => {
        stale = true;
        clearTimeout(delay);
      };
    });
  }

  get #first() {
    return this.#layer().categories?.first ?? [];
  }

  /** Vrai si `lines` répond à une recherche, et non à la légende entière. */
  get searching() {
    return this.search.trim() !== '';
  }

  /** Une lecture en attente laisse voir la précédente. */
  get #current() {
    const read = this.#read;
    const same = read?.field === this.#layer().categories?.field;
    return same && (this.searching || (this.whole && !read?.search)) ? read : null;
  }

  get lines(): Line[] {
    return this.#current?.lines ?? this.#first.map(lineOf);
  }

  /** Nombre de lignes, dont celles qui ne sont pas lues. */
  get total(): number {
    return this.#current?.total ?? this.#layer().categories?.count ?? 0;
  }

  /** Demande la suite, s'il y en a une. */
  more() {
    if (this.lines.length < this.total) this.#wanted = Math.max(this.lines.length * 2, PAGE);
  }

  /** Ne montre plus que les premières. */
  fold() {
    this.whole = false;
    this.#wanted = PAGE;
    this.#read = null;
  }
}
