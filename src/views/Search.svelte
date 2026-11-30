<script lang="ts">
  import { api, type Album, type Artist, type Track } from "../lib/api";
  import { name, t } from "../lib/i18n.svelte";
  import { nav } from "../lib/state.svelte";
  import AlbumCard from "../components/AlbumCard.svelte";
  import Cover from "../components/Cover.svelte";
  import TrackList from "../components/TrackList.svelte";

  let { q }: { q: string } = $props();
  let res = $state<{ tracks: Track[]; albums: Album[]; artists: Artist[] } | null>(null);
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
  <div class="page-head">
    <div>
      <h1 dir="auto">“{q}”</h1>
      {#if res}<div class="sub">{t("search.results", { n: res.tracks.length + res.albums.length + res.artists.length, ms: Math.round(ms) })}</div>{/if}
    </div>
  </div>
  {#if res}
    {#if res.artists.length}
      <h2 class="section-title">{t("nav.artists")}</h2>
      <div class="artists">
        {#each res.artists as a (a.name)}
          <button class="artist" onclick={() => nav.go({ name: "artist", artist: a.name })}>
            <Cover id={a.cover_album_id} has={a.cover_album_id != null} size="56px" round />
            <span class="ellipsis" dir="auto">{name(a.name)}</span>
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
  <div style="height:48px"></div>
</div>

<style>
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
</style>
