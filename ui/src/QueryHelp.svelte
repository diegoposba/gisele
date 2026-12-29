<script lang="ts">
  // Ce que veut dire chaque opérateur d'une requête.
  import Dialog from './Dialog.svelte';
  import { m } from './paraglide/messages.js';

  let { onclose }: { onclose: () => void } = $props();

  const groups: [title: string, rows: [written: string, meaning: string][]][] = [
    [
      m.query_help_compare(),
      [
        ['=', m.query_help_equal()],
        ['<>', m.query_help_different()],
        ['<', m.query_help_less()],
        ['<=', m.query_help_less_equal()],
        ['>', m.query_help_more()],
        ['>=', m.query_help_more_equal()],
        ['between 1 and 9', m.query_help_between()],
        ["in ('a', 'b')", m.query_help_in()],
      ],
    ],
    [
      m.query_help_text(),
      [
        ["like 'a%'", m.query_help_starts()],
        ["like '%a'", m.query_help_ends()],
        ["like '%a%'", m.query_help_contains()],
        ["like 'a_'", m.query_help_one()],
        ['ilike', m.query_help_ilike()],
      ],
    ],
    [
      m.query_help_cells(),
      [
        ['is null', m.query_help_null()],
        ['is not null', m.query_help_not_null()],
      ],
    ],
    [
      m.query_help_combine(),
      [
        ['and', m.query_help_and()],
        ['or', m.query_help_or()],
        ['not', m.query_help_not()],
        ['( )', m.query_help_group()],
      ],
    ],
    [
      m.query_help_calculate(),
      [
        ['+ - * /', m.query_help_math()],
        ['^', m.query_help_power()],
        ['//', m.query_help_whole()],
        ['%', m.query_help_remainder()],
        ['||', m.query_help_join()],
      ],
    ],
  ];
</script>

<Dialog title={m.query_help()} wide {onclose}>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex (le clavier fait défiler la liste) -->
  <div class="scroller" tabindex="0" role="group" aria-label={m.query_help()}>
    <div class="groups">
      {#each groups as [title, rows] (title)}
        <section>
          <h3>{title}</h3>
          <dl>
            {#each rows as [written, meaning] (written)}
              <div>
                <dt class="mono">{written}</dt>
                <dd>{meaning}</dd>
              </div>
            {/each}
          </dl>
        </section>
      {/each}
    </div>
  </div>
</Dialog>

<style>
  .scroller {
    min-height: 0;
    padding: 4px 22px 10px;
    overflow: auto;
    font-size: 13px;
    line-height: 18px;
    scrollbar-width: thin;
  }

  /* Rien à choisir ici : un cadre à l'ouverture ferait croire le contraire. */
  .scroller:focus-visible {
    outline: 0;
  }

  /* Une seule colonne quand la fenêtre est étroite. */
  .groups {
    columns: 300px 2;
    column-gap: 36px;
  }

  section {
    padding-bottom: 16px;
    break-inside: avoid;
  }

  h3 {
    padding-bottom: 5px;
    border-bottom: 1px solid var(--couleur-filet);
  }

  dl {
    margin: 0;
    padding-top: 3px;
  }

  dl div {
    display: flex;
    gap: 14px;
    align-items: baseline;
    padding: 3px 0;
  }

  dt {
    flex: none;
    width: 124px;
  }

  dd {
    margin: 0;
    color: var(--couleur-texte-2);
  }
</style>
