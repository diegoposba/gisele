<script lang="ts">
  // Menu posé à un endroit de la fenêtre, pour le clic droit.
  import Menu from './Menu.svelte';
  import type { Group } from './menus';

  type Props = {
    label: string;
    groups: Group[];
    x: number;
    y: number;
    onclose: (refocus: boolean) => void;
  };
  let { label, groups, x, y, onclose }: Props = $props();

  /** Vide gardé entre le menu et les bords de la fenêtre. */
  const MARGIN = 8;

  let width = $state(0);
  let height = $state(0);
  const left = $derived(Math.max(MARGIN, Math.min(x, window.innerWidth - width - MARGIN)));
  const top = $derived(Math.max(MARGIN, Math.min(y, window.innerHeight - height - MARGIN)));
</script>

<!-- Le fond retient la souris : rien ne s'ouvre au survol derrière le menu, un clic le ferme. -->
<div class="backdrop" role="presentation" oncontextmenu={(event) => event.preventDefault()}>
  <div
    class="place"
    style:left="{left}px"
    style:top="{top}px"
    bind:offsetWidth={width}
    bind:offsetHeight={height}
  >
    <Menu {label} {groups} focus="list" {onclose} />
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 3;
  }

  .place {
    position: absolute;
  }
</style>
