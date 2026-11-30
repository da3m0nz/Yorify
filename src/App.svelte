<script lang="ts">
  import { onMount } from "svelte";
  import { applyLang, t } from "./lib/i18n.svelte";
  import { library, nav, panel, player, toasts } from "./lib/state.svelte";
  import "./lib/theme.svelte";
  import ContextMenu from "./components/ContextMenu.svelte";
  import Dialog from "./components/Dialog.svelte";
  import PlayerBar from "./components/PlayerBar.svelte";
  import QueuePanel from "./components/QueuePanel.svelte";
  import LyricsPanel from "./components/LyricsPanel.svelte";
  import EqPanel from "./components/EqPanel.svelte";
  import Sidebar from "./components/Sidebar.svelte";
  import Albums from "./views/Albums.svelte";
  import AlbumView from "./views/AlbumView.svelte";
  import Artists from "./views/Artists.svelte";
  import ArtistView from "./views/ArtistView.svelte";
  import Favorites from "./views/Favorites.svelte";
  import Home from "./views/Home.svelte";
  import PlaylistView from "./views/PlaylistView.svelte";
  import Search from "./views/Search.svelte";
  import Settings from "./views/Settings.svelte";
  import Songs from "./views/Songs.svelte";

  let sidebar: ReturnType<typeof Sidebar>;

  applyLang();
  onMount(() => {
    player.init();
    library.init();
  });

  // Rebuilt per route so each page starts scrolled to the top.
  const routeKey = $derived(JSON.stringify(nav.current));

  function onKey(e: KeyboardEvent) {
    const typing = (e.target as HTMLElement)?.closest("input, textarea, select");
    const mod = e.metaKey || e.ctrlKey;
    if (mod && e.key.toLowerCase() === "f") {
      e.preventDefault();
      sidebar.focusSearch();
    } else if (typing) {
      return;
    } else if (e.code === "Space") {
      e.preventDefault();
      player.toggle();
    } else if (mod && e.key === "ArrowRight") player.next();
    else if (mod && e.key === "ArrowLeft") player.prev();
    else if (mod && e.key === "ArrowUp") {
      e.preventDefault();
      player.setVolume(Math.min(1, player.s.volume + 0.05));
    } else if (mod && e.key === "ArrowDown") {
      e.preventDefault();
      player.setVolume(Math.max(0, player.s.volume - 0.05));
    } else if (e.shiftKey && e.key === "ArrowRight") player.seek(Math.min(player.s.duration_ms, player.position + 10000));
    else if (e.shiftKey && e.key === "ArrowLeft") player.seek(Math.max(0, player.position - 10000));
    else if (e.altKey && e.key === "ArrowLeft") nav.back();
    else if (e.key === "Backspace" && nav.canBack) nav.back();
  }
</script>

<svelte:window onkeydown={onKey} oncontextmenu={(e) => e.preventDefault()} onmouseup={(e) => {
  // Mouse back/forward buttons.
  if (e.button === 3) nav.back();
  if (e.button === 4) nav.forward();
}} />

<div class="app">
  <div class="body">
    <Sidebar bind:this={sidebar} />
    <main>
      {#key routeKey}
        {@const r = nav.current}
        {#if r.name === "home"}<Home />
        {:else if r.name === "albums"}<Albums />
        {:else if r.name === "album"}<AlbumView id={r.id} />
        {:else if r.name === "artists"}<Artists />
        {:else if r.name === "artist"}<ArtistView artist={r.artist} />
        {:else if r.name === "songs"}<Songs />
        {:else if r.name === "search"}<Search q={r.q} />
        {:else if r.name === "playlist"}<PlaylistView id={r.id} />
        {:else if r.name === "favorites"}<Favorites />
        {:else if r.name === "settings"}<Settings />
        {/if}
      {/key}
      <div class="drag-strip" data-tauri-drag-region></div>
    </main>
    {#if panel.open === "queue"}<QueuePanel />
    {:else if panel.open === "lyrics"}<LyricsPanel />
    {:else if panel.open === "eq"}<EqPanel />
    {/if}
  </div>
  <PlayerBar />
</div>

<ContextMenu />
<Dialog />

<div class="toasts" role="status" aria-live="polite">
  {#each toasts.list as t (t.id)}
    <div class="toast">{t.text}</div>
  {/each}
</div>

{#if player.s.error && !player.s.playing}
  <div class="error" role="alert" title={player.s.error}>{t("player.error", { error: player.s.error })}</div>
{/if}

<style>
  .app {
    display: flex;
    flex-direction: column;
    height: 100%;
  }
  .body {
    flex: 1;
    display: flex;
    min-height: 0;
  }
  main {
    position: relative;
    flex: 1;
    min-width: 0;
    height: 100%;
  }
  .drag-strip {
    position: absolute;
    top: 0;
    left: 0;
    inset-inline-end: 16px;
    height: 32px;
  }
  .toasts {
    position: fixed;
    bottom: calc(var(--player-h) + 16px);
    left: 50%;
    transform: translateX(-50%);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    z-index: var(--z-toast);
    pointer-events: none;
  }
  .toast {
    padding: 8px 16px;
    border-radius: 999px;
    background: var(--text);
    color: var(--bg);
    box-shadow: var(--shadow);
    font-size: 13px;
    font-weight: 500;
    animation: fade-in 0.2s ease-out;
  }
  .error {
    position: fixed;
    top: 16px;
    inset-inline-end: 16px;
    max-width: 440px;
    padding: 8px 16px;
    border-radius: var(--radius-sm);
    background: var(--coral-deep);
    color: #fff;
    font-size: 13px;
    z-index: var(--z-toast);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
