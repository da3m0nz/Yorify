<script lang="ts">
  import { api, type Album, type NewRelease, type Stats } from "../lib/api";
  import { openUrl } from "../lib/open";
  import { listen } from "@tauri-apps/api/event";
  import { bytes, longDuration } from "../lib/format";
  import { count, name, t, type Key, sep } from "../lib/i18n.svelte";
  import appIcon from "../assets/icon.png";
  import { library, modal, nav, player } from "../lib/state.svelte";
  import AlbumCard from "../components/AlbumCard.svelte";
  import Icon from "../components/Icon.svelte";
  import { addFolder } from "./Settings.svelte";
  import FolderArt from "../components/FolderArt.svelte";
  import { loadMixes, mixes } from "../lib/mixes.svelte";

  let data = $state<{ recent: Album[]; played: Album[]; discover: Album[] } | null>(null);
  let stats = $state<Stats | null>(null);
  let fresh = $state<NewRelease[]>([]);
  let broken = $state<Record<string, boolean>>({});

  $effect(() => {
    library.version;
    api.home().then((d) => (data = d));
    api.stats().then((s) => (stats = s));
    loadMixes(true);
    api.newReleases().then((r) => (fresh = r));
  });
  $effect(() => {
    const off = listen("new-releases", () => api.newReleases().then((r) => (fresh = r)));
    return () => void off.then((f) => f());
  });
  // The year in music shows on Home in December (this year) and January (last year),
  // once there are enough plays to tell a story.
  let wrappedYear = $state<number | null>(null);
  $effect(() => {
    const now = new Date();
    const y = now.getMonth() === 11 ? now.getFullYear() : now.getMonth() === 0 ? now.getFullYear() - 1 : null;
    if (y == null) return;
    const offset = -now.getTimezoneOffset() * 60;
    api.listening(new Date(y, 0, 1).getTime() / 1000, new Date(y + 1, 0, 1).getTime() / 1000, offset).then((d) => (wrappedYear = d.plays >= 30 ? y : null));
  });
  async function dismiss(id: string) {
    fresh = fresh.filter((r) => r.id !== id);
    await api.dismissNewRelease(id);
  }

  let userName = $state("");
  api.appSettings().then((s) => (userName = s.user_name.trim()));

  const hour = new Date().getHours();
  const part = hour < 5 ? "night" : hour < 12 ? "morning" : hour < 18 ? "afternoon" : "evening";
  const greeting = $derived(userName ? t(`home.${part}Name` as Key, { name: userName }) : t(`home.${part}` as Key));

  async function shuffleAll() {
    const ids = await api.trackIds("title");
    if (ids.length) api.play(ids, ids.length, true);
  }
</script>

