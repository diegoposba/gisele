<script lang="ts">
  // Fichiers d'un projet qui ne sont plus à leur place. Leurs couches gardent leur aspect.
  import Dialog from './Dialog.svelte';
  import type { Layer } from './layers';
  import { m } from './paraglide/messages.js';
  import { locateFile } from './project.svelte';

  type Props = {
    /** Couches sans fichier. */
    layers: Layer[];
    onclose: () => void;
  };
  let { layers, onclose }: Props = $props();

  /** Un même fichier peut servir à plusieurs couches. */
  const files = $derived.by(() => {
    const files: { key: string; first: Layer; names: string[] }[] = [];
    // De haut en bas, comme dans le panneau Couches.
    for (const layer of layers.toReversed()) {
      const key = `${layer.source.folder}/${layer.source.file}`;
      const known = files.find((file) => file.key === key);
      if (known) known.names.push(layer.name);
      else files.push({ key, first: layer, names: [layer.name] });
    }
    return files;
  });
</script>

<Dialog title={m.missing_title()} dismissable={false} cancel={m.missing_later()} {onclose}>
  <p class="intro">{files.length > 1 ? m.missing_text_many() : m.missing_text_one()}</p>
  <ul>
    {#each files as { key, first, names } (key)}
      <li>
        <div>
          <strong>{first.source.file}</strong>
          <span class="detail">{first.source.folder}</span>
          <span class="detail">
            {first.state === 'unreadable' ? `${m.layer_unreadable()}. ` : ''}{m.missing_layers({
              names: names.join(', '),
            })}
          </span>
        </div>
        <button
          class="button"
          aria-label={m.layer_locate_title({ file: first.source.file })}
          onclick={() => locateFile(first.id, first.source.file)}
        >
          {m.missing_locate()}
        </button>
      </li>
    {/each}
  </ul>
</Dialog>

<style>
  .intro {
    padding: 0 22px 14px;
    font: 400 var(--texte-interface) var(--police-texte);
  }

  ul {
    min-height: 0;
    overflow: auto;
    scrollbar-width: thin;
  }

  li {
    display: flex;
    gap: 14px;
    align-items: center;
    padding: 9px 22px 10px;
    border-top: 1px solid var(--couleur-filet);
  }

  div {
    display: grid;
    flex: 1;
    min-width: 0;
    font-size: 13px;
    line-height: 18px;
    overflow-wrap: anywhere;
  }

  strong {
    font-weight: 600;
  }

  .button {
    flex: none;
  }
</style>
