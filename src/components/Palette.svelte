<script lang="ts">
  // Quick search (Ctrl+K / ⌘K): jump to a page, album, artist or playlist,
  // play a song, or run an action, all from the keyboard.
  import { api, type Album, type Artist, type Track } from "../lib/api";
  import { name, t, type Key } from "../lib/i18n.svelte";
  import { keyCaps, keyState, runAction } from "../lib/keys.svelte";
  import { library, modal, nav, player, togglePanel, type Route } from "../lib/state.svelte";
  import Cover from "./Cover.svelte";
  import Icon from "./Icon.svelte";

  type Item = {
    id: string;
    group: Key;
    label: string;
    detail?: string;
    icon?: string;
    cover?: { id: number; has: boolean; title: string; round?: boolean };
    keys?: string;
    run: () => void;
  };

  let q = $state("");
  let sel = $state(0);
  let found = $state<{ tracks: Track[]; albums: Album[]; artists: Artist[] }>({ tracks: [], albums: [], artists: [] });
  let input: HTMLInputElement;
  let list = $state<HTMLDivElement>();

  const close = () => (modal.palette = false);
  const go = (r: Route) => () => nav.go(r);
  const act = (id: string) => () => runAction(id);

  // Pages and actions; their labels are what people search for.
  const commands = $derived<Item[]>([
    { id: "p:home", group: "palette.pages", label: t("nav.home"), icon: "home", run: go({ name: "home" }) },
    { id: "p:albums", group: "palette.pages", label: t("nav.albums"), icon: "album", run: go({ name: "albums" }) },
    { id: "p:artists", group: "palette.pages", label: t("nav.artists"), icon: "artist", run: go({ name: "artists" }) },
    { id: "p:songs", group: "palette.pages", label: t("nav.songs"), icon: "song", run: go({ name: "songs" }) },
    { id: "p:fav", group: "palette.pages", label: t("nav.favorites"), icon: "heart", run: go({ name: "favorites" }) },
    { id: "p:genres", group: "palette.pages", label: t("nav.genres"), icon: "grid", run: go({ name: "genres" }) },
    { id: "p:folders", group: "palette.pages", label: t("nav.folders"), icon: "folder", run: go({ name: "folders", dir: "" }) },
    { id: "p:browse", group: "palette.pages", label: t("nav.browse"), icon: "tree", run: go({ name: "browse" }) },
    { id: "p:now", group: "palette.pages", label: t("keys.nowPlaying"), icon: "waveform", run: go({ name: "now" }) },
    { id: "p:stats", group: "palette.pages", label: t("nav.stats"), icon: "stats", run: go({ name: "stats" }) },
    { id: "p:tools", group: "palette.pages", label: t("palette.tools"), icon: "sparkle", run: go({ name: "tools" }) },
    { id: "p:settings", group: "palette.pages", label: t("nav.settings"), icon: "settings", run: go({ name: "settings" }) },
    {
      id: "a:play",
      group: "palette.actions",
      label: player.s.playing ? t("action.pause") : t("action.play"),
      icon: player.s.playing ? "pause" : "play",
      keys: keyState.app.playPause,
      run: act("playPause"),
    },
    { id: "a:next", group: "palette.actions", label: t("keys.next"), icon: "next", keys: keyState.app.next, run: act("next") },
    { id: "a:prev", group: "palette.actions", label: t("keys.prev"), icon: "prev", keys: keyState.app.prev, run: act("prev") },
    { id: "a:shuffleAll", group: "palette.actions", label: t("home.shuffleAll"), icon: "shuffle", run: shuffleAll },
    { id: "a:shuffle", group: "palette.actions", label: t("keys.shuffle"), icon: "shuffle", run: act("shuffle") },
    { id: "a:repeat", group: "palette.actions", label: t("keys.repeat"), icon: "repeat", run: act("repeat") },
    { id: "a:fav", group: "palette.actions", label: t("keys.favorite"), icon: "heart", run: act("favorite") },
    { id: "a:mini", group: "palette.actions", label: t("keys.mini"), icon: "mini", run: act("mini") },
    { id: "a:eq", group: "palette.actions", label: t("player.equalizer"), icon: "sliders", run: () => togglePanel("eq") },
    { id: "a:lyrics", group: "palette.actions", label: t("player.lyrics"), icon: "lyrics", run: () => togglePanel("lyrics") },
    { id: "a:queue", group: "palette.actions", label: t("player.queue"), icon: "queue", run: () => togglePanel("queue") },
    { id: "a:vis", group: "palette.actions", label: t("keys.visualizer"), icon: "bars", run: act("visualizer") },
    { id: "a:share", group: "palette.actions", label: t("share.song"), icon: "share", run: shareSong },
    { id: "a:recap", group: "palette.actions", label: t("recap.week"), icon: "stats", run: () => (modal.recap = "week") },
    { id: "a:new", group: "palette.actions", label: t("whatsNew.title"), icon: "sparkle", run: () => (modal.whatsNew = "") },
  ]);

  async function shuffleAll() {
    const ids = await api.trackIds("title");
    if (ids.length) api.play(ids, ids.length, true);
  }
  function shareSong() {
    if (player.track) modal.share = { trackId: player.track.id, lines: [] };
  }

  const fold = (s: string) => s.toLocaleLowerCase().normalize("NFKD").replace(/\p{M}/gu, "");
  const matches = (label: string, query: string) => {
    const l = fold(label);
    return query.split(/\s+/).every((w) => l.includes(w));
  };

  const items = $derived.by<Item[]>(() => {
    const query = fold(q.trim());
    const lists: Item[] = [
      ...library.playlists.map((p) => ({
        id: `pl:${p.id}`,
        group: "nav.playlists" as Key,
        label: p.name,
        icon: p.smart ? "sparkle" : "playlist",
        run: go({ name: "playlist", id: p.id }),
      })),
      ...library.folderLists.map((f) => ({
        id: `fl:${f.path}`,
        group: "nav.playlists" as Key,
        label: f.name,
        icon: "folder",
        run: go({ name: "folderlist", dir: f.path }),
      })),
    ];
    if (!query) return commands.filter((c) => c.group === "palette.actions").slice(0, 8).concat(commands.slice(0, 4));
    const local = [...commands, ...lists].filter((c) => matches(c.label, query));
    const songs: Item[] = found.tracks.slice(0, 6).map((tr) => ({
      id: `t:${tr.id}`,
      group: "nav.songs",
      label: tr.title,
      detail: `${name(tr.artist)} · ${tr.album}`,
      cover: { id: tr.album_id, has: tr.has_cover, title: tr.album },
      run: () => api.play([tr.id], 0, false),
    }));
    const albums: Item[] = found.albums.slice(0, 4).map((a) => ({
      id: `al:${a.id}`,
      group: "nav.albums",
      label: a.title,
      detail: name(a.artist),
      cover: { id: a.id, has: a.has_cover, title: a.title },
      run: go({ name: "album", id: a.id }),
    }));
    const artists: Item[] = found.artists.slice(0, 4).map((a) => ({
      id: `ar:${a.name}`,
      group: "nav.artists",
      label: name(a.name),
      cover: { id: a.cover_album_id ?? 0, has: a.cover_album_id != null, title: a.name, round: true },
      run: go({ name: "artist", artist: a.name }),
    }));
    // Library results first when the query looks like music; pages and actions stay close.
    return [...songs, ...artists, ...albums, ...local];
  });

  // Groups in the order the items come.
  const groups = $derived.by(() => {
    const out: { key: Key; items: { item: Item; index: number }[] }[] = [];
    items.forEach((item, index) => {
      let g = out.find((x) => x.key === item.group);
      if (!g) out.push((g = { key: item.group, items: [] }));
      g.items.push({ item, index });
    });
    return out;
  });

  let timer: ReturnType<typeof setTimeout> | undefined;
  let asked = 0;
  $effect(() => {
    const query = q.trim();
    clearTimeout(timer);
    sel = 0;
    if (!query) {
      found = { tracks: [], albums: [], artists: [] };
      return;
    }
    const n = ++asked;
    timer = setTimeout(async () => {
      const r = await api.search(query).catch(() => null);
      if (r && n === asked) found = r;
    }, 120);
  });

  $effect(() => {
    input?.focus();
  });

  function choose(i: number) {
    const it = items[i];
    if (!it) return;
    close();
    it.run();
  }

  function key(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === "Escape") return close();
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const n = items.length;
      if (!n) return;
      sel = (sel + (e.key === "ArrowDown" ? 1 : n - 1)) % n;
      list?.querySelector(`[data-i="${sel}"]`)?.scrollIntoView({ block: "nearest" });
    } else if (e.key === "Enter") {
      e.preventDefault();
      choose(sel);
    }
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={close}>
  <div class="palette" role="dialog" tabindex="-1" aria-modal="true" aria-label={t("keys.palette")} onclick={(e) => e.stopPropagation()} onkeydown={key}>
    <div class="field">
      <Icon name="search" size={18} />
      <input
        bind:this={input}
        bind:value={q}
        dir="auto"
        spellcheck="false"
        autocomplete="off"
        placeholder={t("palette.placeholder")}
        role="combobox"
        aria-expanded="true"
        aria-controls="palette-list"
        aria-activedescendant={items[sel] ? `palette-${sel}` : undefined}
      />
      <kbd>Esc</kbd>
    </div>
    <div class="list" id="palette-list" role="listbox" bind:this={list}>
      {#each groups as g (g.key)}
        <div class="group" role="presentation">{t(g.key)}</div>
        {#each g.items as { item, index } (item.id)}
          <div
            id="palette-{index}"
            data-i={index}
            class="item"
            class:sel={index === sel}
            role="option"
            tabindex="-1"
            aria-selected={index === sel}
            onclick={() => choose(index)}
            onmousemove={() => (sel = index)}
          >
            {#if item.cover}
              <Cover id={item.cover.id} has={item.cover.has} title={item.cover.title} size="32px" radius="6px" round={item.cover.round} />
            {:else}
              <span class="ic"><Icon name={item.icon ?? "song"} size={17} /></span>
            {/if}
            <span class="text">
              <span class="label" dir="auto">{item.label}</span>
              {#if item.detail}<span class="detail" dir="auto">{item.detail}</span>{/if}
            </span>
            {#if item.keys}<span class="caps">{#each keyCaps(item.keys) as k}<kbd>{k}</kbd>{/each}</span>{/if}
          </div>
        {/each}
      {:else}
        <div class="none">{t("palette.none")}</div>
      {/each}
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: var(--z-dialog);
    display: flex;
    justify-content: center;
    align-items: flex-start;
    padding-top: 12vh;
    background: var(--scrim);
    animation: fade 0.12s ease-out;
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  .palette {
    width: min(600px, calc(100vw - 48px));
    max-height: min(520px, 72vh);
    display: flex;
    flex-direction: column;
    border-radius: 14px;
    background: var(--bg-elev);
    box-shadow: var(--shadow-lg, var(--shadow)), inset 0 0 0 1px var(--border);
    overflow: hidden;
    animation: rise 0.16s cubic-bezier(0.2, 0.8, 0.2, 1);
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(-6px) scale(0.985);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .backdrop,
    .palette {
      animation: none;
    }
  }
  .field {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 16px;
    height: 56px;
    color: var(--text-3);
    border-bottom: 1px solid var(--border);
  }
  input {
    flex: 1;
    min-width: 0;
    background: none;
    border: 0;
    outline: none;
    font: inherit;
    font-size: 17px;
    color: var(--text);
  }
  .list {
    overflow-y: auto;
    padding: 8px;
  }
  .group {
    padding: 8px 8px 4px;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--text-3);
  }
  .item {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 40px;
    padding: 4px 8px;
    border-radius: 8px;
    cursor: pointer;
  }
  .item.sel {
    background: var(--bg-active);
  }
  .ic {
    width: 32px;
    display: grid;
    place-items: center;
    color: var(--text-2);
  }
  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .label,
  .detail {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .label {
    font-weight: 500;
  }
  .detail {
    font-size: 12px;
    color: var(--text-3);
  }
  .caps {
    display: flex;
    gap: 4px;
  }
  kbd {
    font: inherit;
    font-size: 11px;
    padding: 2px 6px;
    border-radius: 5px;
    color: var(--text-3);
    background: var(--bg-hover, var(--bg-active));
    box-shadow: inset 0 0 0 1px var(--border);
  }
  .none {
    padding: 24px;
    text-align: center;
    color: var(--text-3);
  }
</style>
