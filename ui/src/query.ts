// Requête en cours d'écriture : ses couleurs, et ce qui peut venir ensuite. Rust seul la lit pour
// de bon (crates/gisele-io/src/query.rs) : ici, il suffit de comprendre où en est la personne.
import { invoke } from '@tauri-apps/api/core';
import { formatValue, type Value } from './feature.svelte';
import type { ColumnSummary } from './filters';
import { m } from './paraglide/messages.js';
import { getLocale } from './paraglide/runtime.js';
import type { Column } from './rows.svelte';

/** Mêmes champs que `QueryError`, dans crates/gisele-io/src/query.rs. */
export type QueryError = { code: string; word: string; start: number; end: number };

/** Requêtes écrites mais pas encore appliquées, couche par couche. */
export const drafts = new Map<number, string>();

/** Échoue avec une `QueryError`, ou un code si le fichier ne se lit pas : rien ne change alors. */
export function setQuery(id: number, query: string | null): Promise<void> {
  return invoke('set_query', { id, query });
}

export function describeQueryError({ code, word }: QueryError): string {
  const reasons: Record<string, () => string> = {
    // Déjà entre guillemets, ce n'est pas un texte que l'on a voulu écrire.
    unknown_column: () =>
      /^["“”«]/.test(word)
        ? m.query_error_column({ word: inside(word) })
        : `${m.query_error_column({ word })} ${m.query_error_quotes()}`,
    unknown_function: () => m.query_error_function({ word }),
    unclosed_text: m.query_error_text,
    unclosed_group: m.query_error_group,
    incomplete: () => m.query_error_incomplete({ word }),
    condition: m.query_error_condition,
    english: m.query_error_english,
    comma: m.query_error_comma,
    list: m.query_error_list,
    ambiguous: () => m.query_error_ambiguous({ word: inside(word) }),
    too_long: m.query_error_long,
  };
  return (reasons[code] ?? (() => m.query_error_unexpected({ word })))();
}

/** Dans l'ordre de `LEXEMES`. */
const KINDS = ['text', 'quoted', 'number', 'word', 'sign'] as const;

type Lexeme = {
  kind: (typeof KINDS)[number];
  text: string;
  start: number;
  end: number;
};

/** Le même découpage qu'en Rust. Un texte sans guillemet de fin va jusqu'au bout. */
const LEXEMES = new RegExp(
  [
    /('(?:''|\\[^]|[^'\\])*'?|[‘’][^’]*’?)/,
    /("(?:""|[^"])*"?|[“”][^”]*”?|«[^»]*»?)/,
    /((?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?(?![\p{L}\p{N}_]))/u,
    /([\p{L}\p{N}_]+)/u,
    /(<>|!=|<=|>=|==|\|\||\/\/|\S)/,
  ]
    .map(({ source }) => source)
    .join('|'),
  'giu',
);
const CLOSED = /^(?:'(?:''|\\[^]|[^'\\])*'|[‘’][^’]*’|"(?:""|[^"])*"|[“”][^”]*”|«[^»]*»)$/u;

const COMMANDS = new Set(
  ['and', 'or', 'not', 'in', 'like', 'ilike', 'between', 'is'].concat('null', 'true', 'false'),
);
const COMPARISONS = new Set(['=', '==', '<>', '!=', '≠', '<', '<=', '≤', '>', '>=', '≥']);

function split(text: string): Lexeme[] {
  return [...text.matchAll(LEXEMES)].map((match) => {
    const [found, ...groups] = match;
    const kind = KINDS[groups.findIndex((part) => part !== undefined)];
    return { kind, text: found, start: match.index, end: match.index + found.length };
  });
}

/** Ce qu'il y a entre des guillemets, fermés ou non. */
function inside(text: string): string {
  const inner = text.slice(1, CLOSED.test(text) ? -1 : undefined);
  if (text.startsWith('«')) return inner.trim();
  return inner.replaceAll(text[0] + text[0], text[0]);
}

