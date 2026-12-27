<script lang="ts">
  // La croix en haut à droite, la même pour tout ce qui se ferme.
  import Icon from './Icon.svelte';
  import { m } from './paraglide/messages.js';

  let { onclose }: { onclose: () => void } = $props();
</script>

<button aria-label={m.close()} title={m.close()} onclick={onclose}>
  <Icon name="fermer" />
</button>

<style>
  button {
    display: grid;
    flex: none;
    place-items: center;
    width: 28px;
    height: 28px;
  }

  button:hover {
    background: var(--couleur-retrait);
  }
</style>
