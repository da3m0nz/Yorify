<script lang="ts">
  import { api, type Album } from "../lib/api";
  import { name, t } from "../lib/i18n.svelte";
  import { artworkItems, nav, openArtwork, openMenu, openTagEditor, player, toast, modal } from "../lib/state.svelte";
  import Cover from "./Cover.svelte";
  import Icon from "./Icon.svelte";

  let { album, showArtist = true }: { album: Album; showArtist?: boolean } = $props();

  async function play(e: MouseEvent, shuffle = false) {
    e.stopPropagation();
    const d = await api.album(album.id);
    if (d) player.playTracks(d.tracks, 0, shuffle);
  }
  async function enqueue(next: boolean) {
    const d = await api.album(album.id);
    if (d) {
      await api.enqueue(d.tracks.map((t) => t.id), next);
      toast(next ? t("toast.playingNext") : t("toast.addedToQueue"));
    }
  }
  const menuItems = () => [
    { label: t("action.play"), action: () => play(new MouseEvent("click")) },
    { label: t("action.shuffle"), action: () => play(new MouseEvent("click"), true) },
    { label: t("action.playNext"), action: () => enqueue(true) },
    { label: t("action.addToQueue"), action: () => enqueue(false) },
    { label: "", separator: true },
    { label: t("action.goToArtist"), action: () => nav.go({ name: "artist", artist: album.artist }) },
    { label: "", separator: true },
    {
      label: t("action.editTags"),
      action: async () => {
        const d = await api.album(album.id);
        if (d) openTagEditor(d.tracks.map((x) => x.id));
      },
    },
    { label: t("action.findArtwork"), action: () => openArtwork(album.id, album.title) },
    {
      label: t("artFiles.menu"),
      submenu: artworkItems(async () => (await api.album(album.id))?.tracks.map((x) => x.id) ?? [], album.track_count),
    },
    {
      label: t("action.convert"),
      action: async () => {
        const d = await api.album(album.id);
        if (d) modal.convert = d.tracks.map((x) => x.id);
      },
    },
  ];
</script>

<div
  class="card"
  role="button"
  tabindex="0"
  onclick={() => nav.go({ name: "album", id: album.id })}
  onkeydown={(e) => e.key === "Enter" && nav.go({ name: "album", id: album.id })}
  oncontextmenu={(e) => openMenu(e, menuItems())}
>
  <div class="art">
    <Cover id={album.id} has={album.has_cover} title={album.title} shadow />
    <button class="play" aria-label="{t('action.play')}: {album.title}" onclick={(e) => play(e)}><Icon name="play" size={20} /></button>
  </div>
  <div class="title ellipsis" title={album.title}><bdi>{name(album.title)}</bdi></div>
  {#if showArtist}
    <div class="artist ellipsis">
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <span
        class="link"
        onclick={(e) => {
          e.stopPropagation();
          nav.go({ name: "artist", artist: album.artist });
        }}><bdi>{name(album.artist)}</bdi></span
      >
    </div>
  {:else if album.year}
    <div class="artist tabular">{String(album.year)}</div>
  {/if}
</div>

<style>
  .card {
    outline: none;
    min-width: 0;
  }
  .art {
    position: relative;
  }
  .play {
    position: absolute;
    inset-inline-end: 8px;
    bottom: 8px;
    width: 42px;
    height: 42px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    padding-inline-start: 2px;
    background: var(--accent);
    color: var(--on-accent);
    box-shadow: var(--shadow);
    opacity: 0;
    transform: translateY(6px) scale(0.9);
    transition: opacity 0.15s ease-out, transform 0.15s ease-out;
  }
  .card:hover .play,
  .card:focus-visible .play {
    opacity: 1;
    transform: none;
  }
  .play:hover {
    transform: scale(1.06) !important;
  }
  .title {
    margin-top: 10px;
    font-weight: 600;
    font-size: 14px;
  }
  .artist {
    color: var(--text-2);
    font-size: 13px;
    margin-top: 1px;
  }
</style>
