<script lang="ts">
  // The year in music, as story pages: minutes, genres, artists, songs and
  // listening habits, with a card to share and a playlist of the top songs.
  import { onMount } from "svelte";
  import { api, coverUrl, type Listening } from "../lib/api";
  import { name, num, t } from "../lib/i18n.svelte";
  import { library, modal, player, toast } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";

  let { year }: { year: number } = $props();
  type Extra = Awaited<ReturnType<typeof api.yearExtra>>;
  let d = $state<Listening | null>(null);
  let prev = $state<Listening | null>(null);
  let extra = $state<Extra | null>(null);
  let userName = $state("");
  let at = $state(0);
  let paused = $state(false);
  let root: HTMLDivElement;
  const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const PAGE_MS = 8000;

  onMount(() => {
    const offset = -new Date().getTimezoneOffset() * 60;
    const span = (y: number): [number, number] => [new Date(y, 0, 1).getTime() / 1000, new Date(y + 1, 0, 1).getTime() / 1000];
    const [from, to] = span(year);
    const [pf, pt] = span(year - 1);
    Promise.all([api.listening(from, to, offset), api.listening(pf, pt, offset), api.yearExtra(from, to, offset), api.appSettings()]).then(([a, b, x, s]) => {
      d = a;
      prev = b;
      extra = x;
      userName = s.user_name.trim();
    });
    root.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") close();
      else if (e.key === "ArrowRight" || e.key === " ") go(1);
      else if (e.key === "ArrowLeft") go(-1);
      else return;
      e.preventDefault();
      e.stopPropagation();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  });

  const close = () => (modal.wrapped = null);

  const pages = $derived.by(() => {
    if (!d || !d.plays) return [] as string[];
    const p = ["intro", "minutes"];
    if (d.top_genres.length) p.push("genres");
    if (d.top_artists.length) p.push("artist", "artists");
    if (d.top_songs.length) p.push("song", "songs");
    p.push("habits", "end");
    return p;
  });
  const page = $derived(pages[at] ?? "");

  function go(step: number) {
    const n = at + step;
    if (n >= pages.length) return close();
    at = Math.max(0, n);
  }

  // Pages move on by themselves; holding the pointer down pauses.
  $effect(() => {
    at;
    if (reduced || paused || !pages.length || at >= pages.length - 1) return;
    const timer = setTimeout(() => go(1), PAGE_MS);
    return () => clearTimeout(timer);
  });

  function tap(e: MouseEvent) {
    const r = root.getBoundingClientRect();
    go(e.clientX - r.left < r.width / 3 ? -1 : 1);
  }

  const minutes = $derived(Math.round((d?.ms ?? 0) / 60_000));
  const change = $derived(prev && prev.ms > 0 && d ? Math.round(((d.ms - prev.ms) / prev.ms) * 100) : null);
  const busiest = $derived(d?.months.slice().sort((a, b) => b.ms - a.ms)[0]);
  const monthName = (m: string) => {
    const [y, mo] = m.split("-").map(Number);
    return new Intl.DateTimeFormat("en", { month: "long" }).format(new Date(y, mo - 1, 1));
  };
  const hourName = (h: number) => new Intl.DateTimeFormat("en", { hour: "numeric" }).format(new Date(2000, 0, 1, h));
  const art = $derived(d?.top_albums[0]?.[0].cover_album_id ?? d?.top_songs[0]?.[0].album_id ?? null);
  const maxGenre = $derived(Math.max(1, ...(d?.top_genres ?? []).map((g) => g.plays)));

  async function savePlaylist() {
    if (!extra?.top_ids.length) return;
    const title = t("wrapped.playlistName", { year: String(year) });
    await api.createPlaylist(title, extra.top_ids);
    await library.loadPlaylists();
    toast(t("toast.created", { name: title }));
  }
  function playTop() {
    if (extra?.top_ids.length) player.playIds(extra.top_ids);
  }
  function share() {
    close();
    modal.recap = "year";
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div
  class="wrapped"
  class:reduced
  bind:this={root}
  role="dialog"
  aria-modal="true"
  aria-label={t("wrapped.title", { year: String(year) })}
  tabindex="-1"
  onpointerdown={() => (paused = true)}
  onpointerup={() => (paused = false)}
  onpointerleave={() => (paused = false)}
>
  {#if art != null}<img class="backdrop" src={coverUrl(art)} alt="" aria-hidden="true" />{/if}
  <div class="shade"></div>

  <div class="bars" aria-hidden="true">
    {#each pages as p, i (p)}
      <div class="bar">
        <div class="fill" class:done={i < at} class:now={i === at && !paused && at < pages.length - 1} style="--ms:{PAGE_MS}ms"></div>
      </div>
    {/each}
  </div>
  <button class="icon-btn close" aria-label={t("action.close")} onclick={close}><Icon name="close" size={20} /></button>

  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="stage" onclick={tap}>
    {#if !d}
      <p class="lead" role="status">{t("wrapped.loading")}</p>
    {:else if !d.plays}
      <div class="page">
        <h1>{t("wrapped.emptyTitle", { year: String(year) })}</h1>
        <p class="lead">{t("wrapped.empty")}</p>
      </div>
    {:else}
      {#key at}
        <div class="page" aria-live="polite">
          {#if page === "intro"}
            <div class="kicker">{t("wrapped.kicker", { year: String(year) })}</div>
            <h1>{userName ? t("wrapped.introName", { name: userName }) : t("wrapped.intro")}</h1>
            <p class="lead">{t("wrapped.tap")}</p>
          {:else if page === "minutes"}
            <div class="kicker">{t("wrapped.minutesKicker")}</div>
            <div class="huge tabular">{num(minutes)}</div>
            <h2>{t("wrapped.minutes")}</h2>
            <p class="lead">
              {t("wrapped.minutesText", { plays: num(d.plays), songs: num(d.songs), artists: num(d.artists) })}
              {#if change != null && change !== 0}<br />{t(change > 0 ? "wrapped.more" : "wrapped.less", { n: Math.abs(change), year: String(year - 1) })}{/if}
            </p>
          {:else if page === "genres"}
            <div class="kicker">{t("wrapped.genresKicker")}</div>
            <h1>{t("wrapped.genres", { genre: d.top_genres[0].name })}</h1>
            <ol class="ranks">
              {#each d.top_genres.slice(0, 5) as g, i (g.name)}
                <li style="--i:{i}">
                  <span class="n tabular">{i + 1}</span>
                  <span class="label"><bdi>{g.name}</bdi><span class="meter"><span style="width:{(g.plays / maxGenre) * 100}%"></span></span></span>
                </li>
              {/each}
            </ol>
          {:else if page === "artist"}
            {@const a = d.top_artists[0]}
            <div class="kicker">{t("wrapped.artistKicker")}</div>
            {#if a.cover_album_id != null}<img class="round" src={coverUrl(a.cover_album_id)} alt="" />{/if}
            <h1><bdi>{name(a.name)}</bdi></h1>
            <p class="lead">{t("wrapped.artistText", { plays: num(a.plays), hours: num(Math.max(1, Math.round(a.ms / 3_600_000))) })}</p>
          {:else if page === "artists"}
            <div class="kicker">{t("wrapped.artistsKicker")}</div>
            <ol class="ranks">
              {#each d.top_artists.slice(0, 5) as a, i (a.name)}
                <li style="--i:{i}">
                  <span class="n tabular">{i + 1}</span>
                  {#if a.cover_album_id != null}<img src={coverUrl(a.cover_album_id)} alt="" class="thumb round-thumb" />{/if}
                  <span class="label"><bdi>{name(a.name)}</bdi><small class="tabular">{t("recap.playsShort", { n: a.plays })}</small></span>
                </li>
              {/each}
            </ol>
          {:else if page === "song"}
            {@const [s, plays] = d.top_songs[0]}
            <div class="kicker">{t("wrapped.songKicker")}</div>
            {#if s.has_cover}<img class="square" src={coverUrl(s.album_id)} alt="" />{/if}
            <h1><bdi>{s.title}</bdi></h1>
            <p class="lead"><bdi>{name(s.artist)}</bdi> · {t("recap.playsShort", { n: plays })}</p>
            <button class="pill" onclick={(e) => { e.stopPropagation(); player.playIds([s.id]); }}><Icon name="play" size={16} /> {t("action.play")}</button>
          {:else if page === "songs"}
            <div class="kicker">{t("wrapped.songsKicker")}</div>
            <ol class="ranks">
              {#each d.top_songs.slice(0, 5) as [s, plays], i (s.id)}
                <li style="--i:{i}">
                  <span class="n tabular">{i + 1}</span>
                  {#if s.has_cover}<img src={coverUrl(s.album_id)} alt="" class="thumb" />{/if}
                  <span class="label"><bdi>{s.title}</bdi><small><bdi>{name(s.artist)}</bdi> · {t("recap.playsShort", { n: plays })}</small></span>
                </li>
              {/each}
            </ol>
            <button class="pill" onclick={(e) => { e.stopPropagation(); savePlaylist(); }}><Icon name="plus" size={16} /> {t("wrapped.save")}</button>
          {:else if page === "habits"}
            <div class="kicker">{t("wrapped.habitsKicker")}</div>
            <ul class="facts">
              {#if busiest}<li><b>{monthName(busiest.month)}</b><span>{t("wrapped.busiest")}</span></li>{/if}
              {#if extra?.top_hour != null}<li><b>{hourName(extra.top_hour)}</b><span>{t("wrapped.hour")}</span></li>{/if}
              {#if extra}<li><b class="tabular">{num(extra.days)}</b><span>{t("wrapped.days")}</span></li>{/if}
              {#if extra?.new_artists}<li><b class="tabular">{num(extra.new_artists)}</b><span>{t("wrapped.newArtists")}</span></li>{/if}
            </ul>
          {:else if page === "end"}
            <div class="kicker">{t("wrapped.kicker", { year: String(year) })}</div>
            <h1>{t("wrapped.end")}</h1>
            <p class="lead">{t("wrapped.endText")}</p>
            <div class="end-buttons">
              <button class="pill" onclick={(e) => { e.stopPropagation(); playTop(); }}><Icon name="play" size={16} /> {t("wrapped.playTop")}</button>
              <button class="pill ghost" onclick={(e) => { e.stopPropagation(); savePlaylist(); }}><Icon name="plus" size={16} /> {t("wrapped.save")}</button>
              {#if year === new Date().getFullYear()}
                <button class="pill ghost" onclick={(e) => { e.stopPropagation(); share(); }}><Icon name="share" size={16} /> {t("wrapped.share")}</button>
              {/if}
            </div>
          {/if}
        </div>
      {/key}
    {/if}
  </div>
  <div class="hint">{t("wrapped.hint")}</div>
</div>

<style>
  .wrapped {
    position: fixed;
    inset: 0;
    z-index: 210;
    overflow: hidden;
    background: #14140f;
    color: #f2f1ec;
    outline: none;
    animation: fade 0.3s ease-out;
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  .backdrop {
    position: absolute;
    inset: -10%;
    width: 120%;
    height: 120%;
    object-fit: cover;
    filter: blur(80px) saturate(1.4);
    opacity: 0.5;
  }
  .shade {
    position: absolute;
    inset: 0;
    background: linear-gradient(180deg, rgba(20, 20, 15, 0.2), rgba(20, 20, 15, 0.75));
  }
  .bars {
    position: absolute;
    top: 16px;
    left: 24px;
    right: 72px;
    display: flex;
    gap: 6px;
    z-index: 2;
  }
  .bar {
    flex: 1;
    height: 3px;
    border-radius: 2px;
    background: rgba(255, 255, 255, 0.25);
    overflow: hidden;
  }
  .fill {
    height: 100%;
    background: #fff;
    transform: scaleX(0);
    transform-origin: left;
  }
  .fill.done {
    transform: scaleX(1);
  }
  .fill.now {
    animation: grow var(--ms) linear forwards;
  }
  @keyframes grow {
    to {
      transform: scaleX(1);
    }
  }
  .close {
    position: absolute;
    top: 8px;
    right: 16px;
    z-index: 2;
    color: inherit;
    background: rgba(255, 255, 255, 0.1);
  }
  .stage {
    position: absolute;
    top: 48px;
    right: 0;
    bottom: 48px;
    left: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow-y: auto;
    padding: 0 48px;
    cursor: default;
  }
  .page {
    max-width: 720px;
    width: 100%;
    margin: auto;
    text-align: center;
    animation: rise 0.5s cubic-bezier(0.2, 0.8, 0.2, 1);
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(16px);
    }
  }
  .kicker {
    font-size: 13px;
    font-weight: 600;
    letter-spacing: 0.12em;
    text-transform: uppercase;
    opacity: 0.7;
    margin-bottom: 16px;
  }
  h1 {
    margin: 0 0 16px;
    font-size: clamp(32px, 5.5vw, 64px);
    font-weight: 800;
    line-height: 1.05;
    letter-spacing: -0.02em;
    overflow-wrap: anywhere;
  }
  h2 {
    margin: 0 0 16px;
    font-size: clamp(22px, 3vw, 32px);
    font-weight: 700;
  }
  .huge {
    font-size: clamp(72px, 14vw, 168px);
    font-weight: 800;
    line-height: 1.05;
    letter-spacing: -0.03em;
    margin-bottom: 8px;
  }
  .lead {
    font-size: 18px;
    line-height: 1.5;
    opacity: 0.8;
    margin: 0 0 24px;
  }
  .round,
  .square {
    width: min(36vh, 280px);
    height: min(36vh, 280px);
    object-fit: cover;
    box-shadow: 0 24px 64px rgba(0, 0, 0, 0.5);
    margin-bottom: 24px;
  }
  .round {
    border-radius: 50%;
  }
  .square {
    border-radius: 16px;
  }
  .ranks {
    list-style: none;
    margin: 8px auto 24px;
    padding: 0;
    max-width: 520px;
    text-align: start;
  }
  .ranks li {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 8px 0;
    animation: rise 0.5s cubic-bezier(0.2, 0.8, 0.2, 1) both;
    animation-delay: calc(var(--i) * 90ms + 150ms);
  }
  .n {
    width: 28px;
    font-size: 22px;
    font-weight: 800;
    opacity: 0.6;
    text-align: end;
  }
  .thumb {
    width: 52px;
    height: 52px;
    border-radius: 8px;
    object-fit: cover;
    flex-shrink: 0;
  }
  .round-thumb {
    border-radius: 50%;
  }
  .label {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
    font-size: 20px;
    font-weight: 700;
  }
  .label bdi {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .label small {
    font-size: 14px;
    font-weight: 500;
    opacity: 0.7;
  }
  .meter {
    display: block;
    height: 6px;
    margin-top: 6px;
    border-radius: 3px;
    background: rgba(255, 255, 255, 0.15);
    overflow: hidden;
  }
  .meter span {
    display: block;
    height: 100%;
    border-radius: 3px;
    background: var(--accent);
  }
  .facts {
    list-style: none;
    padding: 0;
    margin: 0 auto;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 32px 48px;
    max-width: 560px;
  }
  .facts li {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .facts b {
    font-size: clamp(28px, 4vw, 44px);
    font-weight: 800;
  }
  .facts span {
    opacity: 0.75;
  }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 12px 24px;
    border-radius: 999px;
    background: #fff;
    color: #14140f;
    font-weight: 600;
    font-size: 15px;
  }
  .pill.ghost {
    background: rgba(255, 255, 255, 0.12);
    color: inherit;
  }
  .pill:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 3px;
  }
  .end-buttons {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 12px;
  }
  .hint {
    position: absolute;
    bottom: 16px;
    width: 100%;
    text-align: center;
    font-size: 12px;
    opacity: 0.55;
  }
  .reduced,
  .reduced .page,
  .reduced .ranks li {
    animation: none;
  }
  .reduced .fill.now {
    animation: none;
  }
</style>
