<script lang="ts">
  import { api, type Album, type Track } from "../lib/api";
  import { longDuration } from "../lib/format";
  import { count, name, t, dot } from "../lib/i18n.svelte";
  import { library, nav, openArtwork, openMenu, openTagEditor, player, toast, modal } from "../lib/state.svelte";
  import Cover from "../components/Cover.svelte";
  import Icon from "../components/Icon.svelte";
  import TrackList from "../components/TrackList.svelte";

  let { id }: { id: number } = $props();
  let album = $state<Album | null>(null);
  let tracks = $state<Track[]>([]);
  let missing = $state(false);

  $effect(() => {
    library.version;
    api.album(id).then((d) => {
      missing = !d;
      if (d) {
        album = d.album;
        tracks = d.tracks;
      }
    });
  });

  // Artists that differ from the album artist are shown per track (compilations).
  const tint = localStorage.getItem("tintNow") !== "0";
  const mixed = $derived(new Set(tracks.map((tr) => tr.artist.toLowerCase())).size > 1);
  // Album DR: the rounded mean of its songs, once they have all been checked.
  const dr = $derived(tracks.length && tracks.every((tr) => tr.dr != null) ? Math.round(tracks.reduce((a, tr) => a + tr.dr!, 0) / tracks.length) : null);
  const hires = $derived(tracks.some((tr) => (tr.bit_depth ?? 0) > 16 || (tr.sample_rate ?? 0) > 48000));
</script>

<div class="page" class:tinted={tint && !!album?.color} style={album?.color ? `--c:${album.color}` : undefined}>
  {#if album}
    <div class="hero fade-in" class:flat={!(tint && album.color)} style="--c:{album.color ?? 'var(--text-3)'}">
      <Cover id={album.id} has={album.has_cover} title={album.title} size="232px" radius="var(--radius)" shadow />
      <div class="info">
        <div class="kind">{t("kind.album")}</div>
        <h1><bdi>{name(album.title)}</bdi></h1>
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div class="artist link" onclick={() => album && nav.go({ name: "artist", artist: album.artist })}>
          <bdi>{name(album.artist)}</bdi>
        </div>
        <div class="facts">
          <!-- Each fact is isolated so names in any script keep their order. -->
          {#each [album.genre, album.year && String(album.year), count(album.track_count, "song"), longDuration(album.duration_ms)].filter(Boolean) as fact, i}
            {#if i > 0}<span aria-hidden="true">{dot()}</span>{/if}<bdi>{fact}</bdi>
          {/each}
          {#if album.best_format}
            <span class="badge" class:hires>{album.best_format}</span>
          {/if}
          {#if dr != null}
            <span class="badge" title={t("check.albumDr")}>DR{dr}</span>
          {/if}
        </div>
        <div class="buttons">
          <button class="btn primary" onclick={() => player.playTracks(tracks)}><Icon name="play" size={16} /> {t("action.play")}</button>
          <button class="btn" onclick={() => player.playTracks(tracks, 0, true)}><Icon name="shuffle" size={16} /> {t("action.shuffle")}</button>
          <button
            class="icon-btn"
            aria-label={t("action.addToQueue")}
            onclick={() => api.enqueue(tracks.map((tr) => tr.id), false).then(() => toast(t("toast.addedToQueue")))}
          >
            <Icon name="queue" size={18} />
          </button>
          <button
            class="icon-btn"
            aria-label={t("action.editTags")}
            onclick={(e) =>
              openMenu(e, [
                { label: t("action.editTags"), action: () => openTagEditor(tracks.map((x) => x.id)) },
                { label: t("action.findArtwork"), action: () => album && openArtwork(album.id, album.title) },
                { label: t("action.convert"), action: () => (modal.convert = tracks.map((x) => x.id)) },
              ])}
          >
            <Icon name="more" size={20} stroke={3} />
          </button>
        </div>
      </div>
    </div>
    <TrackList {tracks} showAlbum={false} showArtist={mixed} albumNumbers discHeaders />
    <div style="height:48px"></div>
  {:else if missing}
    <div class="empty"><h2>{t("album.notFound")}</h2><p>{t("album.notFoundText")}</p></div>
  {/if}
</div>

<style>
  .hero {
    display: flex;
    align-items: flex-end;
    gap: 32px;
    padding: 64px 32px 32px;
    margin-bottom: 16px;
  }
  .hero.flat {
    background: color-mix(in srgb, var(--c) 22%, var(--bg));
    border-bottom: 1px solid var(--border);
  }
  .info {
    min-width: 0;
  }
  .kind {
    font-size: 13px;
    font-weight: 600;
    color: var(--text-2);
  }
  h1 {
    margin: 6px 0 4px;
    font-size: clamp(26px, 4vw, 44px);
    font-weight: 800;
    line-height: 1.1;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .artist {
    display: inline-block;
    font-size: 18px;
    font-weight: 600;
    color: var(--accent-text);
  }
  .facts {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 8px;
    color: var(--text-2);
    font-size: 13px;
  }
  .buttons {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin-top: 24px;
  }
</style>