function isCommand({ kind, text }: Lexeme): boolean {
  return kind === 'word' && COMMANDS.has(text.toLowerCase());
}

/** Colonne qui porte ce nom, à des majuscules près s'il n'y en a qu'une. */
function named(name: string, columns: Column[]): Column | undefined {
  const lower = name.toLowerCase();
  const close = columns.filter((column) => column.name.toLowerCase() === lower);
  return (
    close.find((column) => column.name === name) ?? (close.length === 1 ? close[0] : undefined)
  );
}

function columnOf(lexeme: Lexeme, columns: Column[]): Column | undefined {
  if (lexeme.kind === 'quoted') return named(inside(lexeme.text), columns);
  if (lexeme.kind === 'word' && !isCommand(lexeme)) return named(lexeme.text, columns);
  return undefined;
}

/** Morceau de texte d'une seule couleur. */
export type Piece = {
  text: string;
  start: number;
  kind?: 'column' | 'value' | 'command';
};

function color(lexeme: Lexeme, columns: Column[]): Piece['kind'] {
  if (columnOf(lexeme, columns)) return 'column';
  if (/^(true|false)$/i.test(lexeme.text)) return 'value';
  if (isCommand(lexeme)) return 'command';
  return ['word', 'sign'].includes(lexeme.kind) ? undefined : 'value';
}

/** Découpe tout le texte, espaces compris, avec la couleur de chaque morceau. */
export function paint(text: string, columns: Column[]): Piece[] {
  const pieces: Piece[] = [];
  let end = 0;
  const space = (start: number) => {
    if (start > end) pieces.push({ text: text.slice(end, start), start: end });
  };
  for (const lexeme of split(text)) {
    space(lexeme.start);
    pieces.push({ text: lexeme.text, start: lexeme.start, kind: color(lexeme, columns) });
    end = lexeme.end;
  }
  space(text.length);
  return pieces;
}

/** Ce que l'on écrit à l'endroit du curseur. */
export type Spot = {
  expects: 'column' | 'operator' | 'open' | 'value' | 'model' | 'list' | 'bound' | 'join';
  /** Colonne de la condition en cours. */
  column?: Column;
  /** Ce qui est déjà écrit, sans guillemets, et la place que prendrait une proposition. */
  typed: string;
  start: number;
  end: number;
  /** Guillemet qui ouvre ce texte. */
  quote: string;
  /** Un mot est commencé, et ce n'est pas un nombre qui se suffit à lui-même. */
  begun: boolean;
  /** Une parenthèse attend d'être refermée, et c'est celle d'une liste de valeurs. */
  grouped: boolean;
  listed: boolean;
};

