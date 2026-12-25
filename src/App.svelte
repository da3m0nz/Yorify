<script lang="ts">
  import { followBackups } from "./lib/backup";
  import { appAction, keyState, loadKeys, runAction } from "./lib/keys.svelte";
  import { listen } from "@tauri-apps/api/event";
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { loadSkins } from "./lib/skins.svelte";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { api } from "./lib/api";
  import { name, t } from "./lib/i18n.svelte";
  import { checkForUpdate, drag, followUpdates, library, modal, nav, panel, player, toast, toasts } from "./lib/state.svelte";
  import ArtworkPicker from "./components/ArtworkPicker.svelte";
  import { pluginFrame, plugins, pluginUrl, startPlugins } from "./lib/plugins.svelte";
  import TagEditor from "./components/TagEditor.svelte";
  import Folders from "./views/Folders.svelte";
  import FolderList from "./views/FolderList.svelte";
  import MixView from "./views/MixView.svelte";
  import Genres from "./views/Genres.svelte";
  import GroupView from "./views/GroupView.svelte";
  import MiniPlayer from "./views/MiniPlayer.svelte";
  import Popup from "./views/Popup.svelte";
  import NowPlaying from "./views/NowPlaying.svelte";
  import SmartView from "./views/SmartView.svelte";
  import { theme } from "./lib/theme.svelte";
  import { coverUrl } from "./lib/covers.svelte";
  import ContextMenu from "./components/ContextMenu.svelte";
  import Dialog from "./components/Dialog.svelte";
  import PlayerBar from "./components/PlayerBar.svelte";
  import TopBar from "./components/TopBar.svelte";
  import { followNowPlaying } from "./lib/nowplaying.svelte";
  import { compact, layout } from "./lib/layout.svelte";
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
  import Tools from "./views/Tools.svelte";
  import Stats from "./views/Stats.svelte";
  import Wrapped from "./components/Wrapped.svelte";
  import Browse from "./views/Browse.svelte";
  import Organize from "./components/Organize.svelte";
  import LyricsEditor from "./components/LyricsEditor.svelte";
  import Convert from "./components/Convert.svelte";
  import SmartEditor from "./components/SmartEditor.svelte";
  import Bookmarks from "./components/Bookmarks.svelte";
  import ChapterEditor from "./components/ChapterEditor.svelte";
  import Scheduler from "./components/Scheduler.svelte";
  import Songs from "./views/Songs.svelte";
  import Visualizer from "./components/Visualizer.svelte";
  import Palette from "./components/Palette.svelte";
  import WhatsNew from "./components/WhatsNew.svelte";
  import Onboarding from "./components/Onboarding.svelte";
  import ShareCard from "./components/ShareCard.svelte";
  import RecapCard from "./components/RecapCard.svelte";
  import { showWhatsNewOnce } from "./lib/whatsnew";
  import AudioCd from "./views/AudioCd.svelte";
  import Edge from "./views/Edge.svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";

  let sidebar = $state<ReturnType<typeof Sidebar>>();
  // Waveform and artwork colour of the playing song, for every player surface.
  followNowPlaying();

  // The mini player is the same app in a small always-on-top window.
  const mini = location.hash === "#mini";
  // The track-change popup (popup.rs) is a tiny window of its own.
  const popup = location.hash === "#popup";
  // The edge bar (edge.rs) is one too.
  const edge = location.hash === "#edge";

  let dropping = $state(false);
  /** Plays dropped or opened songs; folders are added to the library. */
  async function openPaths(paths: string[]) {
    const r = await api.addPaths(paths);
    if (r.folders) {
      library.hasFolders = true;
      toast(t("toast.addedFolders", { n: r.folders }));
    }
    if (r.track_ids.length) {
      player.playIds(r.track_ids);
      toast(t("toast.playingDropped"));
    }
    library.version++;
  }
  onMount(() => {
    // The chosen skin, in the main window and the mini player.
    loadSkins();
    player.init();
    if (mini || popup || edge) return;
    startPlugins();
    followBackups();
    library.init();
    // New versions download by themselves (see updates.rs); show when one is ready.
    followUpdates();
    showWhatsNewOnce();
    // First run: name and music folder. Libraries from before 1.6 are already set up.
    Promise.all([api.appSettings(), api.folders()]).then(([s, folders]) => {
      if (s.onboarded) return;
      if (folders.length) api.setAppSettings({ ...s, onboarded: true });
      else modal.onboarding = true;
    });
    // Look for a new version quietly, a little after start.
    const timer = setTimeout(() => checkForUpdate(true), 8000);
    // Music and folders dropped onto the window from the system.
    const unlisten = getCurrentWebview().onDragDropEvent(async (e) => {
      if (e.payload.type === "over" || e.payload.type === "enter") dropping = true;
      else if (e.payload.type === "leave") dropping = false;
      else if (e.payload.type === "drop") {
        dropping = false;
        await openPaths(e.payload.paths);
      }
    });
    // Songs and folders given on the command line, now or by a later launch (cli.rs).
    const takeCli = () => invoke<string[]>("take_cli_paths").then((p) => { if (p.length) openPaths(p); });
    takeCli();
    const unlistenCli = listen("cli-open", takeCli);
    return () => {
      clearTimeout(timer);
      unlisten.then((f) => f());
      unlistenCli.then((f) => f());
    };
  });

  // Keep the tray / menu bar menu and tooltip in step with the song and language.
  $effect(() => {
    if (mini || popup || edge) return;
    const tr = player.track;
    const text = tr ? `${tr.title} — ${name(tr.artist)}` : "";
    api
      .updateTray(text, player.s.playing, {
        show: t("tray.show"),
        play: t("action.play"),
        pause: t("action.pause"),
        next: t("player.next"),
        prev: t("player.previous"),
        mini: t("tray.mini"),
        quit: t("tray.quit"),
      })
      .catch(() => {});
  });

  // Rebuilt per route so each page starts scrolled to the top.
  // Typing a search changes the route; keep the same page so the search box keeps focus.
  const routeKey = $derived(nav.current.name === "search" ? "search" : JSON.stringify(nav.current));

  function onKey(e: KeyboardEvent) {
    if (popup || edge) return;
    if (mini) {
      if (e.code === "Space") {
        e.preventDefault();
        player.toggle();
      }
      return;
    }
    if (keyState.recording) return;
    if (fullFromEdge && e.key === "Escape") {
      fullFromEdge = false;
      getCurrentWindow().setFullscreen(false).catch(() => {});
      return;
    }
    const typing = (e.target as HTMLElement)?.closest("input, textarea, select");
    const action = appAction(e);
    if (action === "search") {
      e.preventDefault();
      sidebar?.focusSearch();
    } else if (action === "palette") {
      e.preventDefault();
      runAction(action);
    } else if (typing) {
      return;
    } else if (action) {
      e.preventDefault();
      runAction(action);
    } else if (e.altKey && e.key === "ArrowLeft") nav.back();
    else if (e.key === "Backspace" && nav.canBack) nav.back();
  }

  // Keys set in Settings; system-wide keys that need the window arrive as "shortcut".
  // The edge bar's arrow opens Now Playing in full screen; Escape leaves full screen.
  let fullFromEdge = false;
  if (!mini && !popup && !edge) {
    loadKeys();
    listen<string>("shortcut", (e) => runAction(e.payload));
    listen("open-now", () => {
      fullFromEdge = true;
      nav.go({ name: "now" });
    });
    listen("new-releases", () => toast(t("toast.newReleases")));
  }
