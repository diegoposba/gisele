<script lang="ts">
  import { mapSystems, setMapCrs, type CrsChoice } from './crs';
  import CrsList from './CrsList.svelte';
  import Dialog from './Dialog.svelte';
  import { m } from './paraglide/messages.js';

  type Props = { current: number; onclose: () => void };
  let { current, onclose }: Props = $props();

  function pick({ code }: CrsChoice) {
    setMapCrs(code);
    onclose();
  }
</script>

<Dialog title={m.map_crs_title()} {onclose}>
  <p>{m.map_crs_text()}</p>
  <div class="list">
    <CrsList systems={mapSystems()} {current} onpick={pick} />
  </div>
</Dialog>

<style>
  p {
    padding: 0 22px 14px;
    font: 400 var(--texte-interface) var(--police-texte);
  }

  .list {
    min-height: 0;
    overflow: auto;
  }
</style>
