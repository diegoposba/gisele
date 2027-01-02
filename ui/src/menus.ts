// Contenu des menus et de la barre de raccourcis, choisi par Diego (docs/DECISIONS.md, D015).
// Une fonction qui n'existe pas encore est grisée : on voit déjà où elle sera.
import type { Rgb } from './color';
import { clearFilters } from './filters';
import { keyName, REDO_KEY, REFRESH_KEY } from './keys';
import {
  chooseLayers,
  isFiltered,
  isJoined,
  isLost,
  isPlaced,
  isTable,
  joinGroup,
  moveLayer,
  redo,
  refreshLayers,
  removeLayers,
  showLayer,
  tablesOf,
  undo,
  ungroup,
  type Layer,
  type LayerGroup,
  type LayerList,
} from './layers';
import { show3d, showLayers, zoomCenter } from './map';
import { m } from './paraglide/messages.js';
import { getLocale } from './paraglide/runtime.js';
import {
  locateFile,
  newProject,
  openProject,
  openRecent,
  project,
  saveProject,
} from './project.svelte';
import { renewFeatures, showService, type Named } from './services.svelte';

export type Item = {
  text: string;
  /** Raccourci du clavier. */
  keys?: string;
  icon?: string;
  /** Couleur d'une couche, montrée devant son nom. */
  color?: Rgb;
  /** Couleurs d'une palette, montrées devant son nom. */
  bands?: Rgb[];
  /** Les mêmes, en grille : une palette pour deux nombres. */
  grid?: { colors: Rgb[]; columns: number };
  /** Aspect de son texte, pour montrer un style de police. */
  css?: string;
  /** Absent : l'entrée est grisée. */
  run?: () => void;
  /** Remplace la liste par ces choix, au lieu d'agir. */
  choices?: Group[];
  /** L'entrée est un état, coché ou non. */
  checked?: boolean;
  /** Fonction pas encore écrite. */
  soon?: boolean;
};

export type Group = { title?: string; items: Item[] };
export type MenuContent = { id: string; title: string; groups: Group[] };
/** Emplacement de la barre : une action, ou un choix d'actions. */
export type Shortcut = Item & { icon: string; groups?: Group[] };

/** Ce dont dépendent les menus. */
export type Context = {
  layers: Layer[];
  groups: LayerGroup[];
  history: LayerList['history'];
  /** Des fichiers sont en train d'être lus. */
  loading: boolean;
  selected: Layer | undefined;
  /** Toutes les couches sélectionnées, dont celle-ci. */
  chosen: Layer[];
  is3d: boolean;
  layersOpen: boolean;
  styleOpen: boolean;
  tableOpen: boolean;
  preferencesOpen: boolean;
  shortcutsPinned: boolean;
  toggleLayers: () => void;
  toggleStyle: () => void;
  toggleTable: () => void;
  togglePreferences: () => void;
  togglePin: () => void;
  duplicate: (layer: Layer) => void;
  rename: (id: number) => void;
  /** Crée un groupe autour d'une couche, et demande son nom. */
  wrap: (layer: Layer) => void;
  openStyle: (layer: Layer) => void;
  openTable: (layer: Layer) => void;
  /** Flux. `locked` : pour saisir la clé de celui-ci. */
  openServices: (locked?: Named) => void;
  chooseMapCrs: () => void;
  chooseLayerCrs: (layer: Layer) => void;
  /** Réglages d'un tableau CSV. */
  chooseCsv: (layer: Layer) => void;
  /** Colonnes qui placent un tableau sur la carte. */
  choosePoints: (layer: Layer) => void;
  /** Champs qui relient un tableau à une couche. */
  chooseJoin: (layer: Layer, table: Layer) => void;
};

function later(text: string, icon?: string) {
  return { text, icon, soon: true };
}

/** Action sur la couche sélectionnée, grisée s'il n'y en a pas. */
function onLayer(layer: Layer | undefined, run: (layer: Layer) => void) {
  return layer && (() => run(layer));
}

/** Derniers projets. Aucun : l'entrée du menu est grisée. */
function recents(): Group[] | undefined {
  const all = project.recents;
  const items = all.map(({ name, folder, path }) => {
    // Deux projets du même nom : leur dossier les distingue.
    const twin = all.some((other) => other.path !== path && other.name === name);
    const text = twin ? `${name} (${folder.split(/[\\/]/).at(-1)})` : name;
    return { text, run: () => openRecent(path) };
  });
  return items.length ? [{ items }] : undefined;
}

