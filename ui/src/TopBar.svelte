<script lang="ts">
  import { show3d } from './map';
  import { m } from './paraglide/messages.js';
  import Segment from './Segment.svelte';

  type Props = { is3d: boolean; preferencesOpen: boolean; onpreferences: () => void };
  let { is3d, preferencesOpen, onpreferences }: Props = $props();
</script>

<header class="panel">
  <h1>Gisèle</h1>
  <Segment
    label={m.view_label()}
    hint={m.turn_hint()}
    options={[
      { value: '2d', text: m.view_2d() },
      { value: '3d', text: m.view_3d() },
    ]}
    value={is3d ? '3d' : '2d'}
    onchoose={(view) => show3d(view === '3d')}
  />
  <button
    id="preferences-button"
    class="menu"
    aria-expanded={preferencesOpen}
    aria-controls="preferences"
    onclick={onpreferences}
  >
    {m.preferences_title()}
  </button>
</header>

<style>
  header {
    top: var(--panneau-marge);
    right: var(--panneau-marge);
    left: var(--panneau-marge);
    display: flex;
    align-items: center;
    gap: var(--espace-12);
    height: 52px;
    padding: 0 10px 0 18px;
    background: var(--couleur-barre);
    color: var(--couleur-sur-barre);
  }

  h1 {
    flex: 1;
    font: 400 22px/28px var(--police-titre);
  }

  .menu {
    padding: 5px 10px;
  }

  .menu:hover {
    background: var(--couleur-retrait);
  }

  .menu[aria-expanded='true'] {
    background: var(--couleur-choix);
  }
</style>
