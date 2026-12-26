<script lang="ts">
  // Emplacement neutre : Diego dessine les icônes plus tard (docs/ICONES.md).
  let { name, size = 16 }: { name: string; size?: number } = $props();
</script>

<span data-icon={name} style:width="{size}px" style:height="{size}px" aria-hidden="true"></span>

<style>
  span {
    display: inline-block;
    flex: none;
    border: 1px dashed currentColor;
    opacity: 0.65;
  }
</style>