</script>

<svelte:window onkeydown={onKey} oncontextmenu={(e) => e.preventDefault()} onmouseup={(e) => {
  // Mouse back/forward buttons.
  if (mini || popup || edge) return;
  if (e.button === 3) nav.back();
  if (e.button === 4) nav.forward();
}} />

{#if mini}
  <MiniPlayer />
{:else if popup}
  <Popup />
{:else if edge}
  <Edge />
{:else}

{#if theme.style === "glass"}
  <!-- Glass theme: the artwork of the song that is playing, blurred, behind everything. -->
  <div class="app-backdrop" aria-hidden="true">
    {#if player.track?.has_cover}
      {#key player.track.album_id}<img src={coverUrl(player.track.album_id)} alt="" />{/key}
    {/if}
  </div>
{/if}

<div class="app" class:floating={layout.player === "floating"} class:top={layout.player === "top"} class:compact={compact()}>
  <div class="body">
    <Sidebar bind:this={sidebar} />
    <div class="column">
      {#if layout.player === "top"}<TopBar />{/if}
      <div class="row">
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
            {:else if r.name === "tools"}<Tools />
            {:else if r.name === "stats"}<Stats />
            {:else if r.name === "browse"}<Browse />
            {:else if r.name === "genres"}<Genres />
            {:else if r.name === "group"}<GroupView kind={r.kind} key={r.key} />
            {:else if r.name === "folders"}<Folders dir={r.dir} />
            {:else if r.name === "folderlist"}<FolderList dir={r.dir} />
            {:else if r.name === "smart"}<SmartView id={r.id} />
            {:else if r.name === "now"}<NowPlaying />
            {:else if r.name === "cd"}<AudioCd />
            {:else if r.name === "mix"}<MixView id={r.id} />
            {/if}
          {/key}
          <!-- Plugins stay loaded once opened, so their sound goes on while you browse. -->
          {#each plugins.opened as id (id)}
            {@const p = plugins.list.find((x) => x.id === id)}
            {#if p?.installed}
              <iframe
                class="plugin-frame"
                class:shown={nav.current.name === "plugin" && nav.current.id === id}
                title={p.name}
                src={pluginUrl(p)}
                allow="autoplay; encrypted-media; picture-in-picture; fullscreen"
                use:pluginFrame={id}
              ></iframe>
            {/if}
          {/each}
          {#if layout.player !== "top"}<div class="drag-strip" data-tauri-drag-region></div>{/if}
          {#if layout.player === "floating"}<PlayerBar floating />{/if}
        </main>
        {#if panel.open === "queue"}<QueuePanel />
        {:else if panel.open === "lyrics"}<LyricsPanel />
        {:else if panel.open === "eq"}<EqPanel />
        {/if}
      </div>
    </div>
  </div>
  {#if layout.player === "bottom"}<PlayerBar />{/if}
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

{#if modal.tags}{#key modal.tags}<TagEditor ids={modal.tags} />{/key}{/if}
{#if modal.lyrics != null}{#key modal.lyrics}<LyricsEditor id={modal.lyrics} />{/key}{/if}
{#if modal.convert}{#key modal.convert}<Convert ids={modal.convert} />{/key}{/if}
{#if modal.smart != null}{#key modal.smart}<SmartEditor id={modal.smart} />{/key}{/if}
{#if modal.bookmarks}<Bookmarks />{/if}
{#if modal.visualizer}<Visualizer />{/if}
{#if modal.wrapped}<Wrapped year={modal.wrapped} />{/if}
{#if modal.palette}<Palette />{/if}
{#if modal.share}{#key modal.share}<ShareCard trackId={modal.share.trackId} lines={modal.share.lines} />{/key}{/if}
{#if modal.recap}{#key modal.recap}<RecapCard period={modal.recap} />{/key}{/if}
{#if modal.onboarding}<Onboarding />{/if}
{#if modal.whatsNew != null}<WhatsNew version={modal.whatsNew} />{/if}
{#if modal.schedule}<Scheduler />{/if}
{#if modal.chapters != null}{#key modal.chapters}<ChapterEditor id={modal.chapters} />{/key}{/if}
{#if modal.organize}{#key modal.organize}<Organize ids={modal.organize} />{/key}{/if}
{#if modal.artwork}{#key modal.artwork}<ArtworkPicker albumId={modal.artwork.albumId} title={modal.artwork.title} />{/key}{/if}

{#if drag.active}
  <div class="ghost" style="transform:translate({drag.x + 12}px,{drag.y + 12}px)" dir="auto">{drag.label}</div>
{/if}
{#if dropping}
  <div class="dropzone" aria-hidden="true"><div class="drop-msg">{t("drop.hint")}</div></div>
{/if}
{/if}

<style>
  .app {
    position: relative;
    display: flex;
    flex-direction: column;
    height: 100%;
  }
  .body {
    flex: 1;
    display: flex;
    min-height: 0;
  }
  .column {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    container: column / inline-size;
  }
  .row {
    flex: 1;
    min-height: 0;
    display: flex;
  }
  main {
    position: relative;
    flex: 1;
    min-width: 0;
    height: 100%;
    container: main / inline-size;
  }
  .plugin-frame {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    border: 0;
    background: transparent;
    /* Hidden, not removed, on other pages: the radio keeps playing. */
    visibility: hidden;
    pointer-events: none;
  }
  .plugin-frame.shown {
    visibility: visible;
    pointer-events: auto;
  }
  .app.floating .plugin-frame {
    bottom: calc(72px + 24px);
  }
  /* The player is at the top: nothing to keep clear at the bottom. */
  .app.top {
    --player-h: 0px;
  }
  /* Room under the last rows, so the floating bar never hides them. */
  .app.floating {
    --player-h: 104px;
  }
  .app.floating main :global(.page) {
    padding-bottom: 104px;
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
  .ghost {
    position: fixed;
    top: 0;
    left: 0;
    z-index: var(--z-toast);
    max-width: 280px;
    padding: 6px 12px;
    border-radius: 8px;
    background: var(--accent);
    color: var(--on-accent);
    font-size: 13px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    pointer-events: none;
    box-shadow: var(--shadow);
  }
  .dropzone {
    position: fixed;
    inset: 8px;
    z-index: var(--z-dialog);
    display: grid;
    place-items: center;
    border: 2px dashed var(--accent);
    border-radius: var(--radius-lg);
    background: color-mix(in srgb, var(--bg) 70%, transparent);
    pointer-events: none;
  }
  .drop-msg {
    padding: 12px 20px;
    border-radius: var(--radius);
    background: var(--bg-elev);
    font-weight: 600;
    box-shadow: var(--shadow);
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
