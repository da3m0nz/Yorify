<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { api, SMART } from "../lib/api";
  import { num, t, type Key } from "../lib/i18n.svelte";
  import { ask, confirmAction, conversion, drag, library, modal, nav, openMenu, restartToUpdate, toast, updates, type Route } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";
  import FolderArt from "./FolderArt.svelte";
  import { compact } from "../lib/layout.svelte";
  import { loadProfiles, newProfile, profiles, switchProfile } from "../lib/profiles.svelte";
  import { inSidebar, openPlugin } from "../lib/plugins.svelte";

  loadProfiles();

  let q = $state("");
  let input = $state<HTMLInputElement>();

  type Item = { key: Key; icon: string; route: Route };
  // Grouped like a library: places to start, then the music itself.
  // Audio CD shows up when the computer has a CD drive.
  let hasDrive = $state(false);
  api.cdDrives().then((d) => (hasDrive = d.length > 0)).catch(() => {});
  const sections: { title: Key | null; items: Item[] }[] = $derived([
    {
      title: null,
      items: [
        { key: "nav.home", icon: "home", route: { name: "home" } },
        { key: "nav.browse", icon: "tree", route: { name: "browse" } },
        { key: "nav.stats", icon: "stats", route: { name: "stats" } },
        ...(hasDrive ? [{ key: "nav.cd" as Key, icon: "disc", route: { name: "cd" } as Route }] : []),
      ],
    },
    {
      title: "nav.library",
      items: [
        { key: "nav.albums", icon: "album", route: { name: "albums" } },
        { key: "nav.artists", icon: "artist", route: { name: "artists" } },
        { key: "nav.songs", icon: "song", route: { name: "songs" } },
        { key: "nav.genres", icon: "list", route: { name: "genres" } },
        { key: "nav.folders", icon: "folder", route: { name: "folders", dir: "" } },
        { key: "nav.favorites", icon: "heart", route: { name: "favorites" } },
      ],
    },
  ]);

  const isActive = (r: Route) => {
    const c = nav.current;
    if (r.name === "albums") return c.name === "albums" || c.name === "album";
    if (r.name === "artists") return c.name === "artists" || c.name === "artist";
    if (r.name === "genres") return c.name === "genres" || c.name === "group";
    if (r.name === "folders") return c.name === "folders";
    return c.name === r.name;
  };

  function onSearch() {
    if (q.trim()) nav.go({ name: "search", q });
    else if (nav.current.name === "search") nav.back();
  }

  export function focusSearch() {
    if (!input) {
      nav.go({ name: "search", q: nav.current.name === "search" ? nav.current.q : "" });
      setTimeout(() => document.getElementById("page-search")?.focus(), 50);
      return;
    }
    input?.focus();
    input?.select();
  }

  $effect(() => {
    if (nav.current.name !== "search") q = "";
  });

  async function importPlaylist() {
    const p = await open({ multiple: false, filters: [{ name: t("playlists.files"), extensions: ["m3u", "m3u8", "pls", "xspf"] }] });
    if (typeof p !== "string") return;
    const r = await api.importPlaylist(p);
    await library.loadPlaylists();
    toast(t("toast.imported", { found: r.found }));
    if (r.missing) toast(t("toast.importMissing", { n: r.missing }));
    nav.go({ name: "playlist", id: r.id });
  }

  let smartOpen = $state(localStorage.getItem("smartOpen") === "1");
  // Folders shown as playlists and playlists made in Yorify sit in two tabs.
  // Until you pick one, the Folders tab opens only when it has something in it.
  const savedTab = localStorage.getItem("playlistTab");
  let plTab = $state<"folders" | "created" | null>(savedTab === "folders" || savedTab === "created" ? savedTab : null);
  const tab = $derived(plTab ?? (library.folderLists.length ? "folders" : "created"));
  // While songs are dragged, show the playlists they can be dropped on.
  const showCreated = $derived(compact() || tab === "created" || drag.active);
  const showFolders = $derived(compact() || (tab === "folders" && !drag.active));
  function setTab(tab: "folders" | "created") {
    plTab = tab;
    localStorage.setItem("playlistTab", tab);
  }

  async function newPlaylist() {
    const name = await ask(t("nav.newPlaylist"), t("playlist.defaultName"), t("action.create"));
    if (!name) return;
    const id = await api.createPlaylist(name);
    await library.loadPlaylists();
    nav.go({ name: "playlist", id });
  }
