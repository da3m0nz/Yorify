<script lang="ts">
  import { api, type Album, type Artist, type Track } from "../lib/api";
  import { name, t } from "../lib/i18n.svelte";
  import { nav, player } from "../lib/state.svelte";
  import { compact } from "../lib/layout.svelte";
  import Icon from "../components/Icon.svelte";
  import AlbumCard from "../components/AlbumCard.svelte";
  import Cover from "../components/Cover.svelte";
  import TrackList from "../components/TrackList.svelte";

  let { q }: { q: string } = $props();
  let res = $state<{ tracks: Track[]; albums: Album[]; artists: Artist[]; expression: boolean } | null>(null);
  // Expressions can match thousands of songs; the list shows the first ones, Play plays them all.
  const SHOWN = 500;
  let ms = $state(0);
  let seq = 0;

  $effect(() => {
    const query = q;
    const n = ++seq;
    const t0 = performance.now();
    api.search(query).then((r) => {
      if (n !== seq) return; // a newer keystroke already answered
      res = r;
      ms = performance.now() - t0;
    });
  });
</script>

<div class="page">
  {#if compact()}
    <!-- The sidebar has no search box when it shows icons only. -->
    <label class="search">
      <Icon name="search" size={16} />
      <!-- svelte-ignore a11y_autofocus -->
      <input
        id="page-search"
        value={q}
        autofocus
        oninput={(e) => nav.replace({ name: "search", q: (e.target as HTMLInputElement).value })}
        placeholder={t("nav.search")}
        aria-label={t("nav.search")}
        spellcheck="false"
        dir="auto"
      />
    </label>
  {/if}
  <div class="page-head">
    <div>
      <h1 dir="auto">“{q}”</h1>
      {#if res?.expression}<div class="sub">{t("search.matches", { n: res.tracks.length, ms: Math.round(ms) })}</div>
      {:else if res}<div class="sub">{t("search.results", { n: res.tracks.length + res.albums.length + res.artists.length, ms: Math.round(ms) })}</div>{/if}
    </div>
    {#if res?.expression && res.tracks.length}
      <div class="actions">
        <button class="btn primary" onclick={() => player.playTracks(res!.tracks)}><Icon name="play" size={16} /> {t("action.play")}</button>
        <button class="btn" onclick={() => player.playTracks(res!.tracks, 0, true)}><Icon name="shuffle" size={16} /> {t("action.shuffle")}</button>
      </div>
    {/if}
  </div>
  {#if res?.expression}
    {#if res.tracks.length}
      <TrackList tracks={res.tracks.slice(0, SHOWN)} showCover />
      {#if res.tracks.length > SHOWN}<p class="more">{t("search.more", { shown: SHOWN, n: res.tracks.length })}</p>{/if}
    {/if}
    {#if res.albums.length}
      <h2 class="section-title">{t("nav.albums")}</h2>
      <div class="grid">
        {#each res.albums as a (a.id)}<AlbumCard album={a} />{/each}
      </div>
    {/if}
    {#if !res.tracks.length}
      <div class="empty"><h2>{t("search.none")}</h2><p>{t("search.noneExpression")}</p></div>
    {/if}
  {:else if res}
    {#if res.artists.length}
      <h2 class="section-title">{t("nav.artists")}</h2>
      <div class="artists">
        {#each res.artists as a (a.name)}
          <button class="artist" onclick={() => nav.go({ name: "artist", artist: a.name })}>
            <Cover id={a.cover_album_id} has={a.cover_album_id != null} size="56px" round />
            <span class="ellipsis"><bdi>{name(a.name)}</bdi></span>
          </button>
        {/each}
      </div>
    {/if}
    {#if res.tracks.length}
      <h2 class="section-title">{t("nav.songs")}</h2>
      <TrackList tracks={res.tracks.slice(0, 20)} showCover />
    {/if}
    {#if res.albums.length}
      <h2 class="section-title">{t("nav.albums")}</h2>
      <div class="grid">
        {#each res.albums as a (a.id)}<AlbumCard album={a} />{/each}
      </div>
    {/if}
    {#if !res.tracks.length && !res.albums.length && !res.artists.length}
      <div class="empty"><h2>{t("search.none")}</h2><p>{t("search.noneText")}</p></div>
    {/if}
  {/if}
  <p class="tip">{t("search.tip")} <code>genre is jazz and year &gt; 1990</code> · <code>rating &gt;= 4 and format is flac</code> · <code>added within 30</code></p>
  <div style="height:48px"></div>
</div>

<style>
  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 48px 32px 0;
    max-width: 480px;
    height: 40px;
    padding: 0 12px;
    border-radius: var(--radius-sm);
    background: var(--bg-active);
    color: var(--text-2);
  }
  .search:focus-within {
    box-shadow: 0 0 0 2px var(--accent);
  }
  .search input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: none;
    outline: none;
    color: var(--text);
    font: inherit;
  }
  .artists {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    padding: 0 32px;
  }
  .artist {
    display: flex;
    align-items: center;
    gap: 12px;
    padding-block: 8px;
    padding-inline: 8px 16px;
    border-radius: 999px;
    background: var(--bg-hover);
    max-width: 280px;
    font-weight: 600;
  }
  .artist:hover {
    background: var(--bg-active);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(168px, 1fr));
    gap: 24px;
    padding: 0 32px;
  }
  .actions {
    display: flex;
    gap: 8px;
  }
  .more,
  .tip {
    padding: 0 32px;
    font-size: 13px;
    color: var(--text-3);
  }
  .tip {
    margin-top: 32px;
  }
  .tip code {
    font-family: ui-monospace, monospace;
    font-size: 12px;
    padding: 2px 6px;
    border-radius: 6px;
    background: var(--bg-active);
    color: var(--text-2);
  }
</style>
