<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { tick } from 'svelte';
  import { fade } from 'svelte/transition';
  import Attribution from './Attribution.svelte';
  import AttributeTable from './AttributeTable.svelte';
  import ContextMenu from './ContextMenu.svelte';
  import CsvDialog from './CsvDialog.svelte';
  import { placeFile, setLayerCrs } from './crs';
  import JoinDialog from './JoinDialog.svelte';
  import LayerCrsDialog from './LayerCrsDialog.svelte';
  import { feature, followAnchor, pickAt, reread, unselect } from './feature.svelte';
  import FeatureCard from './FeatureCard.svelte';
  import { cellFields } from './hexagons';
  import ImagesPanel from './ImagesPanel.svelte';
  import { shortcutKeys } from './keys';
  import {
    duplicateLayer,
    isJoined,
    isLost,
    isTable,
    newGroup,
    type FileError,
    type Layer,
    type LayerList,
  } from './layers';
  import { setWords } from './labels';
  import LayersPanel from './LayersPanel.svelte';
  import LeaveDialog from './LeaveDialog.svelte';
  import LoadingDots from './LoadingDots.svelte';
  import { COVERED_BOTTOM, PANEL_TOP, setPanels, showLayers } from './map';
  import MapCrsDialog from './MapCrsDialog.svelte';
  import MapSurface from './MapSurface.svelte';
  import { groupMenu, layerChoices, layerMenu, mainMenus, shortcuts, type Context } from './menus';
  import MissingDialog from './MissingDialog.svelte';
  import Notices from './Notices.svelte';
  import { m } from './paraglide/messages.js';
  import { getLocale, setLocale, type Locale } from './paraglide/runtime.js';
  import PointsDialog from './PointsDialog.svelte';
  import Preferences from './Preferences.svelte';
  import { followProject, project } from './project.svelte';
  import ServicesDialog from './ServicesDialog.svelte';
  import { followServices, type Named } from './services.svelte';
  import SidePanel from './SidePanel.svelte';
  import { shownLayers } from './stack';
  import type { CursorPlace, Orientation, RenderStats } from './stats';
  import StatusBar from './StatusBar.svelte';
  import StylePanel from './StylePanel.svelte';
  import { table, tablePlace } from './table.svelte';
  import TablesDialog from './TablesDialog.svelte';
  import Toolbar from './Toolbar.svelte';
  import TopBar from './TopBar.svelte';
  import ZoomControls from './ZoomControls.svelte';

  type AppInfo = { name: string; version: string };

  const PIN_KEY = 'gisele.raccourcis';
  /** Place prise par un panneau, marges comprises, ou par la marge seule. */
  const PANEL = 352;
  const MARGIN = 16;
  /** Place prise par les boutons de zoom, marges comprises. */
  const ZOOM = 66;

  let locale = $state(getLocale());
  let stats = $state<RenderStats | null>(null);
  let cursor = $state<CursorPlace | null>(null);
  let orientation = $state<Orientation>({ bearing: 0, pitch: 0 });
  let version = $state<string | null>(null);
  let preferencesOpen = $state(false);
  /** Panneau Symbologie : il montre toujours la couche choisie. */
  let styleOpen = $state(false);
  let renderError = $state<string | null>(null);
  let backendError = $state(false);
  let linkError = $state(false);
  let layerList = $state<LayerList>({
    layers: [],
    groups: [],
    loading: 0,
    unplaced: [],
    choices: [],
    history: { undo: false, redo: false },
  });
  let fileErrors = $state<FileError[]>([]);
  /** Ce que des fichiers tenus au-dessus de la fenêtre ouvriraient. */
  let hovering = $state<'layers' | 'project' | null>(null);
  /** Un fichier met du temps à se lire. */
  let reading = $state(false);
  /** Des fichiers manquent au projet qui vient de s'ouvrir, ou à une relecture. */
  let missingOpen = $state(false);
  let layersOpen = $state(true);
  /** Barre de raccourcis gardée ouverte, d'une session à l'autre. */
  let shortcutsPinned = $state(localStorage.getItem(PIN_KEY) === 'oui');
  /** Couche active : celle que montrent la symbologie et la table. */
  let selectedId = $state<number | null>(null);
  /** Couches sélectionnées avec elle, `to`, d'un Ctrl+clic. En choisir une autre les oublie. */
  let added = $state.raw<{ to: number | null; ids: number[] }>({ to: null, ids: [] });
  let renamingId = $state<number | null>(null);
  /** Clic droit sur une couche ou un groupe. */
  let layerClick = $state<{ id: number; x: number; y: number } | null>(null);
  let mapCrsOpen = $state(false);
  /** Fenêtre des flux. `locked` : service dont il manque la clé. */
  let servicesOpen = $state.raw<{ locked: Named | null } | null>(null);
  /** Couche dont on change le système de coordonnées. */
  let layerCrsId = $state<number | null>(null);
  /** Tableau dont on règle la lecture. */
  let csvId = $state<number | null>(null);
  /** Tableau à placer sur la carte. */
  let pointsId = $state<number | null>(null);
  /** Couche et tableau à relier. */
  let joinIds = $state<{ layer: number; table: number } | null>(null);
  let innerWidth = $state(window.innerWidth);
  let innerHeight = $state(window.innerHeight);

  const selected = $derived(findLayer(selectedId));
  /** Toutes les couches sélectionnées, parmi celles que montre le panneau. */
  const chosen = $derived.by(() => {
    const more = added.to === selectedId ? added.ids : [];
    return shownLayers(layerList).filter(({ id }) => id === selectedId || more.includes(id));
  });
  const rightOpen = $derived(preferencesOpen || styleOpen);
  /** Place de la table d'attributs entre les panneaux, si elle est ouverte. */
  const tableZone = $derived(
    table.open
      ? tablePlace(layersOpen ? PANEL : MARGIN, rightOpen ? PANEL : ZOOM, innerWidth, innerHeight)
      : null,
  );
  /** Où commence ce qui couvre le bas de la carte. */
  const bottom = $derived(tableZone ? tableZone[1] - MARGIN / 2 : innerHeight - COVERED_BOTTOM);
  const context = $derived<Context>({
    layers: layerList.layers,
    groups: layerList.groups,
    history: layerList.history,
    loading: layerList.loading > 0,
    selected,
    chosen,
    is3d: stats?.is3d ?? false,
    layersOpen,
    styleOpen,
    tableOpen: table.open,
    preferencesOpen,
    shortcutsPinned,
    toggleLayers: () => (layersOpen = !layersOpen),
    toggleStyle: () => (styleOpen = !styleOpen),
    toggleTable: () => (table.open = !table.open),
    togglePreferences: () => (preferencesOpen = !preferencesOpen),
    togglePin,
    duplicate,
    rename: (id) => (renamingId = id),
    wrap,
    openStyle: ({ id }) => {
      selectedId = id;
      styleOpen = true;
    },
    openTable: ({ id }) => {
      selectedId = id;
      table.open = true;
    },
    openServices: (locked) => (servicesOpen = { locked: locked ?? null }),
    chooseMapCrs: () => (mapCrsOpen = true),
    chooseLayerCrs: (layer) => (layerCrsId = layer.id),
    chooseCsv: (layer) => (csvId = layer.id),
    choosePoints: (layer) => (pointsId = layer.id),
    chooseJoin: (layer, table) => (joinIds = { layer: layer.id, table: table.id }),
  });
  const clicked = $derived.by(() => {
    const layer = findLayer(layerClick?.id);
    if (layer) return { name: layer.name, menu: layerMenu(layer, context) };
    const group = layerList.groups.find(({ id }) => id === layerClick?.id);
    return group && { name: group.name, menu: groupMenu(group, context) };
  });
  const layerCrs = $derived(findLayer(layerCrsId));
  const csv = $derived(findLayer(csvId));
  const points = $derived(findLayer(pointsId));
  const join = $derived({ layer: findLayer(joinIds?.layer), table: findLayer(joinIds?.table) });
  const lost = $derived(layerList.layers.filter((own) => isLost(own) && !own.source.remote));
  /** Couche de l'entité choisie d'un clic. */
  const featureLayer = $derived(findLayer(feature.hit?.layer));
  /** Questions sur les fichiers ouverts : une à la fois, dans l'ordre où elles sont arrivées. */
  const question = $derived(
    [...layerList.unplaced, ...layerList.choices].sort((a, b) => a.id - b.id).at(0),
  );

  function findLayer(id: number | null | undefined): Layer | undefined {
    return layerList.layers.find((layer) => layer.id === id);
  }

  /** `more` : ajoute la couche à la sélection, ou l'en retire. L'active reste alors la même, tant
      qu'elle est sélectionnée : la liste ne bouge pas sous la souris. */
  function select(id: number, more = false) {
    const ids = more ? chosen.map((layer) => layer.id).filter((other) => other !== id) : [];
    if (!more || ids.length === chosen.length) ids.push(id);
    if (selectedId === null || !ids.includes(selectedId)) selectedId = ids.at(-1) ?? null;
    added = { to: selectedId, ids };
  }

  async function duplicate(layer: Layer) {
    selectedId = (await duplicateLayer(layer)) ?? selectedId;
  }

  async function wrap(layer: Layer) {
    renamingId = await newGroup(layer.id);
  }

  /** Clic sur la marge d'une couche : sa symbologie, qu'un second clic referme, ou la table d'un
      tableau. */
  function openMargin(id: number) {
    const layer = findLayer(id);
    if (layer && isTable(layer)) return context.openTable(layer);
    styleOpen = !styleOpen || selectedId !== id;
    select(id);
  }

  function closeStyle() {
    styleOpen = false;
    document.getElementById(`layer-${selectedId}`)?.focus();
  }

  function closeTable() {
    table.open = false;
    document.getElementById(`layer-${selectedId}`)?.focus();
  }

  function togglePin() {
    shortcutsPinned = !shortcutsPinned;
    localStorage.setItem(PIN_KEY, shortcutsPinned ? 'oui' : 'non');
  }

  function openLayerMenu(id: number, x: number, y: number) {
    const layer = findLayer(id);
    // Sur une couche déjà sélectionnée, la sélection reste : le menu permet de la retirer entière.
    if (layer && !chosen.includes(layer)) select(id);
    layerClick = { id, x, y };
  }

  function closeLayerMenu(refocus: boolean) {
    if (refocus && layerClick) document.getElementById(`layer-${layerClick.id}`)?.focus();
    layerClick = null;
  }

  $effect(() => setPanels(layersOpen, rightOpen, tableZone));

  $effect(followAnchor);

  // Un petit fichier se lit en un instant : l'attente ne se montre qu'ensuite, pour ne pas clignoter.
  const loading = $derived(layerList.loading > 0);
  $effect(() => {
    if (!loading) return;
    const timer = setTimeout(() => (reading = true), 300);
    return () => {
      clearTimeout(timer);
      reading = false;
    };
  });

  $effect(followProject);

  $effect(followServices);

  $effect(() => {
    void [locale];
    void invoke('set_title', { title: project.title });
  });

  // Tout est retrouvé : la fenêtre n'a plus rien à demander.
  $effect(() => {
    if (!lost.length) missingOpen = false;
  });

  $effect(() => {
    document.documentElement.lang = locale;
    setWords();
  });

  $effect(() => {
    invoke<AppInfo>('app_info').then(
      (info) => (version = info.version),
      () => (backendError = true),
    );
    void invoke<RenderStats>('render_stats').then((s) => {
      stats ??= s.frames > 0 ? s : null;
      orientation = s;
    });
    const offStats = listen<RenderStats>('render-stats', (e) => (stats = e.payload));
    const offCursor = listen<CursorPlace | null>('cursor', (e) => (cursor = e.payload));
    const offOrientation = listen<Orientation>('orientation', (e) => (orientation = e.payload));
    const offError = listen<string>('render-error', (e) => (renderError = e.payload));
    return () => {
      void offStats.then((off) => off());
      void offCursor.then((off) => off());
      void offOrientation.then((off) => off());
      void offError.then((off) => off());
    };
  });

  $effect(() => {
    const offs = [
      listen<LayerList>('layers-changed', (e) => (layerList = e.payload)),
      listen<{ ids: number[]; zoom: boolean }>('layers-added', ({ payload: { ids, zoom } }) => {
        selectedId = ids.at(-1) ?? selectedId;
        if (zoom) showLayers(ids);
      }),
      // Les derniers messages seulement : ils ne doivent pas envahir la carte.
      listen<FileError>('file-error', (e) => (fileErrors = [...fileErrors, e.payload].slice(-3))),
      listen('files-missing', () => (missingOpen = true)),
      listen<number[]>('attributes-changed', ({ payload }) => reread(payload)),
      listen<typeof hovering>('files-hovering', (e) => (hovering = e.payload)),
    ];
    void invoke<LayerList>('layer_list').then((list) => (layerList = list));
    return () => {
      for (const off of offs) void off.then((stop) => stop());
    };
  });

  async function chooseLocale(next: Locale) {
    // Sans rechargement : la page se redessine grâce au bloc {#key}.
    void setLocale(next, { reload: false });
    locale = next;
    // Le bouton utilisé vient d'être remplacé : on rend sa place au clavier.
    await tick();
    document.querySelector<HTMLElement>('#language [aria-pressed="true"]')?.focus();
  }

  function closePreferences() {
    preferencesOpen = false;
    document.getElementById('preferences-button')?.focus();
  }

  function keydown(event: KeyboardEvent) {
    if (event.key !== 'Escape') return shortcutKeys(event);
    if (preferencesOpen) closePreferences();
    else if (feature.chosen) unselect();
  }

  async function openCredit(source: 'osm' | 'versatiles') {
    try {
      await invoke('open_credit', { source });
      linkError = false;
    } catch {
      linkError = true;
    }
  }
