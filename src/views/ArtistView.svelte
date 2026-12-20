<script lang="ts">
  import { api, type Album, type ArtistOnline, type Track } from "../lib/api";
  import { count, name, t, sep, type Key } from "../lib/i18n.svelte";
  import { library, nav, player } from "../lib/state.svelte";
  import { openUrl } from "../lib/open";
  import AlbumCard from "../components/AlbumCard.svelte";
  import Cover from "../components/Cover.svelte";
  import Icon from "../components/Icon.svelte";
  import TrackList from "../components/TrackList.svelte";
  import { startRadio } from "../lib/mixes.svelte";

  let { artist }: { artist: string } = $props();
  let albums = $state<Album[]>([]);
  let top = $state<Track[]>([]);
  let online = $state<ArtistOnline | null>(null);
  let onlineState = $state<"off" | "loading" | "done" | "failed">("off");
  let bioOpen = $state(false);
  let photoFailed = $state(false);

  $effect(() => {
    library.version;
    api.artist(artist).then((d) => {
      albums = d.albums;
      top = d.top;
    });
  });

  // The photo, biography and discography come from the internet (kept for a week).
  $effect(() => {
    const a = artist;
    if (/^various/i.test(a) || !a.trim()) return;
    api.appSettings().then((s) => {
      if (!s.artist_online || a !== artist) return;
      onlineState = "loading";
      api.artistOnline(a).then(
        (o) => {
          if (a !== artist) return;
          online = o;
          onlineState = "done";
        },
        () => (onlineState = "failed"),
      );
    });
  });

  const cover = $derived(albums.find((a) => a.has_cover));
  const songs = $derived(albums.reduce((n, a) => n + a.track_count, 0));
  const photo = $derived(!photoFailed ? online?.info.photo : null);

  // Studio albums, then EPs and singles, then live albums and compilations; newest first.
  const groups = $derived.by(() => {
    const d = online?.discography ?? [];
    const by = (f: (r: (typeof d)[number]) => boolean) => d.filter(f).slice().reverse();
    return [
      { key: "artist.studio", list: by((r) => r.kind === "Album" && !r.extra.length) },
      { key: "artist.epsSingles", list: by((r) => (r.kind === "EP" || r.kind === "Single") && !r.extra.length) },
      { key: "artist.liveOther", list: by((r) => r.extra.length > 0) },
    ].filter((g) => g.list.length);
  });
  const missing = $derived(online?.discography.filter((r) => r.kind === "Album" && !r.extra.length && r.album_id == null).length ?? 0);

  async function playAll(shuffle: boolean) {
    const all = await Promise.all(albums.map((a) => api.album(a.id)));
    player.playTracks(all.flatMap((d) => d?.tracks ?? []), 0, shuffle);
  }
  const year = (d: string) => d.slice(0, 4);
  const coverOf = (id: string) => `https://coverartarchive.org/release-group/${id}/front-250`;
  let broken = $state<Record<string, boolean>>({});
</script>

