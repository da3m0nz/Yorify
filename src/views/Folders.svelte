<script lang="ts">
  import { api, type Group, type Track } from "../lib/api";
  import { count, t } from "../lib/i18n.svelte";
  import { library, nav, openMenu, player } from "../lib/state.svelte";
  import Cover from "../components/Cover.svelte";
  import FolderArt from "../components/FolderArt.svelte";
  import Icon from "../components/Icon.svelte";
  import TrackList from "../components/TrackList.svelte";

  let { dir }: { dir: string } = $props();
  let folders = $state<Group[]>([]);
  let tracks = $state<Track[]>([]);
  let roots = $state<string[]>([]);

  $effect(() => {
    library.version;
    api.folder(dir).then((f) => {
      folders = f.folders;
      tracks = f.tracks;
    });
    api.folders().then((r) => (roots = r));
  });

  const sep = $derived(dir.includes("\\") && !dir.includes("/") ? "\\" : "/");
  const child = (name: string) => (dir.endsWith(sep) ? dir + name : dir + sep + name);
  // Breadcrumbs start at the library folder that holds this one.
  const crumbs = $derived.by(() => {
    if (!dir) return [];
    const root = roots.filter((r) => dir === r || dir.startsWith(r + sep)).sort((a, b) => b.length - a.length)[0] ?? dir;
    const out = [{ label: root.split(/[\\/]/).filter(Boolean).pop() ?? root, path: root }];
    let path = root;
    for (const part of dir.slice(root.length).split(/[\\/]/).filter(Boolean)) {
      path = path + sep + part;
      out.push({ label: part, path });
    }
    return out;
  });

  const pathOf = (f: Group) => (dir ? child(f.key) : f.key);
  // Sub-folders shown as playlists in the sidebar, like Spotify (for a folder that
  // holds one folder per playlist).
  const shown = $derived(!!dir && library.playlistFolders.includes(dir));
  function tileMenu(e: MouseEvent, f: Group) {
    const path = pathOf(f);
    openMenu(e, [
      { label: t("action.play"), action: async () => player.playTracks(await api.folderTracks(path)) },
      { label: t("action.shuffle"), action: async () => player.playTracks(await api.folderTracks(path), 0, true) },
      {
        label: library.playlistFolders.includes(path) ? t("folders.hideFromPlaylists") : t("folders.showInPlaylists"),
        action: () => library.togglePlaylistFolder(path),
      },
      { label: t("folders.showFiles"), action: () => api.openFolder(path) },
    ]);
  }
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>{t("nav.folders")}</h1>
      {#if crumbs.length}
        <nav class="crumbs" aria-label={t("nav.folders")}>
          <button class="link" onclick={() => nav.go({ name: "folders", dir: "" })}>{t("nav.folders")}</button>
          {#each crumbs as c}
            <Icon name="chev-right" size={14} />
            <button class="link" dir="auto" onclick={() => nav.go({ name: "folders", dir: c.path })}>{c.label}</button>
          {/each}
        </nav>
      {/if}
    </div>
    <div class="actions">
      {#if dir && folders.length}
        <button class="btn" aria-pressed={shown} class:on={shown} onclick={() => library.togglePlaylistFolder(dir)} title={t("folders.showInPlaylistsText")}>
          <Icon name="list" size={16} /> {shown ? t("folders.hideFromPlaylists") : t("folders.showInPlaylists")}
        </button>
      {/if}
      {#if tracks.length}
        <button class="btn primary" onclick={() => player.playTracks(tracks)}><Icon name="play" size={16} /> {t("action.play")}</button>
      {/if}
    </div>
  </div>
  {#if folders.length && dir}
    <!-- Folders inside a folder: cards with their own picture or a 2×2 of their albums. -->
    <div class="cards">
      {#each folders as f (f.key)}
        <button class="card" onclick={() => nav.go({ name: "folders", dir: pathOf(f) })} oncontextmenu={(e) => tileMenu(e, f)}>
          <FolderArt covers={f.covers ?? []} art={f.art ?? null} title={f.key} shadow />
          <span class="card-name ellipsis" dir="auto"><bdi>{f.key}</bdi></span>
          {#if f.track_count}<span class="n">{count(f.track_count, "song")}</span>{/if}
        </button>
      {/each}
    </div>
  {:else if folders.length}
    <div class="folders">
      {#each folders as f (f.key)}
        <button class="folder" title={dir ? undefined : f.key} onclick={() => nav.go({ name: "folders", dir: pathOf(f) })} oncontextmenu={(e) => tileMenu(e, f)}>
          {#if f.cover_album_id != null}
            <span class="thumb"><Cover id={f.cover_album_id} size="32px" radius="6px" /></span>
          {:else}
            <span class="thumb icon"><Icon name="folder" size={18} /></span>
          {/if}
          <span class="ellipsis"><bdi>{dir ? f.key : (f.key.split(/[\\/]/).filter(Boolean).pop() ?? f.key)}</bdi></span>
          {#if f.track_count}<span class="n">{count(f.track_count, "song")}</span>{/if}
        </button>
      {/each}
    </div>
  {/if}
  {#if tracks.length}
    <TrackList {tracks} showCover />
  {:else if dir && !folders.length}
    <div class="empty"><p>{t("folders.empty")}</p></div>
  {:else if !dir && !folders.length}
    <div class="empty">
      <p>{t("folders.none")}</p>
      <button class="btn primary" onclick={() => nav.go({ name: "settings" })}>{t("settings.addFolder")}</button>
    </div>
  {/if}
  <div style="height:48px"></div>
</div>

<style>
  .crumbs {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    margin-top: 8px;
    color: var(--text-2);
    font-size: 13px;
  }
  .folders {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
    gap: 8px;
    padding: 0 32px 16px;
  }
  .folder {
    display: flex;
    align-items: center;
    gap: 12px;
    height: 48px;
    padding: 0 8px;
    border-radius: var(--radius-sm);
    background: var(--bg-hover);
    color: var(--text-2);
    text-align: start;
    min-width: 0;
  }
  .actions {
    display: flex;
    gap: 8px;
  }
  .btn.on {
    background: var(--bg-active);
    box-shadow: inset 0 0 0 1.5px var(--accent);
  }
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(168px, 1fr));
    gap: 24px 20px;
    padding: 0 32px 24px;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    padding: 0;
    border: 0;
    background: none;
    color: var(--text);
    text-align: start;
    cursor: pointer;
    font: inherit;
  }
  .card :global(.box),
  .card :global(.cover) {
    margin-bottom: 8px;
    transition: transform 0.2s ease;
  }
  .card:hover :global(.box),
  .card:hover :global(.cover) {
    transform: scale(1.02);
  }
  @media (prefers-reduced-motion: reduce) {
    .card:hover :global(.box),
    .card:hover :global(.cover) {
      transform: none;
    }
  }
  .card:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 4px;
    border-radius: var(--radius);
  }
  .card-name {
    font-size: 14px;
    font-weight: 600;
  }
  .thumb {
    flex-shrink: 0;
    width: 32px;
    height: 32px;
  }
  .thumb.icon {
    display: grid;
    place-items: center;
  }
  .folder:hover {
    background: var(--bg-active);
  }
  .folder span:not(.n):not(.thumb) {
    flex: 1;
    min-width: 0;
    color: var(--text);
  }
  .n {
    font-size: 12px;
    color: var(--text-3);
  }
</style>
