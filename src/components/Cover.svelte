<script lang="ts">
  import { coverUrl } from "../lib/api";
  import Icon from "./Icon.svelte";

  let {
    id,
    has = true,
    size = "100%",
    radius = "var(--radius)",
    round = false,
    shadow = false,
  }: { id: number | null | undefined; has?: boolean; size?: string; radius?: string; round?: boolean; shadow?: boolean } =
    $props();

  // Keyed by id (not reset in an effect): a cached image can fire onload before
  // an effect would run, which used to leave it permanently invisible.
  let loadedId = $state<number | null>(null);
  let failedId = $state<number | null>(null);
  const loaded = $derived(id != null && loadedId === id);
  const failed = $derived(id != null && failedId === id);
</script>

<div
  class="cover"
  class:shadow
  style="width:{size};border-radius:{round ? '50%' : radius}"
>
  {#if id != null && has && !failed}
    <img
      src={coverUrl(id)}
      alt=""
      loading="lazy"
      decoding="async"
      draggable="false"
      class:loaded
      onload={() => (loadedId = id ?? null)}
      onerror={() => (failedId = id ?? null)}
    />
  {/if}
  {#if !has || failed || id == null}
    <div class="ph"><Icon name="song" size={28} stroke={1.5} /></div>
  {/if}
</div>

<style>
  .cover {
    position: relative;
    aspect-ratio: 1;
    overflow: hidden;
    flex-shrink: 0;
    background: var(--bg-active);
  }
  .cover.shadow {
    box-shadow: var(--shadow);
  }
  img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    opacity: 0;
    transition: opacity 0.25s ease;
  }
  img.loaded {
    opacity: 1;
  }
  .ph {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    color: var(--text-3);
  }
</style>