<div class="page">
  <div class="hero fade-in" style="--c:{cover?.color ?? 'var(--text-3)'}">
    {#if photo}
      <img class="photo" src={photo} alt="" width="180" height="180" onerror={() => (photoFailed = true)} />
    {:else}
      <Cover id={cover?.id} has={!!cover} size="180px" round shadow />
    {/if}
    <div class="text">
      <div class="kind">{t("kind.artist")}</div>
      <h1><bdi>{name(artist)}</bdi></h1>
      <div class="facts">
        <bdi>{count(albums.length, "album")}</bdi>{sep()}<bdi>{count(songs, "song")}</bdi>
        {#if online?.info.about}{sep()}<bdi>{online.info.about}</bdi>{/if}
      </div>
      <div class="buttons">
        <button class="btn primary" onclick={() => playAll(false)}><Icon name="play" size={16} /> {t("action.play")}</button>
        <button class="btn" onclick={() => playAll(true)}><Icon name="shuffle" size={16} /> {t("action.shuffle")}</button>
        <button class="btn" onclick={() => startRadio({ artist })}><Icon name="radio" size={16} /> {t("radio.artist")}</button>
      </div>
    </div>
  </div>

  {#if online?.info.bio}
    <section class="about">
      <h2 class="section-title">{t("artist.about")}</h2>
      <p class="bio" class:open={bioOpen} dir="auto">{online.info.bio}</p>
      <div class="bio-links">
        {#if online.info.bio.length > 320}
          <button class="link-btn" aria-expanded={bioOpen} onclick={() => (bioOpen = !bioOpen)}>{bioOpen ? t("artist.less") : t("artist.more")}</button>
        {/if}
        {#if online.info.wiki_url}
          <button class="link-btn quiet" onclick={() => openUrl(online!.info.wiki_url!)}><Icon name="globe" size={14} /> {t("artist.fromWikipedia")}</button>
        {/if}
      </div>
    </section>
  {/if}

  {#if top.length && top.some((tr) => tr.play_count > 0)}
    <h2 class="section-title">{t("artist.topSongs")}</h2>
    <TrackList tracks={top.slice(0, 5)} showCover showArtist={false} />
  {/if}

  <h2 class="section-title">{t("artist.inLibrary")}</h2>
  <div class="grid">
    {#each albums as a (a.id)}
      <AlbumCard album={a} showArtist={false} />
    {/each}
  </div>

  {#if groups.length}
    <div class="disc-head">
      <h2 class="section-title">{t("artist.discography")}</h2>
      {#if missing}<span class="hint">{t("artist.missing", { n: missing })}</span>{/if}
    </div>
    {#each groups as g (g.key)}
      <h3 class="group-title">{t(g.key as Key)}</h3>
      <div class="grid">
        {#each g.list as r (r.id)}
          <button
            class="release"
            class:owned={r.album_id != null}
            onclick={() => (r.album_id != null ? nav.go({ name: "album", id: r.album_id }) : openUrl(`https://musicbrainz.org/release-group/${r.id}`))}
          >
            <div class="art">
              {#if !broken[r.id]}
                <img src={coverOf(r.id)} alt="" loading="lazy" onerror={() => (broken[r.id] = true)} />
              {:else}
                <div class="blank"><Icon name="album" size={32} /></div>
              {/if}
              {#if r.album_id != null}<span class="badge"><Icon name="check" size={12} /> {t("artist.have")}</span>{/if}
            </div>
            <div class="title ellipsis"><bdi>{r.title}</bdi></div>
            <div class="sub tabular">{year(r.date) || "—"}{#if r.extra.length}{sep()}{r.extra.join(", ")}{/if}</div>
          </button>
        {/each}
      </div>
    {/each}
    <p class="credit hint">{t("artist.fromMusicBrainz")}</p>
  {:else if onlineState === "loading"}
    <p class="hint pad" role="status">{t("artist.loading")}</p>
  {/if}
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
  .photo {
    width: 180px;
    height: 180px;
    border-radius: 50%;
    object-fit: cover;
    box-shadow: var(--shadow);
    flex-shrink: 0;
    background: var(--bg-hover);
  }
  .text {
    min-width: 0;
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
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 16px;
  }
  .about {
    padding: 0 32px;
  }
  .about .section-title {
    padding-inline: 0;
  }
  .bio {
    max-width: 72ch;
    margin: 0;
    line-height: 1.6;
    color: var(--text-2);
    display: -webkit-box;
    -webkit-line-clamp: 4;
    line-clamp: 4;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .bio.open {
    display: block;
  }
  .bio-links {
    display: flex;
    gap: 16px;
    margin-top: 8px;
  }
  .link-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 13px;
    font-weight: 600;
    color: var(--text);
  }
  .link-btn.quiet {
    color: var(--text-2);
    font-weight: 500;
  }
  .link-btn:hover {
    text-decoration: underline;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(168px, 1fr));
    gap: 24px;
    padding: 0 32px;
  }
  .disc-head {
    display: flex;
    align-items: baseline;
    gap: 16px;
  }
  .group-title {
    margin: 8px 32px 12px;
    font-size: 14px;
    font-weight: 600;
    color: var(--text-2);
  }
  .group-title ~ .grid {
    margin-bottom: 16px;
  }
  .release {
    text-align: start;
    min-width: 0;
    display: block;
    border-radius: var(--radius);
  }
  .release:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 4px;
  }
  .release .art {
    position: relative;
    aspect-ratio: 1;
    border-radius: var(--radius);
    overflow: hidden;
    background: var(--bg-hover);
    margin-bottom: 8px;
  }
  .release:not(.owned) .art img,
  .release:not(.owned) .blank {
    opacity: 0.55;
    filter: grayscale(0.6);
    transition: opacity 0.15s ease, filter 0.15s ease;
  }
  .release:not(.owned):hover .art img {
    opacity: 1;
    filter: none;
  }
  .release img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .blank {
    width: 100%;
    height: 100%;
    display: grid;
    place-items: center;
    color: var(--text-3);
  }
  .badge {
    position: absolute;
    inset-inline-start: 8px;
    bottom: 8px;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 8px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 600;
    background: var(--accent);
    color: var(--on-accent);
  }
  .release .title {
    font-weight: 600;
    font-size: 14px;
  }
  .release:not(.owned) .title {
    color: var(--text-2);
  }
  .release .sub {
    font-size: 13px;
    color: var(--text-2);
  }
  .credit,
  .pad {
    padding: 8px 32px 0;
  }
  @media (prefers-reduced-motion: reduce) {
    .release .art img {
      transition: none;
    }
  }
</style>
