<script lang="ts">
  import CloseButton from './CloseButton.svelte';
  import Icon from './Icon.svelte';
  import { describeError, type FileError } from './layers';
  import { m } from './paraglide/messages.js';

  type Props = {
    network: boolean;
    backend: boolean;
    link: boolean;
    render: string | null;
    files: FileError[];
    /** Hauteur couverte en bas de la fenêtre. */
    bottom: number;
    onclose: () => void;
    onclosefile: (error: FileError) => void;
  };
  let { network, backend, link, render, files, bottom, onclose, onclosefile }: Props = $props();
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
        <CloseButton {onclose} />
      </p>
    {/if}
    {#each files as error (error)}
      <p class="panel error">
        <Icon name="erreur" /><span>{describeError(error)}</span>
        <CloseButton onclose={() => onclosefile(error)} />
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

  /* La croix, à la couleur du texte et non de l'erreur. */
  p :global(button) {
    margin: -5px -8px -5px 0;
    color: var(--couleur-texte);
  }
</style>