</script>

<aside class="material" class:compact={compact()}>
  <div class="drag" data-tauri-drag-region>
    <div class="arrows">
      <button class="icon-btn sm" aria-label={t("nav.back")} disabled={!nav.canBack} onclick={() => nav.back()}>
        <Icon name="chev-left" size={18} />
      </button>
      <button class="icon-btn sm" aria-label={t("nav.forward")} disabled={!nav.forwardStack.length} onclick={() => nav.forward()}>
        <Icon name="chev-right" size={18} />
      </button>
    </div>
  </div>

  {#if compact()}
    <button class="item" class:active={nav.current.name === "search"} aria-label={t("nav.search")} title={t("nav.search")} onclick={() => nav.go({ name: "search", q: "" })}>
      <Icon name="search" size={18} />
    </button>
  {:else}
  <label class="search">
    <Icon name="search" size={16} />
    <input
      bind:this={input}
      bind:value={q}
      oninput={onSearch}
      onkeydown={(e) => e.key === "Escape" && ((q = ""), onSearch(), input?.blur())}
      placeholder={t("nav.search")}
      aria-label={t("nav.search")}
      spellcheck="false"
      dir="auto"
    />
  </label>
  {/if}

  <nav>
    {#each sections as sec}
      {#if sec.title}<h2 class="section">{t(sec.title)}</h2>{/if}
      {#each sec.items as it}
        <button class="item" class:active={isActive(it.route)} aria-current={isActive(it.route) ? "page" : undefined} title={compact() ? t(it.key) : undefined} onclick={() => nav.go(it.route)}>
          <Icon name={it.icon} size={18} />
          <span class="label">{t(it.key)}</span>
        </button>
      {/each}
      <!-- Installed plugins (Settings → Plugins), after the first group. -->
      {#if !sec.title}
        {#each inSidebar() as p (p.id)}
          {@const on = nav.current.name === "plugin" && nav.current.id === p.id}
          <button class="item" class:active={on} aria-current={on ? "page" : undefined} title={compact() ? p.name : undefined} onclick={() => openPlugin(p.id)}>
            <Icon name="radio" size={18} />
            <span class="label">{p.name}</span>
          </button>
        {/each}
      {/if}
    {/each}
  </nav>

  <div class="lists">
  <div class="group">
    <h2>{t("nav.playlists")}</h2>
    <div class="group-actions">
      <button class="icon-btn sm" aria-label={t("playlists.import")} title={t("playlists.import")} onclick={importPlaylist}><Icon name="queue" size={15} /></button>
      <button
        class="icon-btn sm"
        aria-label={t("nav.newPlaylist")}
        onclick={(e) =>
          openMenu(e, [
            { label: t("nav.newPlaylist"), action: newPlaylist },
            { label: t("smart.new"), action: () => (modal.smart = 0) },
          ])}><Icon name="plus" size={16} /></button>
    </div>
  </div>
  {#if !compact()}
    <div class="tabs" role="tablist" aria-label={t("nav.playlists")}>
      <button role="tab" aria-selected={showFolders} class:on={showFolders} onclick={() => setTab("folders")}>{t("nav.tabFolders")}</button>
      <button role="tab" aria-selected={showCreated} class:on={showCreated} onclick={() => setTab("created")}>{t("nav.tabCreated")}</button>
    </div>
  {/if}
  <div class="playlists">
    {#if showCreated}
    {#each library.playlists as p (p.id)}
      <button
        class="item pl"
        class:active={nav.current.name === "playlist" && nav.current.id === p.id}
        class:drop-over={drag.active && drag.over === `playlist:${p.id}`}
        data-drop="playlist:{p.id}"
        title={compact() ? p.name : undefined}
        onclick={() => nav.go({ name: "playlist", id: p.id })}
        oncontextmenu={(e) =>
          openMenu(e, [
            ...(p.smart ? [{ label: t("smart.edit"), action: () => (modal.smart = p.id) }] : []),
            {
              label: t("action.rename"),
              action: async () => {
                const name = await ask(t("playlist.rename"), p.name);
                if (name) {
                  await api.renamePlaylist(p.id, name);
                  library.loadPlaylists();
                }
              },
            },
            {
              label: t("action.delete"),
              danger: true,
              action: async () => {
                if (!(await confirmAction(t("playlist.deleteTitle", { name: p.name }), t("playlist.deleteText")))) return;
                await api.deletePlaylist(p.id);
                await library.loadPlaylists();
                if (nav.current.name === "playlist" && nav.current.id === p.id) nav.go({ name: "home" });
                toast(t("toast.playlistDeleted"));
              },
            },
          ])}
      >
        <Icon name={p.smart ? "sliders" : "list"} size={p.smart ? 16 : 17} />
        <span class="ellipsis"><bdi>{p.name}</bdi></span>
      </button>
    {/each}
    {/if}
    <!-- Folders shown as playlists (Folders → Show in Playlists). -->
    {#if showFolders}
    {#each library.folderLists as f (f.path)}
      <button
        class="item pl"
        class:active={nav.current.name === "folderlist" && nav.current.dir === f.path}
        aria-current={nav.current.name === "folderlist" && nav.current.dir === f.path ? "page" : undefined}
        title={compact() ? f.name : undefined}
        onclick={() => nav.go({ name: "folderlist", dir: f.path })}
        oncontextmenu={(e) =>
          openMenu(e, [
            { label: t("folders.open"), action: () => nav.go({ name: "folders", dir: f.path }) },
            { label: t("folders.showFiles"), action: () => api.openFolder(f.path) },
            {
              label: t("folders.hideAll", { name: f.parent.split(/[\\/]/).filter(Boolean).pop() ?? f.parent }),
              action: () => library.togglePlaylistFolder(f.parent),
            },
          ])}
      >
        <span class="pl-art"><FolderArt covers={f.covers} art={f.art} title={f.name} size="20px" radius="4px" /></span>
        <span class="ellipsis"><bdi>{f.name}</bdi></span>
      </button>
    {/each}
    {/if}
    {#if !compact() && showCreated && !showFolders && !library.playlists.length}
      <p class="hint">{t("nav.playlistHint")}</p>
    {:else if !compact() && showFolders && !library.folderLists.length}
      <p class="hint">{t("nav.folderTabHint")}</p>
      <button class="hint-link" onclick={() => nav.go({ name: "settings" })}>{t("nav.folderTabSettings")}</button>
    {/if}
  </div>

  <div class="group">
    <button
      class="disclose"
      aria-expanded={smartOpen}
      onclick={() => {
        smartOpen = !smartOpen;
        localStorage.setItem("smartOpen", smartOpen ? "1" : "0");
      }}
    >
      <h2>{t("nav.smart")}</h2>
      <span class="chev" class:open={smartOpen}><Icon name="chev-right" size={12} /></span>
    </button>
  </div>
  {#if smartOpen && !compact()}
    {#each SMART as id}
      <button class="item pl" class:active={nav.current.name === "smart" && nav.current.id === id} onclick={() => nav.go({ name: "smart", id })}>
        <Icon name="sliders" size={16} />
        <span class="ellipsis">{t(`smart.${id}` as Key)}</span>
      </button>
    {/each}
  {/if}

  </div>

  <div class="bottom">
    {#if library.scan}
      <div class="scan" role="status">
        <div class="scan-label">
          <span>{t(`scan.${library.scan.phase}`)}</span>
          {#if library.scan.total}
            <span class="count tabular">{num(library.scan.done)} / {num(library.scan.total)}</span>
          {:else if library.scan.done}
            <span class="count tabular">{num(library.scan.done)}</span>
          {/if}
        </div>
        <div class="bar">
          <div
            class="fill"
            class:indeterminate={!library.scan.total}
            style="transform:scaleX({library.scan.total ? library.scan.done / library.scan.total : 0.3})"
          ></div>
        </div>
      </div>
    {/if}
    {#if updates.s.kind === "ready" || updates.s.kind === "installing"}
      <div class="scan" role="status">
        <div class="scan-label">
          <span>{updates.s.kind === "ready" ? t("update.readyShort", { version: updates.s.version }) : t("update.installing")}</span>
        </div>
        {#if updates.s.kind === "ready"}
          <button class="link-btn" onclick={restartToUpdate}>{t("update.restart")}</button>
        {/if}
      </div>
    {/if}
    {#if conversion.running}
      <div class="scan" role="status">
        <div class="scan-label">
          <span>{t("convert.running")}</span>
          <span class="count tabular">{num(conversion.done)} / {num(conversion.total)}</span>
        </div>
        <div class="bar">
          <div class="fill" style="transform:scaleX({conversion.total ? conversion.done / conversion.total : 0})"></div>
        </div>
        <button class="link-btn" onclick={() => api.cancelConvert()}>{t("action.stop")}</button>
      </div>
    {:else if conversion.result}
      <div class="scan" role="status">
        <div class="scan-label">
          <span>{t("convert.done", { n: conversion.result.converted })}{conversion.result.skipped ? " " + t("convert.skipped", { n: conversion.result.skipped }) : ""}</span>
        </div>
        <button class="link-btn" onclick={() => conversion.result && api.openFolder(conversion.result.folder)}>{t("convert.show")}</button>
        <button class="link-btn" onclick={() => (conversion.result = null)}>{t("action.close")}</button>
      </div>
    {/if}
    {#if profiles.p && profiles.p.list.length > 1}
      {@const cur = profiles.p.list.find((x) => x.id === profiles.p?.current)}
      <button
        class="item"
        title={compact() ? t("profiles.menu", { name: cur?.name ?? "" }) : undefined}
        aria-label={t("profiles.menu", { name: cur?.name ?? "" })}
        onclick={(e) =>
          openMenu(e, [
            ...(profiles.p?.list ?? []).map((x) => ({
              label: x.name,
              checked: x.id === profiles.p?.current,
              action: () => switchProfile(x.id),
            })),
            { label: t("profiles.newButton"), action: newProfile },
          ])}
      >
        <Icon name="profile" size={18} />
        <span class="label ellipsis"><bdi>{cur?.name}</bdi></span>
      </button>
    {/if}
    <button class="item" class:active={nav.current.name === "settings"} title={compact() ? t("nav.settings") : undefined} onclick={() => nav.go({ name: "settings" })}>
      <Icon name="settings" size={18} />
      <span class="label">{t("nav.settings")}</span>
    </button>
  </div>
</aside>

<style>
  /* Icons only: a narrow rail; names show as tooltips. */
  aside.compact {
    width: 72px;
    padding-inline: 12px;
  }
  aside.compact .item {
    justify-content: center;
    padding-inline: 0;
  }
  aside.compact .label,
  aside.compact .item.pl .ellipsis,
  aside.compact .group,
  aside.compact .section,
  aside.compact .hint,
  aside.compact .scan-label,
  aside.compact .link-btn {
    display: none;
  }
  aside.compact .arrows {
    flex-direction: column;
    gap: 0;
  }
  aside {
    position: relative;
    z-index: var(--z-chrome);
    display: flex;
    flex-direction: column;
    width: var(--sidebar-w);
    height: 100%;
    border-inline-end: 1px solid var(--border);
    padding: 0 12px 12px;
  }
  .drag {
    height: 52px;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: flex-end;
  }
  .arrows {
    display: flex;
    gap: 4px;
  }
  .icon-btn.sm {
    width: 28px;
    height: 28px;
  }
  .icon-btn:disabled {
    opacity: 0.3;
    pointer-events: none;
  }
  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 32px;
    padding: 0 10px;
    margin-bottom: 8px;
    border-radius: 8px;
    background: var(--bg-active);
    color: var(--text-3);
    border: 1px solid transparent;
  }
  .search:focus-within {
    border-color: var(--accent);
  }
  .search input {
    flex: 1;
    min-width: 0;
    background: none;
    border: none;
    outline: none;
    color: var(--text);
  }
  .search input::placeholder {
    color: var(--text-3);
  }
  .item {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    height: 32px;
    padding: 0 10px;
    border-radius: 8px;
    color: var(--text);
    font-size: 13px;
    font-weight: 500;
    text-align: start;
    transition: background-color 0.12s ease-out, color 0.12s ease-out;
  }
  /* Accent-coloured symbols, the way a music library sidebar reads at a glance. */
  .item :global(svg) {
    color: var(--accent-text);
    flex-shrink: 0;
  }
  .item:hover {
    background: var(--bg-hover);
  }
  .item.active {
    background: var(--bg-active);
    font-weight: 600;
  }
  .section {
    margin: 16px 0 4px;
    padding-inline-start: 10px;
    font-size: 11px;
    font-weight: 600;
    color: var(--text-3);
  }
  nav {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .group {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin: 16px 0 4px;
    padding-inline-start: 10px;
  }
  .pl-art {
    display: flex;
    flex: none;
    width: 20px;
  }
  .hint-link {
    margin: 0 12px 8px;
    padding: 0;
    border: 0;
    background: none;
    font: inherit;
    font-size: 12px;
    color: var(--accent-text, var(--accent));
    cursor: pointer;
  }
  .hint-link:hover {
    text-decoration: underline;
  }
  .tabs {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 2px;
    margin: 4px 0 6px;
    padding: 2px;
    border-radius: 8px;
    background: var(--bg-hover);
  }
  .tabs button {
    height: 24px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text-2);
    font: inherit;
    font-size: 12px;
    font-weight: 500;
    cursor: pointer;
  }
  .tabs button.on {
    background: var(--bg-elev);
    color: var(--text);
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.12);
  }
  .tabs button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .group h2 {
    margin: 0;
    font-size: 11px;
    font-weight: 600;
    color: var(--text-3);
  }
  .lists {
    flex: 1;
    overflow-y: auto;
    min-height: 0;
  }
  .group-actions {
    display: flex;
  }
  .disclose {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--text-3);
  }
  .chev {
    display: inline-grid;
    transition: transform 0.15s ease-out;
  }
  .chev.open {
    transform: rotate(90deg);
  }
  .item.drop-over {
    background: var(--accent);
    color: var(--on-accent);
  }
  .pl span {
    min-width: 0;
  }
  .hint {
    margin: 0;
    padding: 8px 12px;
    font-size: 13px;
    color: var(--text-3);
  }
  .bottom {
    border-top: 1px solid var(--border);
    padding-top: 8px;
  }
  .scan {
    padding: 4px 12px 12px;
    font-size: 12px;
    color: var(--text-2);
  }
  .scan-label {
    display: flex;
    justify-content: space-between;
    margin-bottom: 8px;
  }
  .link-btn {
    margin-top: 8px;
    margin-inline-end: 12px;
    font-size: 12px;
    font-weight: 600;
    color: var(--accent-text);
  }
  .count {
    color: var(--text-3);
  }
  .bar {
    height: 3px;
    border-radius: 2px;
    background: var(--bg-active);
    overflow: hidden;
  }
  .fill {
    width: 100%;
    height: 100%;
    background: var(--accent);
    transform-origin: left center;
    transition: transform 0.2s ease-out;
  }
  .fill.indeterminate {
    animation: slide 1.2s ease-in-out infinite;
  }
  @keyframes slide {
    from {
      translate: -100% 0;
    }
    to {
      translate: 340% 0;
    }
  }
</style>
