<script lang="ts">
  import { api, type Album, type Stats } from "../lib/api";
  import { bytes, longDuration } from "../lib/format";
  import { count, name, t, type Key, sep } from "../lib/i18n.svelte";
  import appIcon from "../assets/icon.png";
  import { library, nav, player } from "../lib/state.svelte";
  import AlbumCard from "../components/AlbumCard.svelte";
  import Icon from "../components/Icon.svelte";
  import { addFolder } from "./Settings.svelte";
  import FolderArt from "../components/FolderArt.svelte";
  import { loadMixes, mixes } from "../lib/mixes.svelte";

  let data = $state<{ recent: Album[]; played: Album[]; discover: Album[] } | null>(null);
  let stats = $state<Stats | null>(null);

  $effect(() => {
    library.version;
    api.home().then((d) => (data = d));
    api.stats().then((s) => (stats = s));
    loadMixes(true);
  });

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