export function mainMenus(context: Context): MenuContent[] {
  const { layers, selected, is3d } = context;
  return [
    {
      id: 'project',
      title: m.menu_project(),
      groups: [
        // Page d'accueil avec les projets, souhait de Diego.
        { items: [later(m.project_home())] },
        {
          items: [
            { text: m.project_new(), keys: keyName('N'), run: newProject },
            { text: m.project_open(), keys: keyName('O'), run: openProject },
            { text: m.project_recent(), choices: recents() },
          ],
        },
        {
          items: [
            { text: m.project_save(), keys: keyName('S'), run: () => void saveProject() },
            {
              text: m.project_save_as(),
              keys: keyName('S', true),
              run: () => void saveProject(true),
            },
          ],
        },
      ],
    },
    {
      id: 'view',
      title: m.menu_view(),
      groups: [
        {
          items: [
            { text: m.zoom_in(), run: () => zoomCenter(1) },
            { text: m.zoom_out(), run: () => zoomCenter(-1) },
          ],
        },
        {
          items: [
            {
              text: m.view_all_layers(),
              run: layers.some(isPlaced) ? () => showLayers(layers.map(({ id }) => id)) : undefined,
            },
            {
              text: m.view_selected_layer(),
              run: onLayer(selected && isPlaced(selected) ? selected : undefined, ({ id }) =>
                showLayers([id]),
              ),
            },
          ],
        },
        { items: [{ text: is3d ? m.view_to_2d() : m.view_to_3d(), run: () => show3d(!is3d) }] },
        { items: [{ text: m.map_crs_menu(), run: context.chooseMapCrs }] },
      ],
    },
    {
      id: 'layer',
      title: m.menu_layer(),
      groups: [
        {
          items: [
            { text: m.layer_import(), run: chooseLayers },
            { text: m.services_menu(), run: () => context.openServices() },
            later(m.layer_export()),
          ],
        },
        { items: [{ text: m.layer_duplicate_one(), run: onLayer(selected, context.duplicate) }] },
        {
          items: [
            {
              text: m.layer_crs_menu(),
              run: onLayer(
                selected?.state === 'ready' && selected.kind ? selected : undefined,
                context.chooseLayerCrs,
              ),
            },
          ],
        },
      ],
    },
    {
      id: 'panels',
      title: m.menu_panels(),
      groups: [
        {
          items: [
            { text: m.layers_title(), checked: context.layersOpen, run: context.toggleLayers },
            { text: m.layer_style(), checked: context.styleOpen, run: context.toggleStyle },
            { text: m.tool_table(), checked: context.tableOpen, run: context.toggleTable },
            later(m.toolbox_title()),
            {
              text: m.shortcuts_pin(),
              checked: context.shortcutsPinned,
              run: context.togglePin,
            },
            {
              text: m.preferences_title(),
              checked: context.preferencesOpen,
              run: context.togglePreferences,
            },
          ],
        },
      ],
    },
  ];
}

function visibility({ id, visible }: Layer | LayerGroup): Item {
  return {
    text: visible ? m.layer_hide() : m.layer_show(),
    run: () => showLayer(id, !visible),
  };
}

/** Mettre une couche dans un groupe : un choix, sauf s'il n'y a encore aucun autre groupe. */
function grouping(layer: Layer, { layers, groups, wrap }: Context): Item[] {
  const others = groups.filter(({ id }) => id !== layer.group);
  const join = {
    items: others.map(({ id, name }) => ({ text: name, run: () => joinGroup(layer.id, id) })),
  };
  const create = { items: [{ text: m.group_new(), run: () => wrap(layer) }] };
  const rank = layers.indexOf(layer);
  const leave = { text: m.layer_leave_group(), run: () => moveLayer(layer.id, null, rank) };
  return [
    others.length
      ? { text: m.layer_group(), choices: [join, create] }
      : { text: m.layer_group_new(), run: () => wrap(layer) },
    ...(layer.group === null ? [] : [leave]),
  ];
}

