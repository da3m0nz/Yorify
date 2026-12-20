<script lang="ts">
  import { api, type Album, type Track } from "../lib/api";
  import { count, name, t, sep } from "../lib/i18n.svelte";
  import { library, player } from "../lib/state.svelte";
  import AlbumCard from "../components/AlbumCard.svelte";
  import Cover from "../components/Cover.svelte";
  import Icon from "../components/Icon.svelte";
  import TrackList from "../components/TrackList.svelte";
  import { startRadio } from "../lib/mixes.svelte";

  let { artist }: { artist: string } = $props();
  let albums = $state<Album[]>([]);
  let top = $state<Track[]>([]);

  $effect(() => {
    library.version;
    api.artist(artist).then((d) => {
      albums = d.albums;
      top = d.top;
    });
  });

  const cover = $derived(albums.find((a) => a.has_cover));
  const songs = $derived(albums.reduce((n, a) => n + a.track_count, 0));

  async function playAll(shuffle: boolean) {
    const all = await Promise.all(albums.map((a) => api.album(a.id)));
    player.playTracks(all.flatMap((d) => d?.tracks ?? []), 0, shuffle);
  }
</script>

<div class="page">
  <div class="hero fade-in" style="--c:{cover?.color ?? 'var(--text-3)'}">
    <Cover id={cover?.id} has={!!cover} size="180px" round shadow />
    <div>
      <div class="kind">{t("kind.artist")}</div>
      <h1><bdi>{name(artist)}</bdi></h1>
      <div class="facts"><bdi>{count(albums.length, "album")}</bdi>{sep()}<bdi>{count(songs, "song")}</bdi></div>
      <div class="buttons">
        <button class="btn primary" onclick={() => playAll(false)}><Icon name="play" size={16} /> {t("action.play")}</button>
        <button class="btn" onclick={() => playAll(true)}><Icon name="shuffle" size={16} /> {t("action.shuffle")}</button>
        <button class="btn" onclick={() => startRadio({ artist })}><Icon name="radio" size={16} /> {t("radio.artist")}</button>
      </div>
    </div>
  </div>

  {#if top.length && top.some((tr) => tr.play_count > 0)}
    <h2 class="section-title">{t("artist.topSongs")}</h2>
    <TrackList tracks={top.slice(0, 5)} showCover showArtist={false} />
  {/if}

  <h2 class="section-title">{t("nav.albums")}</h2>
  <div class="grid">
    {#each albums as a (a.id)}
      <AlbumCard album={a} showArtist={false} />
    {/each}
  </div>
  <div style="height:48px"></div>
</div>

<style>
  .hero {
    display: flex;
    align-items: flex-end;
    gap: 32px;
    padding: 64px 32px 32px;
    background: color-mix(in srgb, var(--c) 22%, var(--bg));
    border-bottom: 1px solid var(--border);
  }
  .kind {
    font-size: 13px;
    font-weight: 600;
    color: var(--text-2);
  }
  h1 {
    margin: 6px 0 4px;
    font-size: clamp(28px, 5vw, 56px);
    font-weight: 800;
    line-height: 1.05;
  }
  .facts {
    color: var(--text-2);
  }
  .buttons {
    display: flex;
    gap: 8px;
    margin-top: 16px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(168px, 1fr));
    gap: 24px;
    padding: 0 32px;
  }
</style>
