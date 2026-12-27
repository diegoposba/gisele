<script lang="ts">
  // Avant de quitter un projet modifié : faut-il l'enregistrer ?
  import { tick } from 'svelte';
  import Dialog from './Dialog.svelte';
  import { m } from './paraglide/messages.js';
  import { answer, project } from './project.svelte';
</script>

<Dialog title={m.leave_title()} dismissable={false} onclose={() => answer('cancel')}>
  <p>{project.name === null ? m.leave_text_new() : m.leave_text({ name: project.name })}</p>
  {#snippet action()}
    <button class="button" onclick={() => answer('discard')}>{m.leave_discard()}</button>
    <button
      class="button main"
      onclick={() => answer('save')}
      {@attach (button) => void tick().then(() => button.focus())}
    >
      {m.project_save()}
    </button>
  {/snippet}
</Dialog>

<style>
  p {
    padding: 0 22px 18px;
    font: 400 var(--texte-interface) var(--police-texte);
    overflow-wrap: anywhere;
  }
</style>
