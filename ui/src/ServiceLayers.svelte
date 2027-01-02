<script lang="ts">
  // Couches d'un service, à la place de la liste des flux. Il peut y en avoir un millier : seules les
  // rangées visibles sont dans la page.
  import { SvelteMap } from 'svelte/reactivity';
  import FeaturesChoice from './FeaturesChoice.svelte';
  import Icon from './Icon.svelte';
  import LegendImage from './LegendImage.svelte';
  import { counted } from './layers';
  import MenuField from './MenuField.svelte';
  import { m } from './paraglide/messages.js';
  import Segment from './Segment.svelte';
  import ServiceAbout from './ServiceAbout.svelte';
  import ServiceRow from './ServiceRow.svelte';
  import {
    explainTrouble,
    keepSide,
    pinLayer,
    readLayers,
    searchOffers,
    sideOf,
    type Connection,
    type Features,
    type Offer,
    type Side,
    type Which,
  } from './services.svelte';

  type Props = {
    connection: Connection;
    /** Ce que l'on peut ajouter : la couche choisie, ou ses données. */
    which: Which | null;
    wanted: Features | null;
    onback: () => void;
    onedit: () => void;
    /** Ajoute la couche choisie. */
    onadd: () => void;
  };
  let {
    connection,
    which = $bindable(),
    wanted = $bindable(),
    onback,
    onedit,
    onadd,
  }: Props = $props();

  /** Hauteur d'une rangée, trait compris. */
  const ROW = 53;
  /** Rangées gardées au-dessus et au-dessous de celles que l'on voit. */
  const SPARE = 6;

  // svelte-ignore state_referenced_locally (au départ seulement)
  let side = $state(sideOf(connection));
  let offers = $state.raw<Offer[] | null>(null);
  let error = $state<unknown>(null);
  let waiting = $state(false);
  let query = $state('');
  let chosen = $state.raw<Offer | null>(null);
  /** Style choisi pour chaque couche, s'il ne s'agit pas de celui du service. */
  const styles = new SvelteMap<string, string>();

  let list = $state<HTMLElement>();
  let top = $state(0);
  let height = $state(0);

  const found = $derived(offers ? searchOffers(offers, query) : []);
  /** Rangées de la liste : des couches, et le titre de chaque groupe quand on ne cherche rien. */
  const rows = $derived.by((): (Offer | string)[] => {
    if (query.trim()) return found;
    return found.flatMap((offer, k) =>
      offer.group && offer.group !== found[k - 1]?.group ? [offer.group, offer] : [offer],
    );
  });
  const first = $derived(Math.max(0, Math.floor(top / ROW) - SPARE));
  const shown = $derived(rows.slice(first, first + Math.ceil(height / ROW) + 2 * SPARE));
  const style = $derived(chosen ? (styles.get(chosen.id) ?? chosen.styles[0]?.id ?? null) : null);
  const legend = $derived(chosen?.styles.find(({ id }) => id === style)?.legend);

  const offerOf = ({ id }: Offer): Which => ({
    offer: { connection: connection.id, layer: id, style: styles.get(id) ?? null },
  });
  /** Un groupe peut se montrer en entier : son titre est déjà au-dessus. */
  const nameOf = ({ title, group }: Offer) =>
    !query.trim() && group?.split(' › ').at(-1) === title ? m.services_whole_group() : title;
  const isPinned = ({ id }: Offer) => connection.pins.some(({ layer }) => layer === id);

  async function load(again: boolean) {
    const asked = side;
    waiting = true;
    error = null;
    try {
      const read = await readLayers(connection.id, asked, again);
      if (asked === side) offers = read;
    } catch (code) {
      if (asked === side) error = code;
    } finally {
      if (asked === side) waiting = false;
    }
  }

  function turn(to: Side) {
    if (to === side) return;
    keepSide(connection, to);
    side = to;
    offers = null;
    chosen = null;
  }

  // Au départ, et si l'adresse de ce service change, ou ce que l'on en regarde.
  $effect(() => {
    void connection.address;
    void side;
    void load(false);
  });

  $effect(() => {
    which = chosen && !chosen.trouble && side === 'images' ? offerOf(chosen) : null;
    if (!chosen || chosen.trouble || side === 'images') wanted = null;
  });

  // Une autre recherche repart du haut de la liste.
  $effect(() => {
    void query;
    if (list) list.scrollTop = 0;
  });

  function setStyle(id: string, style: string) {
    styles.set(id, style);
    // Son épingle suit.
    if (chosen && isPinned(chosen)) void pinLayer(connection.id, id, style, true);
  }

  /** Les flèches parcourent la liste, même depuis la recherche. */
  function keydown(event: KeyboardEvent) {
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (!step || !found.length) return;
    event.preventDefault();
    const now = chosen ? found.indexOf(chosen) : -1;
    const rank = Math.min(Math.max(now + step, 0), found.length - 1);
    chosen = found[rank];
    const at = rows.indexOf(chosen);
    const [from, to] = [at * ROW, (at + 1) * ROW];
    if (!list) return;
    if (from < list.scrollTop) list.scrollTop = from;
    else if (to > list.scrollTop + height) list.scrollTop = to - height;
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions (les flèches passent de la recherche à la liste) -->
<div class="list" onkeydown={keydown}>
  <div class="head">
    <button class="back" aria-label={m.services_back()} title={m.services_back()} onclick={onback}>
      <Icon name="chevron-bas" />
    </button>
    <strong title={connection.name}>{connection.name}</strong>
    <Segment
      label={m.services_side()}
      options={[
        { value: 'images', text: m.services_images() },
        { value: 'data', text: m.services_data() },
      ]}
      value={side}
      onchoose={turn}
    />
    <button
      aria-label={m.services_again()}
      title={m.services_again()}
      disabled={waiting}
      onclick={() => load(true)}
    >
      <Icon name="actualiser" />
    </button>
    <button aria-label={m.services_edit()} title={m.services_edit()} onclick={onedit}>
      <Icon name="reglages" />
    </button>
  </div>
  {#if offers}
    <input
      type="text"
      bind:value={query}
      placeholder={m.services_search()}
      aria-label={m.services_search()}
      autocomplete="off"
      spellcheck="false"
      {@attach (input) => input.focus()}
    />
  {/if}
  {#if waiting && !offers}
    <p role="status">{m.services_reading()}</p>
  {/if}
  {#if error}
    <p class="error" role="alert">{explainTrouble(error)}</p>
  {/if}
  {#if offers}
    <div
      class="rows"
      bind:this={list}
      bind:clientHeight={height}
      onscroll={() => (top = list!.scrollTop)}
    >
      <ul style:height="{rows.length * ROW}px">
        {#each shown as row, k (typeof row === 'string' ? first + k : row.id)}
          <li style:top="{(first + k) * ROW}px" style:height="{ROW}px">
            {#if typeof row === 'string'}
              <h3 title={row}>{row}</h3>
            {:else}
              {const offer = $derived(row)}
              {const pinned = $derived(isPinned(offer))}
              {const pin = $derived(pinned ? m.services_unpin() : m.services_pin())}
              <ServiceRow
                name={nameOf(offer)}
                detail={offer.id}
                pressed={offer === chosen}
                onclick={() => (chosen = offer)}
                ondblclick={() => (which || wanted) && onadd()}
              >
                {#snippet tools()}
                  {#if !offer.trouble && side === 'images'}
                    <button
                      class={{ pinned }}
                      aria-label={pin}
                      title={pin}
                      onclick={() =>
                        pinLayer(connection.id, offer.id, styles.get(offer.id) ?? null, !pinned)}
                    >
                      <Icon name="epingler" />
                    </button>
                  {/if}
                {/snippet}
              </ServiceRow>
            {/if}
          </li>
        {/each}
      </ul>
    </div>
    <p class="count detail" role="status">
      {query.trim()
        ? m.services_found({ count: found.length, total: offers.length })
        : counted(offers.length, m.services_layer, m.services_layers)}
    </p>
  {/if}
</div>

{#if chosen}
  <ServiceAbout
    which={chosen.trouble || side === 'data' ? undefined : offerOf(chosen)}
    address="{connection.id} {chosen.id} {style}"
    name={chosen.title}
  >
    {#if chosen.trouble}
      <p class="error">{explainTrouble(chosen.trouble)}</p>
    {:else if side === 'data'}
      <FeaturesChoice connection={connection.id} layer={chosen.id} bind:wanted />
    {/if}
    {#if chosen.styles.length > 1}
      {const own = $derived(chosen)}
      <MenuField
        label={m.services_style()}
        read={() => [
          {
            items: own.styles.map(({ id, title }) => ({
              text: title ?? id,
              checked: id === style,
              run: () => setStyle(own.id, id),
            })),
          },
        ]}
      >
        {const now = $derived(own.styles.find(({ id }) => id === style))}
        <span>{now?.title ?? now?.id}</span>
      </MenuField>
    {/if}
    {#if chosen.about}<p class="text">{chosen.about}</p>{/if}
    <!-- Pas `which`, qui ne change qu'après coup : ce serait encore la couche d'avant. -->
    {#if legend}<LegendImage which={offerOf(chosen)} address={legend} />{/if}
  </ServiceAbout>
{/if}

<style>
  .list {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }

  .head {
    display: flex;
    align-items: center;
    padding: 6px 12px 6px 12px;
  }

  .head strong {
    flex: 1;
    margin-right: 8px;
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .head > button {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
  }

  .head > button:hover {
    background: var(--couleur-retrait);
  }

  .head > button:disabled {
    opacity: 0.4;
  }

  .back :global(svg) {
    transform: rotate(90deg);
  }

  input {
    height: 32px;
    margin: 0 22px 12px;
    padding: 0 10px;
    border: 1px solid var(--couleur-filet-fort);
    background: none;
    color: inherit;
    font: inherit;
    user-select: text;
  }

  input::placeholder {
    color: var(--couleur-texte-2);
  }

  .rows {
    flex: 1;
    min-height: 0;
    border-top: 1px solid var(--couleur-filet);
    overflow: auto;
    scrollbar-width: thin;
  }

  ul {
    position: relative;
  }

  li {
    position: absolute;
    right: 0;
    left: 0;
    border-bottom: 1px solid var(--couleur-filet);
  }

  /* Titre d'un groupe, posé sur sa première couche. */
  h3 {
    display: grid;
    align-content: end;
    height: 100%;
    padding: 0 22px 7px;
    overflow: hidden;
    color: var(--couleur-texte-2);
    font: 600 var(--texte-legende) var(--police-texte);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .list > p {
    padding: 11px 22px;
    font-size: 13px;
    line-height: 18px;
  }

  .list > .count {
    padding: 8px 22px;
    border-top: 1px solid var(--couleur-filet);
  }

  .error {
    color: var(--couleur-alerte);
  }

  .text {
    color: var(--couleur-texte-2);
    white-space: pre-line;
  }
</style>