<div class="page">
  {#if library.hasFolders === false && !stats?.tracks}
    <div class="empty fade-in">
      <img class="logo" src={appIcon} alt="" width="96" height="96" />
      <h2>{t("home.welcome")}</h2>
      <p>{t("home.welcomeText")}</p>
      <button class="btn primary" style="margin-top:24px" onclick={() => addFolder()}>
        <Icon name="folder" size={18} /> {t("home.addFolder")}
      </button>
    </div>
  {:else}
    <div class="page-head">
      <div>
        <h1>{greeting}</h1>
        {#if stats}
          <div class="sub">
            <bdi>{count(stats.tracks, "song")}</bdi>{sep()}<bdi>{count(stats.albums, "album")}</bdi>{sep()}
            <bdi>{count(stats.artists, "artist")}</bdi>{sep()}<bdi>{longDuration(stats.duration_ms)}</bdi>{sep()}
            <bdi>{bytes(stats.size_bytes)}</bdi>
          </div>
        {/if}
      </div>
      <button class="btn primary" onclick={shuffleAll}><Icon name="shuffle" size={16} /> {t("home.shuffleAll")}</button>
    </div>

    {#if wrappedYear && (stats?.tracks ?? 0) > 0}
      <button class="wrapped-banner fade-in" onclick={() => (modal.wrapped = wrappedYear)}>
        <Icon name="confetti" size={28} />
        <span>
          <b>{t("wrapped.banner", { year: String(wrappedYear) })}</b>
          <small>{t("wrapped.bannerText")}</small>
        </span>
        <Icon name="chev-right" size={18} />
      </button>
    {/if}

    {#if mixes.list?.length}
      <h2 class="section-title">{t("home.madeForYou")}</h2>
      <div class="shelf fade-in">
        {#each mixes.list as m (m.id)}
          <div class="slot mix">
            <div
              class="mix-card"
              role="button"
              tabindex="0"
              aria-label={m.title}
              onclick={() => nav.go({ name: "mix", id: m.id })}
              onkeydown={(e) => e.key === "Enter" && nav.go({ name: "mix", id: m.id })}
            >
              <div class="art">
                <FolderArt covers={m.covers} title={m.title} shadow />
                <button
                  class="play"
                  aria-label="{t('action.play')}: {m.title}"
                  onclick={(e) => {
                    e.stopPropagation();
                    player.playIds(m.track_ids);
                  }}><Icon name="play" size={20} /></button
                >
              </div>
              <div class="title ellipsis"><bdi>{m.title}</bdi></div>
              <div class="artists ellipsis"><bdi>{m.artists.slice(0, 3).map(name).join(", ")}</bdi></div>
            </div>
          </div>
        {/each}
      </div>
    {/if}

    {#if fresh.length}
      <h2 class="section-title">{t("home.newReleases")}</h2>
      <div class="shelf fade-in">
        {#each fresh as r (r.id)}
          <div class="slot new">
            <button class="new-card" onclick={() => openUrl(`https://musicbrainz.org/release-group/${r.id}`)}>
              <div class="new-art">
                {#if !broken[r.id]}
                  <img src="https://coverartarchive.org/release-group/{r.id}/front-250" alt="" loading="lazy" onerror={() => (broken[r.id] = true)} />
                {:else}
                  <Icon name="album" size={32} />
                {/if}
              </div>
              <div class="title ellipsis"><bdi>{r.title}</bdi></div>
              <div class="artists ellipsis"><bdi>{name(r.artist)}</bdi> · <span class="tabular">{r.date}</span></div>
            </button>
            <button class="hide-new icon-btn" aria-label="{t('home.dismiss')}: {r.title}" title={t("home.dismiss")} onclick={() => dismiss(r.id)}><Icon name="close" size={14} /></button>
          </div>
        {/each}
      </div>
    {/if}

    {#if data}
      {#each [["home.recentlyPlayed", data.played], ["home.recentlyAdded", data.recent], ["home.rediscover", data.discover]] as [key, albums]}
        {#if (albums as Album[]).length}
          <div class="row-head">
            <h2 class="section-title">{t(key as Key)}</h2>
            {#if key === "home.recentlyAdded"}
              <button class="see" onclick={() => nav.go({ name: "albums" })}>{t("home.seeAll")}</button>
            {/if}
          </div>
          <div class="shelf fade-in">
            {#each albums as Album[] as a (a.id)}
              <div class="slot"><AlbumCard album={a} /></div>
            {/each}
          </div>
        {/if}
      {/each}
    {/if}
    <div style="height:40px"></div>
  {/if}
</div>

<style>
  .logo {
    display: block;
    margin: 0 auto;
  }
  .row-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    padding-inline-end: 32px;
  }
  .see {
    color: var(--text-2);
    font-size: 13px;
    font-weight: 600;
  }
  .see:hover {
    color: var(--text);
  }
  .shelf {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: 176px;
    gap: 24px;
    overflow-x: auto;
    padding: 0 32px 12px;
    scroll-snap-type: x proximity;
    scroll-padding-inline: 32px;
  }
  .slot {
    scroll-snap-align: start;
  }
  .wrapped-banner {
    display: flex;
    align-items: center;
    gap: 16px;
    width: calc(100% - 64px);
    margin: 0 32px 8px;
    padding: 16px 20px;
    border-radius: var(--radius-lg, 16px);
    text-align: start;
    color: #fff;
    background: linear-gradient(135deg, color-mix(in srgb, var(--accent) 85%, #14140f), color-mix(in srgb, var(--art, var(--accent)) 70%, #14140f));
    box-shadow: var(--shadow);
    transition: transform 0.15s ease;
  }
  .wrapped-banner:hover {
    transform: translateY(-1px);
  }
  .wrapped-banner:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 3px;
  }
  .wrapped-banner span {
    flex: 1;
    display: flex;
    flex-direction: column;
  }
  .wrapped-banner b {
    font-size: 17px;
  }
  .wrapped-banner small {
    font-size: 13px;
    opacity: 0.85;
  }
  @media (prefers-reduced-motion: reduce) {
    .wrapped-banner {
      transition: none;
    }
  }
  .new {
    position: relative;
  }
  .new-card {
    display: block;
    width: 100%;
    text-align: start;
    border-radius: var(--radius);
  }
  .new-card:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .new-art {
    aspect-ratio: 1;
    border-radius: var(--radius);
    overflow: hidden;
    background: var(--bg-hover);
    display: grid;
    place-items: center;
    color: var(--text-3);
    margin-bottom: 8px;
    box-shadow: var(--shadow);
  }
  .new-art img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .new-card .title {
    font-weight: 600;
    font-size: 14px;
  }
  .new-card .artists {
    color: var(--text-2);
    font-size: 13px;
  }
  .hide-new {
    position: absolute;
    top: 6px;
    inset-inline-end: 6px;
    width: 28px;
    height: 28px;
    border-radius: 50%;
    background: rgba(0, 0, 0, 0.5);
    color: #fff;
    opacity: 0;
    transition: opacity 0.15s ease;
  }
  .new:hover .hide-new,
  .hide-new:focus-visible {
    opacity: 1;
  }
  .mix-card {
    outline: none;
    cursor: default;
  }
  .mix-card .art {
    position: relative;
    margin-bottom: 8px;
  }
  .mix-card:focus-visible .art {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
    border-radius: var(--radius);
  }
  .mix-card .title {
    font-weight: 600;
    font-size: 14px;
  }
  .mix-card .artists {
    color: var(--text-2);
    font-size: 13px;
  }
  .play {
    position: absolute;
    inset-inline-end: 8px;
    bottom: 8px;
    width: 42px;
    height: 42px;
    padding-inline-start: 2px;
    box-shadow: var(--shadow);
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: var(--accent);
    color: var(--on-accent);
    opacity: 0;
    transform: translateY(4px);
    transition: opacity 0.15s ease, transform 0.15s ease;
  }
  .mix-card:hover .play,
  .mix-card:focus-visible .play,
  .play:focus-visible {
    opacity: 1;
    transform: none;
  }
  @media (prefers-reduced-motion: reduce) {
    .play {
      transition: none;
    }
  }
</style>
