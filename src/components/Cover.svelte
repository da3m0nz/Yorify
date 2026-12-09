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
    title = "",
  }: {
    id: number | null | undefined;
    has?: boolean;
    size?: string;
    radius?: string;
    round?: boolean;
    shadow?: boolean;
    /** Album or artist name: its first letter goes on the generated cover. */
    title?: string;
  } = $props();

  // Albums without artwork get their own colours, picked from the id (or the name),
  // so every album keeps the same look and neighbours rarely match.
  function seed(): number {
    let h = 2166136261;
    const key = title || String(id ?? "");
    for (let i = 0; i < key.length; i++) h = Math.imul(h ^ key.charCodeAt(i), 16777619);
    return h >>> 0;
  }
  const gen = $derived.by(() => {
    if (id == null && !title) return null;
    const n = seed();
    const hue = n % 360;
    const turn = 25 + ((n >> 9) % 50);
    const angle = 120 + ((n >> 17) % 90);
    return {
      bg: `linear-gradient(${angle}deg, hsl(${hue} 55% 58%), hsl(${(hue + turn) % 360} 50% 32%))`,
      letter: [...(title.replace(/^(the|a|an)\s+/i, "").trim() || "")][0]?.toUpperCase() ?? "",
    };
  });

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
    {#if gen}
      <div class="ph gen" style="background:{gen.bg}">
        {#if gen.letter}<span class="letter">{gen.letter}</span>{:else}<Icon name="song" size={28} stroke={1.5} />{/if}
      </div>
    {:else}
      <div class="ph"><Icon name="song" size={28} stroke={1.5} /></div>
    {/if}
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
  .gen {
    color: rgb(255 255 255 / 0.92);
    container-type: inline-size;
  }
  .gen::after {
    /* A soft light from the top left, like the app icon. */
    content: "";
    position: absolute;
    inset: 0;
    background: radial-gradient(circle at 25% 20%, rgb(255 255 255 / 0.22), transparent 60%);
  }
  .letter {
    font-size: 46cqi;
    font-weight: 600;
    line-height: 1;
    letter-spacing: -0.02em;
    text-shadow: 0 2px 12px rgb(0 0 0 / 0.18);
  }
</style>