export function locate(text: string, caret: number, columns: Column[]): Spot {
  const lexemes = split(text);
  /** Mot sous le curseur. Un texte refermé juste avant est fini. */
  const current = lexemes.find(
    ({ kind, start, end, text }) =>
      kind !== 'sign' && start < caret && (end > caret || (end === caret && !CLOSED.test(text))),
  );
  let expects: Spot['expects'] = 'column';
  let column: Column | undefined;
  let [compared, between] = [false, false];
  /** Début d'une commande en plusieurs mots, ou d'un nom à espaces écrit sans guillemets. */
  let phrase: number | null = null;
  const groups: { list: boolean }[] = [];

  /** Une valeur ou une colonne vient d'être écrite. */
  const written = () => {
    phrase = null;
    if (!compared) return 'operator';
    if (between) return 'bound';
    return groups.at(-1)?.list ? 'list' : 'join';
  };
  const isLoose = (lexeme: Lexeme) =>
    ['column', 'value', 'model'].includes(expects) &&
    !column?.numeric &&
    lexeme.kind === 'word' &&
    !isCommand(lexeme) &&
    !columnOf(lexeme, columns);

  for (const lexeme of lexemes) {
    if (lexeme === current || lexeme.start >= caret) break;
    const word = lexeme.text.toLowerCase();
    if (phrase !== null && expects !== 'operator') {
      if (!isCommand(lexeme) && !'(),'.includes(word) && !COMPARISONS.has(word)) continue;
      expects = written();
    }
    if (isLoose(lexeme)) {
      phrase = lexeme.start;
    } else if (word === 'and' && between) {
      [between, expects] = [false, 'value'];
    } else if (word === 'and' || word === 'or') {
      [column, compared, between, expects] = [undefined, false, false, 'column'];
    } else if (word === 'not' || word === 'is') {
      if (expects === 'operator') phrase ??= lexeme.start;
      compared ||= word === 'is';
    } else if (word === 'in' || word === 'like' || word === 'ilike' || word === 'between') {
      [phrase, compared, between] = [null, true, word === 'between'];
      expects = word === 'in' ? 'open' : between ? 'value' : 'model';
    } else if (word === '(') {
      groups.push({ list: expects === 'open' });
      expects = compared ? 'value' : 'column';
    } else if (word === ')') {
      groups.pop();
      expects = written();
    } else if (word === ',' || COMPARISONS.has(word)) {
      [compared, expects] = [true, 'value'];
    } else if (lexeme.kind === 'sign') {
      expects = 'column';
    } else {
      if (!compared) column = columnOf(lexeme, columns) ?? column;
      expects = written();
    }
  }

  const isText = current && ['text', 'quoted'].includes(current.kind);
  const quote = isText && phrase === null ? current.text[0] : '';
  const start = phrase ?? current?.start ?? caret;
  const raw = text.slice(start, caret);
  const typed = quote ? inside(raw) : raw.replace(/\s+/g, ' ').trim();
  return {
    expects,
    column,
    typed,
    start,
    // Un texte resté ouvert va jusqu'au bout : la suite n'en fait sans doute pas partie.
    end: isText && !CLOSED.test(current.text) ? caret : (current?.end ?? caret),
    quote,
    begun: current ? current.kind !== 'number' || expects === 'model' : phrase !== null,
    grouped: groups.length > 0,
    listed: groups.at(-1)?.list ?? false,
  };
}

export type Proposal = {
  text: string;
  kind: 'column' | 'value' | 'command';
  detail?: string;
  /** Ce qui s'écrit, et le recul du curseur ensuite. */
  insert: string;
  back?: number;
};

/** Sans majuscules ni accents, pour chercher. */
function fold(text: string): string {
  return text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
}

/** Ce qui commence par le texte cherché, puis ce qui le contient. */
function search<T>(list: T[], typed: string, name: (item: T) => string): T[] {
  const wanted = fold(typed.trim());
  if (!wanted) return list;
  const places = list.map((item) => ({ item, place: fold(name(item)).indexOf(wanted) }));
  return [
    ...places.filter(({ place }) => place === 0),
    ...places.filter(({ place }) => place > 0),
  ].map(({ item }) => item);
}

function command(text: string, detail: string, insert = `${text} `): Proposal {
  return { text, detail, insert, kind: 'command' };
}

function commands(list: Proposal[], typed: string): Proposal[] {
  // « nu » trouve « is null », mais « n » ne trouve pas « in ».
  const wanted = ` ${typed.trim().toLowerCase()}`;
  return list.filter(({ text }) => ` ${text}`.includes(wanted));
}

function operators(numeric: boolean): Proposal[] {
  const order = [
    command('<', m.query_less()),
    command('<=', m.query_less_equal()),
    command('>', m.query_more()),
    command('>=', m.query_more_equal()),
    command('between', m.query_between()),
  ];
  return [
    command('=', m.query_equal()),
    command('<>', m.query_different()),
    ...(numeric ? order : []),
    command('in', m.query_in(), 'in ('),
    command('not in', m.query_not_in(), 'not in ('),
    command('like', m.query_like()),
    command('not like', m.query_not_like()),
    command('is null', m.query_null()),
    command('is not null', m.query_not_null()),
    ...(numeric ? [] : order),
  ];
}

