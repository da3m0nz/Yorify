<script lang="ts">
  // Tags a whole album from one MusicBrainz release: pick the edition, check
  // which file gets which song, and save them all at once.
  import { api, type ReleaseChoice, type ReleaseDetail, type ReleaseTrack, type TagEdit, type TagFields } from "../lib/api";
  import { time } from "../lib/format";
  import { t } from "../lib/i18n.svelte";
  import { toast } from "../lib/state.svelte";

  let {
    rows,
    album,
    artist,
    busy,
    onapply,
  }: {
    rows: TagFields[];
    album: string;
    artist: string;
    busy: boolean;
    onapply: (edits: [number, TagEdit][], cover: string | null) => void;
  } = $props();

  let releases = $state<ReleaseChoice[] | null>(null);
  let detail = $state<ReleaseDetail | null>(null);
  let searching = $state(false);
  let withCover = $state(true);
  // svelte-ignore state_referenced_locally
  let q = $state({ album, artist });

  async function search() {
    searching = true;
    detail = null;
    try {
      releases = await api.findReleases(q.album, q.artist);
    } catch (e) {
      toast(String(e));
    } finally {
      searching = false;
    }
  }
  search();

  async function choose(r: ReleaseChoice) {
    searching = true;
    try {
      detail = await api.releaseTracks(r.id);
    } catch (e) {
      toast(String(e));
    } finally {
      searching = false;
    }
  }

  const norm = (s: string) => s.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, "");

  /** Which release song each file gets: by disc and track number, else by order, else by title. */
  const matched = $derived.by((): [TagFields, ReleaseTrack | null][] => {
    if (!detail) return [];
    const files = rows
      .filter((r) => r.editable)
      .slice()
      .sort((a, b) => (a.disc ?? 1) - (b.disc ?? 1) || (a.track ?? 1e9) - (b.track ?? 1e9) || a.path.localeCompare(b.path));
    const songs = detail.tracks;
    const byNumber = files.map((f) => (f.track ? songs.find((s) => s.number === f.track && s.disc === (f.disc ?? 1)) ?? null : null));
    if (byNumber.every(Boolean) && new Set(byNumber).size === files.length) return files.map((f, i) => [f, byNumber[i]]);
    if (files.length === songs.length) return files.map((f, i) => [f, songs[i]]);
    const used = new Set<ReleaseTrack>();
    return files.map((f) => {
      const name = norm(f.title);
      const s = songs.find((x) => !used.has(x) && (norm(x.title) === name || (name.length > 3 && norm(x.title).includes(name))));
      if (s) used.add(s);
      return [f, s ?? null];
    });
  });
  const found = $derived(matched.filter(([, s]) => s).length);

  async function apply() {
    if (!detail) return;
    const d = detail;
    const edits: [number, TagEdit][] = matched
      .filter(([, s]) => s)
      .map(([f, s]) => [
        f.id,
        {
          title: s!.title,
          artist: s!.artist,
          album: d.title,
          album_artist: d.artist,
          year: d.year != null ? String(d.year) : null,
          track: String(s!.number),
          disc: d.tracks.some((x) => x.disc > 1) ? String(s!.disc) : null,
          genre: d.genre,
        },
      ]);
    let cover: string | null = null;
    if (withCover) cover = await api.releaseCover(d.id).catch(() => null);
    onapply(edits, cover);
  }
</script>

<div class="lookup">
  <form
    class="query"
    onsubmit={(e) => {
      e.preventDefault();
      search();
    }}
  >
    <input dir="auto" bind:value={q.album} aria-label={t("tags.f.album")} placeholder={t("tags.f.album")} />
    <input dir="auto" bind:value={q.artist} aria-label={t("tags.f.artist")} placeholder={t("tags.f.artist")} />
    <button class="btn" disabled={searching}>{searching ? t("tags.searching") : t("tags.findOnline")}</button>
  </form>

  {#if detail}
    <div class="head">
      <b><bdi>{detail.title}</bdi></b> · <bdi>{detail.artist}</bdi>{detail.year ? ` · ${detail.year}` : ""}
      <button class="link" onclick={() => (detail = null)}>{t("album.otherEdition")}</button>
    </div>
    <ul class="match">
      {#each matched as [f, s] (f.id)}
        <li class:miss={!s}>
          <span class="ellipsis file" dir="auto">{f.path.split(/[\\/]/).pop()}</span>
          <span class="ellipsis" dir="auto">
            {#if s}{detail.tracks.some((x) => x.disc > 1) ? `${s.disc}.` : ""}{s.number}. <bdi>{s.title}</bdi>
              {#if s.length_ms}<span class="len">{time(s.length_ms)}</span>{/if}
            {:else}{t("album.noMatch")}{/if}
          </span>
        </li>
      {/each}
    </ul>
    <label class="check"><input type="checkbox" bind:checked={withCover} /> {t("album.withCover")}</label>
    <button class="btn primary" disabled={!found || busy} onclick={apply}>{t("album.apply", { n: found })}</button>
  {:else if releases}
    {#if releases.length}
      <p class="note">{t("album.pick")}</p>
      <ul class="releases">
        {#each releases as r (r.id)}
          <li>
            <button onclick={() => choose(r)} disabled={searching}>
              <span class="ellipsis"><b><bdi>{r.title}</bdi></b> · <bdi>{r.artist}</bdi></span>
              <span class="sub">{[r.year, r.country, r.format, t("album.songs", { n: r.tracks })].filter(Boolean).join(" · ")}</span>
            </button>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="note">{t("tags.noMatch")}</p>
    {/if}
  {/if}
  <p class="credit">{t("tags.mbCredit")}</p>
</div>

<style>
  .lookup {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin-bottom: 20px;
    padding: 16px;
    border-radius: var(--radius);
    background: var(--bg-hover);
  }
  .query {
    display: flex;
    gap: 8px;
  }
  .query input {
    flex: 1;
    min-width: 0;
    min-height: 36px;
    padding: 0 12px;
    border-radius: var(--radius-sm);
    background: var(--bg);
    border: 1px solid var(--border);
    color: var(--text);
    font: inherit;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 280px;
    overflow: auto;
  }
  .releases button {
    width: 100%;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    padding: 8px;
    border-radius: 8px;
    text-align: start;
  }
  .releases button:hover {
    background: var(--bg-active);
  }
  .sub,
  .note,
  .credit {
    font-size: 12px;
    color: var(--text-2);
    margin: 0;
  }
  .credit {
    color: var(--text-3);
  }
  .head {
    font-size: 14px;
  }
  .link {
    margin-inline-start: 8px;
    color: var(--accent-text);
    font-size: 13px;
  }
  .match li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.4fr);
    gap: 12px;
    padding: 3px 0;
    font-size: 13px;
  }
  .match .file {
    color: var(--text-2);
  }
  .match .miss span:last-child {
    color: var(--text-3);
  }
  .len {
    margin-inline-start: 6px;
    color: var(--text-3);
    font-variant-numeric: tabular-nums;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
  }
  .btn.primary {
    align-self: flex-start;
  }
</style>
