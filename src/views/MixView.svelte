<script lang="ts">
  // A mix from Home: Daily Mix, On Repeat, Time Capsule, Forgotten Favorites.
  import { api, type Track } from "../lib/api";
  import { longDuration } from "../lib/format";
  import { count, name, t, sep } from "../lib/i18n.svelte";
  import { library, player, toast } from "../lib/state.svelte";
  import { loadMixes, mixes } from "../lib/mixes.svelte";
  import FolderArt from "../components/FolderArt.svelte";
  import Icon from "../components/Icon.svelte";
  import TrackList from "../components/TrackList.svelte";

  let { id }: { id: string } = $props();
  const mix = $derived(mixes.list?.find((m) => m.id === id));
  let tracks = $state<Track[] | null>(null);

  $effect(() => {
    if (!mixes.list) loadMixes();
  });
  $effect(() => {
    const ids = mix?.track_ids;
    if (ids) api.tracks(ids).then((t) => (tracks = t));
  });

  async function save() {
    if (!mix || !tracks) return;
    await api.createPlaylist(mix.title, tracks.map((tr) => tr.id));
    await library.loadPlaylists();
    toast(t("toast.created", { name: mix.title }));
  }
</script>

<div class="page">
  {#if mix}
    <div class="hero fade-in">
      <FolderArt covers={mix.covers} title={mix.title} size="200px" radius="12px" shadow />
      <div class="text">
        <div class="kind">{t("mix.kind")}</div>
        <h1><bdi>{mix.title}</bdi></h1>
        <div class="facts">
          <bdi>{mix.artists.slice(0, 4).map(name).join(", ")}</bdi>
        </div>
        {#if tracks}
          <div class="facts tabular">{count(tracks.length, "song")}{sep()}{longDuration(tracks.reduce((n, tr) => n + tr.duration_ms, 0))}</div>
        {/if}
        <div class="buttons">
          <button class="btn primary" disabled={!tracks?.length} onclick={() => tracks && player.playTracks(tracks)}><Icon name="play" size={16} /> {t("action.play")}</button>
          <button class="btn" disabled={!tracks?.length} onclick={() => tracks && player.playTracks(tracks, 0, true)}><Icon name="shuffle" size={16} /> {t("action.shuffle")}</button>
          <button class="btn" disabled={!tracks?.length} onclick={save}><Icon name="plus" size={16} /> {t("mix.save")}</button>
        </div>
      </div>
    </div>
    {#if tracks?.length}<TrackList {tracks} showCover />{/if}
  {:else if mixes.list}
    <div class="empty"><p>{t("mix.gone")}</p></div>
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
  .text {
    min-width: 0;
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
    gap: 8px;
    margin-top: 16px;
  }
  .btn:disabled {
    opacity: 0.5;
    pointer-events: none;
  }
</style>