/** Noms en minuscules, entre guillemets s'il le faut. Deux noms trop proches restent tels quels. */
function columnNames(columns: Column[], typed: string): Proposal[] {
  return search(columns, typed, ({ name }) => name).map(({ name }) => {
    const lower = name.toLowerCase();
    const alone = columns.filter((column) => column.name.toLowerCase() === lower).length === 1;
    const text = alone ? lower : name;
    const simple = /^[\p{L}_][\p{L}\p{N}_]*$/u.test(text);
    const bare = simple && !COMMANDS.has(lower) && lower !== 'case';
    return {
      text,
      kind: 'column',
      insert: `${bare ? text : `"${text.replaceAll('"', '""')}"`} `,
    };
  });
}

/** Texte entre guillemets : ceux qui sont déjà ouverts, s'ils ne le confondent pas avec un nom. */
function quoted(value: string, quote: string, columns: Column[]): string {
  if (quote === '"' && !value.includes('"') && !named(value, columns)) return `"${value}"`;
  return `'${value.replaceAll('\\', '\\\\').replaceAll("'", "''")}'`;
}

function written(value: Exclude<Value, null>, quote: string, columns: Column[]): string | null {
  if (typeof value === 'object') return null;
  return typeof value === 'string' ? quoted(value, quote, columns) : String(value);
}

/** `summary` : ce que contient la colonne, si une valeur est attendue. */
export function propose(spot: Spot, columns: Column[], summary?: ColumnSummary | null): Proposal[] {
  const { expects, typed, quote, begun, grouped } = spot;
  if (expects !== 'value' && expects !== 'column' && quote && expects !== 'model') return [];
  const close = command(')', m.query_close(), ') ');
  if (expects === 'operator') return commands(operators(!!spot.column?.numeric), typed);
  if (expects === 'open') return commands([command('(', m.query_open(), '(')], typed);
  if (expects === 'bound') return commands([command('and', m.query_bound())], typed);
  if (expects === 'list') return commands([command(',', m.query_next(), ', '), close], typed);
  if (expects === 'join') {
    const all = [command('and', m.query_and()), command('or', m.query_or())];
    return commands(grouped ? [...all, close] : all, typed);
  }
  if (expects === 'model') {
    if (/[%_\\]/.test(typed)) return [];
    const model = (before: string, after: string, detail: string, back: number): Proposal => ({
      text: `${before}${typed || '…'}${after}`,
      kind: 'value',
      detail,
      insert: `${quoted(before + typed + after, quote, columns)}${typed ? ' ' : ''}`,
      back: typed ? 0 : back,
    });
    return [
      model('%', '%', m.query_contains(), 2),
      model('', '%', m.query_starts(), 2),
      model('%', '', m.query_ends(), 1),
    ];
  }
  if (expects === 'column') {
    const not = begun && !quote ? [command('not', m.query_not())] : [];
    return [...columnNames(columns, typed), ...commands(not, typed)];
  }
  // Un oui ou un non s'écrit `true` ou `false` : on le trouve aussi comme la table le montre.
  const shown = (value: Value) =>
    typeof value === 'boolean' ? `${value} ${formatValue(value)}` : String(value);
  const values = search(summary?.values ?? [], typed, ({ value }) => shown(value));
  return [
    ...values.flatMap(({ value, count }): Proposal[] => {
      const text = value === null ? null : written(value, quote, columns);
      if (text === null) return [];
      return [
        {
          text: String(value),
          kind: 'value',
          detail: [
            ...(typeof value === 'boolean' ? [formatValue(value)] : []),
            count.toLocaleString(getLocale()),
          ].join(', '),
          insert: spot.listed ? text : `${text} `,
        },
      ];
    }),
    ...(begun ? columnNames(columns, typed) : []),
  ];
}