/** Menu du clic droit sur un groupe. */
export function groupMenu(group: LayerGroup, { layers, rename }: Context): Group[] {
  const inside = layers.filter((layer) => layer.group === group.id);
  const placed = inside.some(isPlaced);
  return [
    {
      items: [
        {
          text: m.group_zoom(),
          run: placed ? () => showLayers(inside.map(({ id }) => id)) : undefined,
        },
        visibility(group),
      ],
    },
    {
      items: [
        { text: m.layer_rename(), run: () => rename(group.id) },
        { text: m.group_ungroup(), run: () => ungroup(group.id) },
      ],
    },
    { items: [{ text: m.group_remove(), run: () => removeLayers([group.id]) }] },
  ];
}

/** Choix d'une couche, dans l'ordre du panneau Couches et sous le nom de leur groupe. Un tableau
    relié suit sa couche. */
export function layerChoices(
  layers: Layer[],
  groups: LayerGroup[],
  isCurrent: (layer: Layer) => boolean,
  choose: (layer: Layer) => void,
): Group[] {
  const choices: Group[] = [];
  const met = new Set<number>();
  let current: number | null | undefined;
  for (const top of layers.toReversed()) {
    if (isJoined(top, layers)) continue;
    if (top.group !== current) {
      choices.push({ title: groups.find(({ id }) => id === top.group)?.name, items: [] });
      current = top.group;
    }
    for (const layer of [top, ...tablesOf(top, layers)]) {
      // Des images n'ont ni table, ni champs.
      if (layer.images || met.has(layer.id)) continue;
      met.add(layer.id);
      choices[choices.length - 1].items.push({
        text: layer.name,
        color: isTable(layer) ? undefined : layer.style.color,
        checked: isCurrent(layer),
        run: () => choose(layer),
      });
    }
  }
  return choices;
}

/** Relier un tableau à une couche, depuis l'un ou l'autre. Ceux qui le sont déjà sont cochés. */
function joining(layer: Layer, { layers, groups, chooseJoin }: Context): Item {
  const flat = isTable(layer);
  const pair = (other: Layer) => (flat ? ([other, layer] as const) : ([layer, other] as const));
  const suits = (other: Layer) => !other.images && isTable(other) !== flat;
  const partners = layers.filter((other) => other.state === 'ready' && suits(other));
  const areJoined = (other: Layer) => {
    const [to, from] = pair(other);
    return to.joins.some(({ table }) => table === from.id);
  };
  const choices = layerChoices(partners, groups, areJoined, (other) => chooseJoin(...pair(other)));
  return {
    text: flat ? m.join_layer() : m.join_table(),
    choices: layer.state === 'ready' && choices.length ? choices : undefined,
  };
}

/** Retirer une couche et, si elle fait partie d'une sélection, toute la sélection. */
function removal(layer: Layer, { chosen }: Context): Item[] {
  const one = { text: m.layer_remove(), run: () => removeLayers([layer.id]) };
  if (chosen.length < 2 || !chosen.includes(layer)) return [one];
  const count = chosen.length.toLocaleString(getLocale());
  const all = () => removeLayers(chosen.map(({ id }) => id));
  return [one, { text: m.layers_remove({ count }), run: all }];
}

