<script lang="ts">
  // Artwork for what a plugin plays: the song's cover when there is one,
  // otherwise the station's colour and short name (as YoRHa FM draws it).
  import { live } from "../lib/state.svelte";

  let { size = "56px", radius = "8px" }: { size?: string; radius?: string } = $props();
  let failed = $state("");
</script>

<div class="live-art" style:width={size} style:height={size} style:border-radius={radius} style:--station={live.color || "var(--accent)"} aria-hidden="true">
  {#if live.art && failed !== live.art}
    <img src={live.art} alt="" onerror={() => (failed = live.art)} />
  {:else}
    <span>{live.glyph || live.station.slice(0, 2)}</span>
  {/if}
</div>

<style>
  .live-art {
    flex: none;
    display: grid;
    place-items: center;
    overflow: hidden;
    background: linear-gradient(135deg, color-mix(in oklab, var(--station) 85%, white), color-mix(in oklab, var(--station) 75%, black));
    color: #fff;
    font-weight: 700;
    font-size: 15px;
    letter-spacing: 0.02em;
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
</style>
