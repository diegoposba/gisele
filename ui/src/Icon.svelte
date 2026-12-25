<script module lang="ts">
  // Icônes de design/icones, à la couleur du texte voisin. Elles entrent une fois dans la page ;
  // chaque emplacement y renvoie ensuite par son nom.
  import sprite from '../../design/icones/sprite/icones.svg?raw';

  const known = new Set(Array.from(sprite.matchAll(/<symbol id="([^"]+)"/g), ([, name]) => name));
  document.body.insertAdjacentHTML(
    'beforeend',
    sprite.replace('<svg', '<svg style="display: none"'),
  );
</script>

<script lang="ts">
  let { name }: { name: string } = $props();
</script>

<!-- 20 px, la taille du dessin : à une autre, les traits perdent leur netteté. -->
{#if known.has(name)}
  <svg width="20" height="20" aria-hidden="true"><use href="#{name}" /></svg>
{:else}
  <!-- Pas encore dessinée : son emplacement. -->
  <span data-icon={name} aria-hidden="true"></span>
{/if}

<style>
  svg {
    display: block;
    flex: none;
  }

  span {
    display: block;
    flex: none;
    width: 20px;
    height: 20px;
    border: 1px dashed currentColor;
    opacity: 0.65;
  }
</style>
