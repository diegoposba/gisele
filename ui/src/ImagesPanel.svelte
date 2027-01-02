<script lang="ts">
  // Symbologie d'une couche d'images : le service les dessine, on ne choisit que parmi ses styles.
  import type { Layer } from './layers';
  import LegendImage from './LegendImage.svelte';
  import MenuField from './MenuField.svelte';
  import { m } from './paraglide/messages.js';
  import { legendOf, setImagesStyle } from './services.svelte';

  type Props = { layer: Layer };
  let { layer }: Props = $props();

  const images = $derived(layer.images!);
  const styles = $derived(images.styles ?? []);
  const address = $derived(legendOf(images));
  const now = $derived(styles.find(({ id }) => id === images.style));
</script>

{#if styles.length > 1}
  <div class="style">
    <MenuField
      label={m.services_style()}
      read={() => [
        {
          items: styles.map(({ id, title }) => ({
            text: title ?? id,
            checked: id === images.style,
            run: () => setImagesStyle(layer.id, id),
          })),
        },
      ]}
    >
      <span>{now?.title ?? now?.id}</span>
    </MenuField>
  </div>
{/if}
{#if address}<LegendImage which={{ layer: layer.id }} {address} />{/if}
{#if styles.length < 2}<p>{m.style_images()}</p>{/if}

<style>
  .style {
    margin-bottom: 12px;
  }

  p {
    margin-top: 12px;
  }
</style>
