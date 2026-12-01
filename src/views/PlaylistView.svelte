<script lang="ts">
  import { save } from "@tauri-apps/plugin-dialog";
  import { api, type Track } from "../lib/api";
  import { longDuration } from "../lib/format";
  import { count, t, sep } from "../lib/i18n.svelte";
  import { ask, confirmAction, library, nav, player, toast } from "../lib/state.svelte";
  import Cover from "../components/Cover.svelte";
  import Icon from "../components/Icon.svelte";
  import TrackList from "../components/TrackList.svelte";

  let { id }: { id: number } = $props();
  let tracks = $state<Track[]>([]);
  const pl = $derived(library.playlists.find((p) => p.id === id));
  // A 2×2 mosaic of the first distinct album covers.
  const mosaic = $derived([...new Map(tracks.filter((tr) => tr.has_cover).map((tr) => [tr.album_id, tr])).values()].slice(0, 4));

  const load = () => api.playlistTracks(id).then((t) => (tracks = t));
  $effect(() => {
    library.version;
    load();
  });

  async function rename() {
    if (!pl) return;
    const name = await ask(t("playlist.rename"), pl.name);
    if (name) {
      await api.renamePlaylist(id, name);
      library.loadPlaylists();
    }
  }
  async function exportM3u() {
    if (!pl) return;
    const path = await save({ defaultPath: `${pl.name}.m3u8`, filters: [{ name: "M3U", extensions: ["m3u8", "m3u"] }] });
    if (!path) return;
    await api.exportPlaylist(id, path);
    toast(t("toast.exported"));
  }

  async function move(from: number, to: number) {
    const moved = [...tracks];
    moved.splice(to, 0, moved.splice(from, 1)[0]);
    tracks = moved;
    await api.moveInPlaylist(id, from, to);
  }

  async function remove() {
    if (!pl || !(await confirmAction(t("playlist.deleteTitle", { name: pl.name }), t("playlist.deleteText")))) return;
    await api.deletePlaylist(id);
    await library.loadPlaylists();
    nav.go({ name: "home" });
  }
</script>

<div class="page">
  {#if pl}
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
      <div>
        <div class="kind">{t("kind.playlist")}</div>
        <h1 dir="auto">{pl.name}</h1>
        <div class="facts">{count(tracks.length, "song")}{sep()}{longDuration(tracks.reduce((n, tr) => n + tr.duration_ms, 0))}</div>
        <div class="buttons">
          <button class="btn primary" disabled={!tracks.length} onclick={() => player.playTracks(tracks)}><Icon name="play" size={16} /> {t("action.play")}</button>
          <button class="btn" disabled={!tracks.length} onclick={() => player.playTracks(tracks, 0, true)}><Icon name="shuffle" size={16} /> {t("action.shuffle")}</button>
          <button class="btn" onclick={rename}>{t("action.rename")}</button>
          <button class="btn" disabled={!tracks.length} onclick={exportM3u}>{t("playlists.export")}</button>
          <button class="icon-btn" aria-label={t("playlist.delete")} onclick={remove}><Icon name="trash" size={17} /></button>
        </div>
      </div>
    </div>
    {#if tracks.length}
      <TrackList
        {tracks}
        showCover
        reorder="playlist:{id}"
        onreorder={move}
        extraMenu={(i) => [
          {
            label: t("playlist.removeFrom"),
            danger: true,
            action: async () => {
              await api.removeFromPlaylist(id, i);
              await load();
              library.loadPlaylists();
              toast(t("toast.removed"));
            },
          },
        ]}
      />
    {:else}
      <div class="empty"><p>{t("playlist.empty")}</p></div>
    {/if}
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
  }
  .facts {
    color: var(--text-2);
  }
  .buttons {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 16px;
  }
  .btn:disabled {
    opacity: 0.5;
    pointer-events: none;
  }
</style>
