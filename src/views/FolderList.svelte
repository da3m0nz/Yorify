<script lang="ts">
  // A folder played as a playlist: every song in it and its sub-folders.
  import { api, type Track } from "../lib/api";
  import { longDuration } from "../lib/format";
  import { count, t, sep } from "../lib/i18n.svelte";
  import { library, nav, player } from "../lib/state.svelte";
  import Cover from "../components/Cover.svelte";
  import Icon from "../components/Icon.svelte";
  import TrackList from "../components/TrackList.svelte";

  let { dir }: { dir: string } = $props();
  let tracks = $state<Track[] | null>(null);
  const info = $derived(library.folderLists.find((l) => l.path === dir));
  const name = $derived(info?.name ?? dir.split(/[\\/]/).filter(Boolean).pop() ?? dir);
  // A 2×2 mosaic of the first distinct album covers.
  const mosaic = $derived([...new Map((tracks ?? []).filter((tr) => tr.has_cover).map((tr) => [tr.album_id, tr])).values()].slice(0, 4));

  $effect(() => {
    library.version;
    api.folderTracks(dir).then((t) => (tracks = t));
  });

  // The page takes the colour of the first album with artwork.
  const tint = localStorage.getItem("tintNow") !== "0";
  let color = $state<string | null>(null);
  $effect(() => {
    const first = mosaic[0]?.album_id;
    if (!tint || first == null) return void (color = null);
    api.album(first).then((d) => (color = d?.album.color ?? null));
  });
</script>

<div class="page" class:tinted={!!color} style={color ? `--c:${color}` : undefined}>
  <div class="hero fade-in">
    <div class="art">
      {#if mosaic.length >= 4}
        <div class="mosaic">
          {#each mosaic as tr (tr.album_id)}<Cover id={tr.album_id} radius="0" />{/each}
        </div>
      {:else}
        <Cover id={mosaic[0]?.album_id} has={!!mosaic[0]} size="200px" radius="12px" shadow />
      {/if}
    </div>
    <div class="text">
      <div class="kind">{t("kind.folderPlaylist")}</div>
      <h1 dir="auto"><bdi>{name}</bdi></h1>
      {#if tracks}
        <div class="facts tabular">{count(tracks.length, "song")}{sep()}{longDuration(tracks.reduce((n, tr) => n + tr.duration_ms, 0))}</div>
      {/if}
      <div class="buttons">
        <button class="btn primary" disabled={!tracks?.length} onclick={() => tracks && player.playTracks(tracks)}><Icon name="play" size={16} /> {t("action.play")}</button>
        <button class="btn" disabled={!tracks?.length} onclick={() => tracks && player.playTracks(tracks, 0, true)}><Icon name="shuffle" size={16} /> {t("action.shuffle")}</button>
        <button class="btn" onclick={() => nav.go({ name: "folders", dir })}><Icon name="folder" size={16} /> {t("folders.open")}</button>
        <button class="btn" onclick={() => api.openFolder(dir)}>{t("folders.showFiles")}</button>
      </div>
    </div>
  </div>
  {#if tracks?.length}
    <TrackList {tracks} showCover />
  {:else if tracks}
    <div class="empty"><p>{t("folders.empty")}</p></div>
  {/if}
  <div style="height:48px"></div>
</div>

<style>
  .hero {
    display: flex;
    align-items: flex-end;
    gap: 32px;
    padding: 64px 32px 32px;
    margin-bottom: 16px;
    background: var(--bg-hover);
    border-bottom: 1px solid var(--border);
  }
  .tinted .hero {
    background: none;
    border-bottom: 0;
  }
  .text {
    min-width: 0;
  }
  .mosaic {
    display: grid;
    grid-template-columns: 1fr 1fr;
    width: 200px;
    border-radius: var(--radius);
    overflow: hidden;
    box-shadow: var(--shadow);
  }
  .kind {
    font-size: 13px;
    font-weight: 600;
    color: var(--text-2);
  }
  h1 {
    margin: 6px 0 4px;
    font-size: clamp(26px, 4vw, 44px);
    font-weight: 800;
    overflow-wrap: anywhere;
  }
  .facts {
    color: var(--text-2);
  }
  .buttons {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin-top: 16px;
  }
  .btn:disabled {
    opacity: 0.5;
    pointer-events: none;
  }
</style>
