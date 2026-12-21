<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { m } from './paraglide/messages.js';
  import { getLocale, locales, setLocale, type Locale } from './paraglide/runtime.js';

  type AppInfo = { name: string; version: string };

  let locale = $state(getLocale());
  const info = invoke<AppInfo>('app_info');

  $effect(() => {
    document.documentElement.lang = locale;
  });

  function choose(next: Locale) {
    // Sans rechargement : la page se redessine grâce au bloc {#key}.
    void setLocale(next, { reload: false });
    locale = next;
  }
</script>

{#key locale}
  <main>
    <h1>Gisèle</h1>
    <p>{m.app_tagline()}</p>

    {#await info then { version }}
      <p>{m.app_version({ version })}</p>
    {:catch}
      <p role="alert">{m.error_backend()}</p>
    {/await}

    <div role="group" aria-label={m.language_label()}>
      {#each locales as code (code)}
        <button
          aria-pressed={code === locale}
          disabled={code === locale}
          onclick={() => choose(code)}
        >
          {code.toUpperCase()}
        </button>
      {/each}
    </div>
  </main>
{/key}
