<script lang="ts">
  import { api, type Listening } from "../lib/api";
  import { longDuration } from "../lib/format";
  import { count, i18n, name, num, t } from "../lib/i18n.svelte";
  import { library, nav, player } from "../lib/state.svelte";
  import Cover from "../components/Cover.svelte";

  type Period = "month" | "year" | "all";
  let period = $state<Period>("month");
  let year = $state(new Date().getFullYear());
  let data = $state<Listening | null>(null);

  /** The chosen period in Unix seconds, in the listener's own time zone. */
  function range(): [number, number] {
    const now = new Date();
    if (period === "month") {
      const a = new Date(now.getFullYear(), now.getMonth(), 1);
      const b = new Date(now.getFullYear(), now.getMonth() + 1, 1);
      return [a.getTime() / 1000, b.getTime() / 1000];
    }
    if (period === "year") return [new Date(year, 0, 1).getTime() / 1000, new Date(year + 1, 0, 1).getTime() / 1000];
    return [0, Math.floor(now.getTime() / 1000) + 86_400];
  }

  $effect(() => {
    library.version;
    period;
    year;
    const [from, to] = range();
    const offset = -new Date().getTimezoneOffset() * 60;
    api.listening(Math.floor(from), Math.floor(to), offset).then((d) => (data = d));
  });

  const monthLabel = (m: string) => {
    const [y, mo] = m.split("-").map(Number);
    const loc = i18n.lang === "fa" ? "fa-IR-u-ca-gregory" : "en";
    return new Intl.DateTimeFormat(loc, { month: "short", year: period === "all" ? "2-digit" : undefined }).format(new Date(y, mo - 1, 1));
  };
  const maxMonth = $derived(Math.max(1, ...(data?.months ?? []).map((m) => m.ms)));
  const hours = (ms: number) => (ms >= 3_600_000 ? t("stats.hours", { n: Math.round(ms / 3_600_000) }) : t("stats.minutes", { n: Math.round(ms / 60_000) }));
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>{t("stats.title")}</h1>
      <div class="sub">{t("stats.text")}</div>
    </div>
    <div class="tools">
      <div class="segmented" role="group" aria-label={t("stats.period")}>
        <button aria-pressed={period === "month"} onclick={() => (period = "month")}>{t("stats.month")}</button>
        <button aria-pressed={period === "year"} onclick={() => (period = "year")}>{t("stats.year")}</button>
        <button aria-pressed={period === "all"} onclick={() => (period = "all")}>{t("stats.all")}</button>
      </div>
      {#if period === "year" && data && data.years.length > 1}
        <select class="select" bind:value={year} aria-label={t("stats.year")}>
          {#each data.years as y}<option value={y}>{num(y)}</option>{/each}
        </select>
      {/if}
    </div>
  </div>

  {#if data && data.plays === 0}
    <div class="empty"><p>{t("stats.empty")}</p></div>
  {:else if data}
    <div class="totals">
      <div><b>{longDuration(data.ms)}</b><span>{t("stats.listened")}</span></div>
      <div><b class="tabular">{num(data.plays)}</b><span>{t("stats.plays")}</span></div>
      <div><b class="tabular">{num(data.songs)}</b><span>{t("nav.songs")}</span></div>
      <div><b class="tabular">{num(data.artists)}</b><span>{t("nav.artists")}</span></div>
    </div>

    {#if period !== "month" && data.months.length > 1}
      <section>
        <h2>{t("stats.byMonth")}</h2>
        <!-- Bars read left to right in time, in both languages. -->
        <div class="chart" dir="ltr" role="img" aria-label={data.months.map((m) => `${monthLabel(m.month)}: ${hours(m.ms)}`).join(", ")}>
          {#each data.months as m}
            <div class="col" title="{monthLabel(m.month)} · {hours(m.ms)}">
              <div class="bar" style="transform:scaleY({m.ms / maxMonth})"></div>
              <span class="lbl">{monthLabel(m.month)}</span>
            </div>
          {/each}
        </div>
      </section>
    {/if}

    <div class="cols">
      <section>
        <h2>{t("stats.topSongs")}</h2>
        <ol class="rank">
          {#each data.top_songs as [tr, n], i}
            <li>
              <button class="row" onclick={() => player.playTracks(data!.top_songs.map((x) => x[0]), i)}>
                <span class="no tabular">{num(i + 1)}</span>
                <Cover id={tr.album_id} has={tr.has_cover} size="40px" radius="6px" />
                <span class="txt">
                  <span class="ellipsis"><bdi>{tr.title}</bdi></span>
                  <span class="ellipsis sub2"><bdi>{name(tr.artist)}</bdi></span>
                </span>
                <span class="n tabular">{count(n, "play")}</span>
              </button>
            </li>
          {/each}
        </ol>
      </section>
      <section>
        <h2>{t("stats.topArtists")}</h2>
        <ol class="rank">
          {#each data.top_artists as a, i}
            <li>
              <button class="row" onclick={() => nav.go({ name: "artist", artist: a.name })}>
                <span class="no tabular">{num(i + 1)}</span>
                <Cover id={a.cover_album_id ?? 0} has={a.cover_album_id != null} size="40px" radius="20px" />
                <span class="txt"><span class="ellipsis"><bdi>{name(a.name)}</bdi></span><span class="sub2">{hours(a.ms)}</span></span>
                <span class="n tabular">{count(a.plays, "play")}</span>
              </button>
            </li>
          {/each}
        </ol>
      </section>
    </div>

    <section>
      <h2>{t("stats.topAlbums")}</h2>
      <div class="albums">
        {#each data.top_albums as [a, id]}
          <button class="album" onclick={() => nav.go({ name: "album", id })}>
            <Cover {id} has={a.cover_album_id != null} size="100%" radius="var(--radius)" />
            <span class="ellipsis t"><bdi>{name(a.name)}</bdi></span>
            <span class="sub2">{count(a.plays, "play")}</span>
          </button>
        {/each}
      </div>
    </section>

    {#if data.top_genres.length}
      <section>
        <h2>{t("stats.topGenres")}</h2>
        <div class="genres">
          {#each data.top_genres as g}
            <button class="chip" onclick={() => nav.go({ name: "group", kind: "genre", key: g.name })}>
              <bdi>{g.name}</bdi> <span class="tabular">{num(g.plays)}</span>
            </button>
          {/each}
        </div>
      </section>
    {/if}
  {/if}
</div>

<style>
  .tools {
    display: flex;
    gap: 10px;
    align-items: center;
  }
  section {
    margin: 0 32px 40px;
  }
  h2 {
    margin: 0 0 16px;
    font-size: 20px;
    font-weight: 700;
  }
  .totals {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(160px, 1fr));
    gap: 8px;
    margin: 0 32px 40px;
  }
  .totals div {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 16px;
    border-radius: var(--radius);
    background: var(--bg-active);
  }
  .totals b {
    font-size: 24px;
    font-weight: 700;
  }
  .totals span,
  .sub2 {
    font-size: 13px;
    color: var(--text-2);
  }
  .chart {
    display: flex;
    align-items: flex-end;
    gap: 8px;
    height: 160px;
  }
  .col {
    flex: 1;
    max-width: 56px;
    height: 100%;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    align-items: center;
    gap: 6px;
  }
  .bar {
    width: 100%;
    height: calc(100% - 20px);
    border-radius: 6px 6px 2px 2px;
    background: var(--accent);
    transform-origin: bottom;
  }
  .lbl {
    font-size: 11px;
    color: var(--text-3);
    white-space: nowrap;
  }
  .cols {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(320px, 1fr));
  }
  .rank {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    padding: 6px 8px;
    border-radius: var(--radius-sm);
    text-align: start;
  }
  .row:hover {
    background: var(--bg-hover);
  }
  .no {
    width: 20px;
    color: var(--text-3);
    text-align: center;
  }
  .txt {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .n {
    font-size: 13px;
    color: var(--text-2);
    white-space: nowrap;
  }
  .albums {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
    gap: 20px;
  }
  .album {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    text-align: start;
  }
  .album .t {
    font-weight: 600;
  }
  .genres {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .chip {
    display: inline-flex;
    gap: 8px;
    height: 32px;
    align-items: center;
    padding: 0 14px;
    border-radius: 16px;
    background: var(--bg-active);
    font-size: 13px;
  }
  .chip span {
    color: var(--text-2);
  }
</style>
