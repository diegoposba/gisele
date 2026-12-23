<script lang="ts">
  // Emplacement neutre : Diego dessine les icônes plus tard (docs/ICONES.md).
  let { name }: { name: string } = $props();
</script>

<span data-icon={name} aria-hidden="true"></span>

<style>
  span {
    display: inline-block;
    flex: none;
    width: 16px;
    height: 16px;
    border: 1px dashed currentColor;
    opacity: 0.65;
  }
</style>
