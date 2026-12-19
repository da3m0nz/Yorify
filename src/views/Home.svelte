<script lang="ts">
  import { api, type Album, type Stats } from "../lib/api";
  import { bytes, longDuration } from "../lib/format";
  import { count, t, type Key, sep } from "../lib/i18n.svelte";
  import appIcon from "../assets/icon.png";
  import { library, nav } from "../lib/state.svelte";
  import AlbumCard from "../components/AlbumCard.svelte";
  import Icon from "../components/Icon.svelte";
  import { addFolder } from "./Settings.svelte";

  let data = $state<{ recent: Album[]; played: Album[]; discover: Album[] } | null>(null);
  let stats = $state<Stats | null>(null);

  $effect(() => {
    library.version;
    api.home().then((d) => (data = d));
    api.stats().then((s) => (stats = s));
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
</style>