/** Menu du clic droit sur une couche. */
export function layerMenu(layer: Layer, context: Context): Group[] {
  const { duplicate, rename, openStyle, openTable, chooseLayerCrs } = context;
  const { id, source, state } = layer;
  const locate = { text: m.layer_locate(), run: () => locateFile(id, source.file) };
  const ready = state === 'ready';
  const table = [
    { text: m.layer_table(), run: () => openTable(layer) },
    ...(isFiltered(layer) ? [{ text: m.filters_clear(), run: () => clearFilters(layer.id) }] : []),
  ];
  const settings = {
    text: m.csv_menu(),
    run: ready ? () => context.chooseCsv(layer) : undefined,
  };
  // Des colonnes disparues du fichier rendent la couche illisible : il faut pouvoir en changer.
  const points = {
    text: layer.source.points ? m.points_menu() : m.points_place(),
    run: ready || state === 'unreadable' ? () => context.choosePoints(layer) : undefined,
  };
  const renewal = [
    { text: m.features_renew(), run: () => renewFeatures(id, false) },
    { text: m.features_renew_zone(), run: () => renewFeatures(id, true) },
  ];
  const about: Group[] = layer.images
    ? [
        {
          items: [
            ...(state === 'locked'
              ? [
                  {
                    text: m.layer_unlock(),
                    run: () => context.openServices({ ...layer.images!, name: layer.name }),
                  },
                ]
              : []),
            ...(layer.images.region ? [{ text: m.layer_zoom(), run: () => showLayers([id]) }] : []),
            visibility(layer),
            { text: m.services_as_basemap(), run: () => void showService({ layer: id }) },
          ],
        },
      ]
    : isTable(layer)
      ? [
          {
            // Ces réglages sont ceux d'un fichier CSV.
            items: source.remote
              ? [...table, joining(layer, context)]
              : [...table, points, joining(layer, context), settings],
          },
        ]
      : [
          {
            items: [
              {
                text: m.layer_zoom(),
                run: layer.offMap ? undefined : () => showLayers([layer.id]),
              },
              visibility(layer),
            ],
          },
          {
            items: [
              { text: m.layer_style(), run: () => openStyle(layer) },
              ...table,
              joining(layer, context),
              { text: m.layer_crs(), run: ready ? () => chooseLayerCrs(layer) : undefined },
            ],
          },
          ...(layer.source.points ? [{ items: [points, settings] }] : []),
        ];
  return [
    ...(isLost(layer) && !source.remote ? [{ items: [locate] }] : []),
    ...about,
    ...(source.remote ? [{ items: renewal }] : []),
    {
      items: [
        { text: m.layer_rename(), run: () => rename(layer.id) },
        { text: m.layer_duplicate(), run: () => duplicate(layer) },
        later(m.layer_export_this()),
      ],
    },
    // Un tableau relié suit sa couche.
    ...(isJoined(layer, context.layers) ? [] : [{ items: grouping(layer, context) }]),
    { items: removal(layer, context) },
  ];
}

/** Les 11 emplacements de la barre, dans l'ordre. */
export function shortcuts(context: Context): Shortcut[] {
  const { layers, history, loading, tableOpen, toggleTable } = context;
  const choice = (text: string, icon: string, items: Item[]): Shortcut => ({
    text,
    icon,
    groups: [{ items }],
  });
  return [
    { text: m.project_save(), icon: 'projet-enregistrer', run: () => void saveProject() },
    choice(m.menu_layer(), 'couches', [
      { text: m.layers_add(), icon: 'couche-ajouter', run: chooseLayers },
      { text: m.services_open(), icon: 'flux', run: () => context.openServices() },
    ]),
    // Seul outil de souris pour l'instant : il est toujours actif.
    { text: m.tool_navigate(), icon: 'main', checked: true, run: () => {} },
    choice(m.tool_select(), 'selectionner', [
      later(m.select_features(), 'selectionner'),
      later(m.select_invert(), 'selection-inverser'),
      later(m.select_by_location(), 'selection-localisation'),
      later(m.select_none(), 'selection-vider'),
    ]),
    { ...later(m.toolbox_title()), icon: 'toolbox' },
    choice(m.tool_table(), 'table', [
      { text: m.tool_table(), icon: 'table', checked: tableOpen, run: toggleTable },
      later(m.table_selected(), 'table-selection'),
    ]),
    choice(m.tool_draw(), 'dessin', [
      later(m.draw_pin(), 'dessin-pin'),
      later(m.draw_line(), 'dessin-ligne'),
      later(m.draw_route(), 'dessin-route'),
      later(m.draw_polygon(), 'dessin-polygone'),
      later(m.draw_square(), 'dessin-carre'),
      later(m.draw_circle(), 'dessin-cercle'),
      later(m.draw_text(), 'dessin-texte'),
    ]),
    choice(m.tool_dashboards(), 'dashboards', [
      later(m.dashboard_statistics(), 'dashboard-statistiques'),
      later(m.dashboard_bars(), 'dashboard-barres'),
      later(m.dashboard_histogram(), 'dashboard-histogramme'),
      later(m.dashboard_lines(), 'dashboard-courbe'),
    ]),
    {
      text: m.undo(),
      keys: keyName('Z'),
      icon: 'annuler',
      run: history.undo ? undo : undefined,
    },
    {
      text: m.redo(),
      keys: REDO_KEY,
      icon: 'retablir',
      run: history.redo ? redo : undefined,
    },
    {
      text: m.refresh(),
      keys: REFRESH_KEY,
      icon: 'actualiser',
      run: layers.length && !loading ? refreshLayers : undefined,
    },
  ];
}
