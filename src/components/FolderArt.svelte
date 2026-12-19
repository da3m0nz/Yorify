<script lang="ts">
  // A folder's picture: its own cover file, or a 2×2 mosaic of the artwork of
  // its first albums (like a playlist), or one cover, or a generated one.
  import { folderArtUrl } from "../lib/covers.svelte";
  import Cover from "./Cover.svelte";

  let {
    covers = [],
    art = null,
    title = "",
    size = "100%",
    radius = "var(--radius)",
    shadow = false,
  }: {
    covers?: number[];
    art?: string | null;
    title?: string;
    size?: string;
    radius?: string;
    shadow?: boolean;
  } = $props();

  // Two albums make a checkerboard, three repeat the first; four or more fill the grid.
  const cells = $derived.by(() => {
    const n = covers.length;
    if (n < 2) return [];
    if (n === 2) return [covers[0], covers[1], covers[1], covers[0]];
    if (n === 3) return [covers[0], covers[1], covers[2], covers[0]];
    return covers.slice(0, 4);
  });
  let failed = $state<string | null>(null);
</script>

{#if art && failed !== art}
  <div class="box" class:shadow style="width:{size};border-radius:{radius}">
    <img src={folderArtUrl(art)} alt="" loading="lazy" decoding="async" draggable="false" onerror={() => (failed = art)} />
  </div>
{:else if cells.length}
  <div class="box grid" class:shadow style="width:{size};border-radius:{radius}">
    {#each cells as id, i (i)}<Cover {id} radius="0" />{/each}
  </div>
{:else}
  <Cover id={covers[0] ?? null} has={covers.length > 0} {title} {size} {radius} {shadow} />
{/if}

<style>
  .box {
    aspect-ratio: 1;
    overflow: hidden;
    flex: none;
    background: var(--bg-hover);
  }
  .box img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
  }
  .shadow {
    box-shadow: var(--shadow);
  }
</style>
