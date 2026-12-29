<script lang="ts">
  // Système de coordonnées d'une couche mal placée, ou d'un fichier qui n'indique pas le sien.
  import { crsHints, withUsualName, type CrsHints } from './crs';
  import CrsPicker from './CrsPicker.svelte';
  import Dialog from './Dialog.svelte';
  import { m } from './paraglide/messages.js';

  type Props = {
    id: number;
    /** Explication, sous le titre. */
    text: string;
    dismissable?: boolean;
    onpick: (code: number) => void;
    onclose: () => void;
  };
  let { id, text, dismissable, onpick, onclose }: Props = $props();

  let hints = $state<CrsHints>({ current: null, suggested: [] });

  // Le système en cours en premier : on voit d'où l'on part.
  const likely = $derived(
    [hints.current, ...hints.suggested]
      .filter((crs, i, all) => crs && all.findIndex((other) => other?.code === crs.code) === i)
      .map((crs) => withUsualName(crs!)),
  );

  $effect(() => {
    void crsHints(id).then((next) => (hints = next));
  });
</script>

<Dialog title={m.crs_title()} {dismissable} {onclose}>
  <p>{text}</p>
  <div class="picker">
    <CrsPicker {likely} current={hints.current?.code} focus onpick={({ code }) => onpick(code)} />
  </div>
</Dialog>

<style>
  p {
    padding: 0 22px 14px;
    font: 400 var(--texte-interface) var(--police-texte);
    overflow-wrap: anywhere;
  }

  /* Hauteur fixe : la fenêtre ne saute pas pendant la recherche. */
  .picker {
    display: grid;
    height: 424px;
    min-height: 0;
  }
</style>
