<script lang="ts">
  import Icon from './Icon.svelte';
  import { describeError, type LayerError } from './layers';
  import { m } from './paraglide/messages.js';

  type Props = {
    network: boolean;
    backend: boolean;
    link: boolean;
    render: string | null;
    layers: LayerError[];
    /** Hauteur couverte en bas de la fenêtre. */
    bottom: number;
    onclose: () => void;
    oncloselayer: (error: LayerError) => void;
  };
  let { network, backend, link, render, layers, bottom, onclose, oncloselayer }: Props = $props();
</script>

<div class="notices" data-passing style:bottom="{bottom}px">
  <div role="status">
    {#if network}
      <p class="panel warning"><Icon name="alerte" /><span>{m.error_network()}</span></p>
    {/if}
  </div>
  <div role="alert">
    {#if backend}
      <p class="panel error"><Icon name="erreur" /><span>{m.error_backend()}</span></p>
    {/if}
    {#if render}
      <p class="panel error">
        <Icon name="erreur" /><span>{m.error_render({ code: render })}</span>
      </p>
    {/if}
    {#if link}
      <p class="panel error">
        <Icon name="erreur" /><span>{m.error_open_link()}</span>
        <button onclick={onclose}>{m.close()}</button>
      </p>
    {/if}
    {#each layers as error (error)}
      <p class="panel error">
        <Icon name="erreur" /><span>{describeError(error)}</span>
        <button onclick={() => oncloselayer(error)}>{m.close()}</button>
      </p>
    {/each}
  </div>
</div>

<style>
  .notices {
    position: fixed;
    right: 66px;
    width: 320px;
    pointer-events: none;
  }

  p {
    position: static;
    display: flex;
    gap: 11px;
    margin-top: 8px;
    padding: 12px 14px;
    font: 400 var(--texte-interface) var(--police-texte);
    pointer-events: auto;
  }

  span {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .warning {
    color: var(--couleur-alerte);
  }

  .error {
    color: var(--couleur-erreur);
  }

  p span {
    color: var(--couleur-texte);
  }

  button {
    align-self: start;
    color: var(--couleur-accent-texte);
    font-weight: 600;
  }
</style>