</script>

<svelte:window onkeydown={keydown} bind:innerWidth bind:innerHeight />

{#key locale}
  <MapSurface onpick={pickAt} />
  <!-- Sous les panneaux : seule la carte change de teinte. -->
  {#if hovering || reading}
    <div class="veil" transition:fade={{ duration: 150 }}></div>
  {/if}
  {#if feature.chosen?.place && featureLayer}
    <FeatureCard
      layer={featureLayer}
      fields={feature.chosen.cell
        ? cellFields(featureLayer, feature.chosen.cell)
        : feature.chosen.fields}
      error={feature.chosen.error}
      waiting={feature.chosen.waiting}
      rank={feature.chosen.rank}
      count={feature.chosen.hits.length}
      position={feature.position}
      left={layersOpen ? PANEL : MARGIN}
      right={rightOpen ? PANEL : MARGIN}
      {bottom}
    />
  {/if}
  <TopBar
    menus={mainMenus(context)}
    is3d={context.is3d}
    {preferencesOpen}
    onpreferences={context.togglePreferences}
  />
  <Toolbar
    shortcuts={shortcuts(context)}
    pinned={shortcutsPinned}
    onpin={togglePin}
    left={layersOpen ? PANEL : MARGIN}
    right={rightOpen ? PANEL : MARGIN}
  />
  {#if layersOpen}
    <LayersPanel
      basemap={stats?.basemap ?? 'osm-original'}
      list={layerList}
      active={selectedId}
      {chosen}
      bind:renaming={renamingId}
      {styleOpen}
      ontogglestyle={context.toggleStyle}
      onservices={context.openServices}
      onselect={select}
      onstyle={openMargin}
      onmenu={openLayerMenu}
    />
  {/if}
  <ZoomControls {orientation} />
  <Attribution
    basemap={stats?.basemap ?? 'osm-original'}
    layers={layerList.layers}
    groups={layerList.groups}
    onclick={openCredit}
  />
  <div class="side" style:top="{PANEL_TOP}px">
    {#if preferencesOpen}
      <Preferences {version} {stats} onlocale={chooseLocale} onclose={closePreferences} />
    {/if}
    {#if styleOpen}
      <SidePanel id="symbology" title={m.layer_style()} onclose={closeStyle}>
        {#if selected && isTable(selected)}
          <p>{m.style_table()}</p>
        {:else if selected?.images}
          <ImagesPanel layer={selected} />
        {:else if selected}
          {#key selected.id}<StylePanel layer={selected} scale={stats?.scale ?? 0} />{/key}
        {:else}
          <p>{m.style_none()}</p>
        {/if}
      </SidePanel>
    {/if}
  </div>
  {#if tableZone}
    <AttributeTable
      layer={selected?.images ? undefined : selected}
      choices={layerChoices(
        layerList.layers,
        layerList.groups,
        ({ id }) => id === selectedId,
        ({ id }) => (selectedId = id),
      )}
      place={tableZone}
      onclose={closeTable}
    />
  {/if}
  <!-- Après la colonne de droite et la table : un message ne doit jamais être caché. -->
  <Notices
    network={stats?.networkError ?? false}
    backend={backendError}
    link={linkError}
    render={renderError}
    files={fileErrors}
    bottom={Math.max(innerHeight - bottom, 45)}
    onclose={() => (linkError = false)}
    onclosefile={(error) => (fileErrors = fileErrors.filter((e) => e !== error))}
  />
  {#if hovering}
    <p class="drop" transition:fade={{ duration: 150 }}>
      {hovering === 'project' ? m.project_drop() : m.layers_drop()}
    </p>
  {:else if reading}
    <LoadingDots />
  {/if}
  <StatusBar {stats} {cursor} oncrs={context.chooseMapCrs} />
  {#if layerClick && clicked}
    <ContextMenu
      label={m.layer_menu_label({ name: clicked.name })}
      groups={clicked.menu}
      x={layerClick.x}
      y={layerClick.y}
      onclose={closeLayerMenu}
    />
  {/if}
  {#if project.asking}
    <LeaveDialog />
  {:else if missingOpen && lost.length}
    <MissingDialog layers={lost} onclose={() => (missingOpen = false)} />
  {:else if question}
    {#key question.id}
      {#if question.tables}
        <TablesDialog choice={question} />
      {:else}
        <LayerCrsDialog
          id={question.id}
          text={m.crs_file_text({ file: question.file })}
          dismissable={false}
          onpick={(code) => placeFile(question.id, code)}
          onclose={() => placeFile(question.id, null)}
        />
      {/if}
    {/key}
  {:else if layerCrs}
    <LayerCrsDialog
      id={layerCrs.id}
      text={m.crs_layer_text({ name: layerCrs.name })}
      onpick={(code) => {
        setLayerCrs(layerCrs.id, code);
        layerCrsId = null;
      }}
      onclose={() => (layerCrsId = null)}
    />
  {:else if csv}
    <CsvDialog layer={csv} onclose={() => (csvId = null)} />
  {:else if points}
    <PointsDialog
      layer={points}
      joined={isJoined(points, layerList.layers)}
      onclose={() => (pointsId = null)}
    />
  {:else if join.layer && join.table}
    <JoinDialog layer={join.layer} table={join.table} onclose={() => (joinIds = null)} />
  {:else if servicesOpen}
    <ServicesDialog locked={servicesOpen.locked} onclose={() => (servicesOpen = null)} />
  {:else if mapCrsOpen}
    <MapCrsDialog current={stats?.crs ?? 3857} onclose={() => (mapCrsOpen = false)} />
  {/if}
{/key}

<style>
  /* Colonne de droite : Préférences toujours en haut. Elle s'arrête au-dessus du zoom. */
  .side {
    position: fixed;
    right: var(--panneau-marge);
    bottom: 165px;
    display: flex;
    flex-direction: column;
    gap: var(--panneau-marge);
    width: var(--panneau-largeur);
    font: 400 var(--texte-interface) var(--police-texte);
    pointer-events: none;
  }

  .veil {
    position: fixed;
    inset: 0;
    /* Plus orangé que l'accent, qui vire au kaki sur les forêts du fond. */
    background: var(--carto-ocre-3);
    opacity: 0.32;
    pointer-events: none;
  }

  .drop {
    position: fixed;
    inset: 0;
    width: fit-content;
    height: fit-content;
    margin: auto;
    padding: 56px 48px;
    border: 2px dashed var(--couleur-accent-texte);
    background: color-mix(in oklch, var(--couleur-surface) 60%, transparent);
    font: 400 25px/30px var(--police-titre);
    pointer-events: none;
    animation: breathe 1.6s ease-in-out infinite alternate;
  }

  @keyframes breathe {
    to {
      transform: scale(1.06);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .drop {
      animation: none;
    }
  }
</style>
