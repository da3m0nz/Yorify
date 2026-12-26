<script lang="ts">
  import { save } from "@tauri-apps/plugin-dialog";
  import { api, type Track } from "../lib/api";
  import { longDuration } from "../lib/format";
  import { count, t, sep } from "../lib/i18n.svelte";
  import { ask, confirmAction, library, modal, nav, player, toast } from "../lib/state.svelte";
  import Cover from "../components/Cover.svelte";
  import Icon from "../components/Icon.svelte";
  import TrackList from "../components/TrackList.svelte";

  let { id }: { id: number } = $props();
  let tracks = $state<Track[]>([]);
  const pl = $derived(library.playlists.find((p) => p.id === id));
  // A 2×2 mosaic of the first distinct album covers.
  const mosaic = $derived([...new Map(tracks.filter((tr) => tr.has_cover).map((tr) => [tr.album_id, tr])).values()].slice(0, 4));

  const load = () => api.playlistTracks(id).then((t) => (tracks = t));

  // The page takes the colour of the first album with artwork.
  const tint = localStorage.getItem("tintNow") !== "0";
  let color = $state<string | null>(null);
  $effect(() => {
    const first = mosaic[0]?.album_id;
    if (!tint || first == null) return void (color = null);
    api.album(first).then((d) => (color = d?.album.color ?? null));
  });

  // Tabs: the playlists opened lately, as in AIMP, to switch between them quickly.
  let tabs = $state<number[]>(JSON.parse(localStorage.getItem("playlistTabs") || "[]"));
  $effect(() => {
    const known = new Set(library.playlists.map((p) => p.id));
    let next = tabs.filter((x) => known.has(x) || !library.playlists.length);
    if (!next.includes(id)) next = [...next, id].slice(-8);
    if (next.join() !== tabs.join()) {
      tabs = next;
      localStorage.setItem("playlistTabs", JSON.stringify(next));
    }
  });
  function closeTab(x: number) {
    const i = tabs.indexOf(x);
    tabs = tabs.filter((y) => y !== x);
    localStorage.setItem("playlistTabs", JSON.stringify(tabs));
    if (x === id) {
      const to = tabs[Math.max(0, i - 1)];
      nav.replace(to != null ? { name: "playlist", id: to } : { name: "home" });
    }
  }

  let grouped = $state(false);
  $effect(() => {
    grouped = localStorage.getItem(`playlistGroup:${id}`) === "1";
  });
  function toggleGroup() {
    grouped = !grouped;
    localStorage.setItem(`playlistGroup:${id}`, grouped ? "1" : "0");
  }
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
    const path = await save({
      defaultPath: `${pl.name}.m3u8`,
      filters: [
        { name: "M3U", extensions: ["m3u8", "m3u"] },
        { name: "PLS", extensions: ["pls"] },
        { name: "XSPF", extensions: ["xspf"] },
      ],
    });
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

<div class="page" class:tinted={!!color} style={color ? `--c:${color}` : undefined}>
  {#if tabs.length > 1}
    <div class="tabs" role="tablist" aria-label={t("nav.playlists")}>
      {#each tabs as x (x)}
        {@const p = library.playlists.find((q) => q.id === x)}
        {#if p}
          <div class="tab" class:on={x === id}>
            <button role="tab" aria-selected={x === id} class="ellipsis" onclick={() => nav.replace({ name: "playlist", id: x })}><bdi>{p.name}</bdi></button>
            <button class="x" aria-label={t("playlist.closeTab")} onclick={() => closeTab(x)}><Icon name="close" size={12} /></button>
          </div>
        {/if}
      {/each}
    </div>
  {/if}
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
        <div class="kind">{pl.smart ? t("kind.smartPlaylist") : t("kind.playlist")}</div>
        <h1><bdi>{pl.name}</bdi></h1>
        <div class="facts">{count(tracks.length, "song")}{sep()}{longDuration(tracks.reduce((n, tr) => n + tr.duration_ms, 0))}</div>
        <div class="buttons">
          <button class="btn primary" disabled={!tracks.length} onclick={() => player.playTracks(tracks)}><Icon name="play" size={16} /> {t("action.play")}</button>
          <button class="btn" disabled={!tracks.length} onclick={() => player.playTracks(tracks, 0, true)}><Icon name="shuffle" size={16} /> {t("action.shuffle")}</button>
          {#if pl.smart}<button class="btn" onclick={() => (modal.smart = id)}>{t("smart.edit")}</button>{/if}
          <button class="btn" onclick={rename}>{t("action.rename")}</button>
          <button class="btn" aria-pressed={grouped} class:on={grouped} onclick={toggleGroup}>{t("playlist.group")}</button>
          <button class="btn" disabled={!tracks.length} onclick={exportM3u}>{t("playlists.export")}</button>
          <button class="icon-btn" aria-label={t("playlist.delete")} onclick={remove}><Icon name="trash" size={17} /></button>
        </div>
      </div>
    </div>
    {#if tracks.length}
      <TrackList
        {tracks}
        showCover={!grouped}
        groupAlbums={grouped}
        reorder={pl.smart ? undefined : `playlist:${id}`}
        onreorder={move}
        extraMenu={(i) => pl.smart ? [] : [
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
  .tabs {
    display: flex;
    gap: 4px;
    padding: 12px 32px 0;
    overflow-x: auto;
  }
  .tab {
    display: flex;
    align-items: center;
    max-width: 200px;
    height: 30px;
    padding-inline: 12px 4px;
    border-radius: 15px;
    background: var(--bg-active);
    color: var(--text-2);
    font-size: 13px;
  }
  .tab.on {
    background: var(--accent);
    color: var(--on-accent);
  }
  .tab > button:first-child {
    min-width: 0;
  }
  .x {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    margin-inline-start: 4px;
    border-radius: 50%;
    color: inherit;
    opacity: 0.7;
  }
  .x:hover {
    opacity: 1;
    background: rgba(127, 127, 127, 0.2);
  }
  .btn.on {
    background: var(--bg-active);
    box-shadow: inset 0 0 0 1.5px var(--accent);
  }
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
