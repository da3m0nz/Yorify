<script lang="ts">
  import { api, type SongFilter, type Track, type TrackSort } from "../lib/api";
  import { count, t, t as tt } from "../lib/i18n.svelte";
  import { library, openMenu, player, startDrag, trackMenu } from "../lib/state.svelte";
  import Icon from "../components/Icon.svelte";
  import TrackRow from "../components/TrackRow.svelte";
  import { columnLabel, columns, COLUMNS, columnWidths, toggleColumn } from "../lib/columns.svelte";

  // Virtualised and paged: only ~30 rows exist in the DOM and pages of 200 rows
  // are fetched on demand, so 100k songs cost the same as 100.
  const ROW = 52;
  const PAGE = 200;

  let sort = $state<TrackSort>((localStorage.getItem("songSort") as TrackSort) || "title");
  let filter = $state<SongFilter>(JSON.parse(localStorage.getItem("songFilter") || "{}"));
  let formats = $state<[string, number][]>([]);
  const filtered = $derived(!!(filter.format || filter.hires || filter.min_rating || filter.favorites));
  const toggle = (k: "hires" | "favorites") => (filter = { ...filter, [k]: !filter[k] });
  let total = $state(0);
  let pages = $state<Record<number, Track[]>>({});
  let loading = new Set<number>();
  let el: HTMLDivElement;
  let height = $state(0);
  let scrollTop = $state(0);
  let headerH = $state(0);
  // Selected rows by index; ⇧ selects a range, ⌘/Ctrl adds or removes one.
  let selected = $state(new Set<number>());
  let anchor = -1;

  function select(i: number, e: MouseEvent) {
    const next = new Set(e.metaKey || e.ctrlKey ? selected : []);
    if (e.shiftKey && anchor >= 0) {
      for (let k = Math.min(anchor, i); k <= Math.max(anchor, i); k++) next.add(k);
    } else if ((e.metaKey || e.ctrlKey) && selected.has(i)) next.delete(i);
    else {
      next.add(i);
      anchor = i;
    }
    selected = next;
  }

  /** The selected songs that are loaded (a selection can span pages not fetched yet). */
  async function pickedTracks(i: number): Promise<Track[]> {
    if (!selected.has(i)) selected = new Set([i]);
    const idx = [...selected].sort((a, b) => a - b);
    const missing = idx.some((k) => !pages[Math.floor(k / PAGE)]?.[k % PAGE]);
    if (!missing) return idx.map((k) => pages[Math.floor(k / PAGE)][k % PAGE]);
    const ids = await api.trackIds(sort, filter);
    return api.tracks(idx.map((k) => ids[k]).filter((x) => x != null));
  }

  $effect(() => {
    library.version;
    localStorage.setItem("songSort", sort);
    localStorage.setItem("songFilter", JSON.stringify(filter));
    const f = $state.snapshot(filter);
    pages = {};
    loading = new Set();
    selected = new Set();
    api.trackCount(f).then((c) => (total = c));
    api.formats().then((v) => (formats = v));
  });

  const first = $derived(Math.max(0, Math.floor((scrollTop - headerH) / ROW) - 8));
  const last = $derived(Math.min(total, Math.ceil((scrollTop - headerH + height) / ROW) + 8));

  $effect(() => {
    for (let p = Math.floor(first / PAGE); p <= Math.floor(Math.max(first, last - 1) / PAGE); p++) {
      if (pages[p] || loading.has(p) || p * PAGE >= total) continue;
      loading.add(p);
      const s = sort;
      const f = $state.snapshot(filter);
      api.tracksPage(s, p * PAGE, PAGE, f).then((rows) => {
        if (s === sort && JSON.stringify(f) === JSON.stringify($state.snapshot(filter))) pages[p] = rows;
        loading.delete(p);
      });
    }
  });

  const rows = $derived.by(() => {
    const out: { i: number; t: Track | undefined }[] = [];
    for (let i = first; i < last; i++) out.push({ i, t: pages[Math.floor(i / PAGE)]?.[i % PAGE] });
    return out;
  });

  async function playFrom(i: number, shuffle = false) {
    const ids = await api.trackIds(sort, $state.snapshot(filter));
    player.playIds(ids, shuffle ? ids.length : i, shuffle);
  }
</script>

<div class="page" bind:this={el} bind:clientHeight={height} onscroll={() => (scrollTop = el.scrollTop)}>
  <div bind:clientHeight={headerH}>
    <div class="page-head">
      <div>
        <h1>{t("nav.songs")}</h1>
        <div class="sub">{count(total, "song")}</div>
      </div>
      <div class="tools">
        <button class="btn primary" onclick={() => playFrom(0, true)}><Icon name="shuffle" size={16} /> {t("action.shuffle")}</button>
        <select class="select" bind:value={sort} aria-label={t("sort.label")}>
          <option value="title">{t("sort.title")}</option>
          <option value="artist">{t("sort.artist")}</option>
          <option value="album">{t("sort.album")}</option>
          <option value="recent">{t("sort.recent")}</option>
          <option value="plays">{t("sort.plays")}</option>
          <option value="duration">{t("sort.duration")}</option>
          <option value="rating">{t("sort.rating")}</option>
          <option value="year">{t("sort.year")}</option>
          <option value="quality">{t("sort.quality")}</option>
          <option value="bitrate">{t("sort.bitrate")}</option>
          <option value="format">{t("sort.format")}</option>
        </select>
        <button
          class="btn"
          aria-haspopup="menu"
          onclick={(e) =>
            openMenu(e, COLUMNS.map((c) => ({ label: columnLabel(c.id), checked: columns.list.includes(c.id), action: () => toggleColumn(c.id) })))}
          ><Icon name="sliders" size={16} /> {t("column.button")}</button
        >
      </div>
    </div>
    <div class="filters" role="group" aria-label={t("filter.label")}>
      <select
        class="select chip-select"
        class:on={!!filter.format}
        aria-label={t("sort.format")}
        value={filter.format ?? ""}
        onchange={(e) => (filter = { ...filter, format: (e.target as HTMLSelectElement).value || null })}
      >
        <option value="">{t("filter.allFormats")}</option>
        {#each formats as [f, n]}<option value={f}>{f} ({n})</option>{/each}
      </select>
      <button class="chip" class:on={filter.hires} aria-pressed={!!filter.hires} onclick={() => toggle("hires")}>{t("filter.hires")}</button>
      <button
        class="chip"
        class:on={!!filter.min_rating}
        aria-pressed={!!filter.min_rating}
        onclick={() => (filter = { ...filter, min_rating: filter.min_rating ? 0 : 4 })}>{t("filter.rated")}</button
      >
      <button class="chip" class:on={filter.favorites} aria-pressed={!!filter.favorites} onclick={() => toggle("favorites")}>{t("filter.favorites")}</button>
      {#if filtered}<button class="chip clear" onclick={() => (filter = {})}>{t("filter.clear")}</button>{/if}
    </div>
    <div class="head-row" role="presentation" style:grid-template-columns="40px minmax(0, 1.4fr) minmax(0, 1fr) {columnWidths(columns.list)} 36px 56px">
      <span class="end">#</span>
      <button class:on={sort === "title"} onclick={() => (sort = "title")}>{t("sort.title")}</button>
      <button class:on={sort === "album"} onclick={() => (sort = "album")}>{t("sort.album")}</button>
      {#each columns.list as c (c)}
        {@const k = COLUMNS.find((x) => x.id === c)!}
        {#if k.sort}
          <button class:end={k.end} class:on={sort === k.sort} onclick={() => (sort = k.sort!)}>{columnLabel(c)}</button>
        {:else}
          <span class:end={k.end}>{columnLabel(c)}</span>
        {/if}
      {/each}
      <span></span>
      <button class="end" class:on={sort === "duration"} onclick={() => (sort = "duration")}>{t("sort.duration")}</button>
    </div>
  </div>
  <div class="list" style="height:{total * ROW}px">
    {#each rows as r (r.i)}
      <div class="slot" style="transform:translateY({r.i * ROW}px)">
        {#if r.t}
          {@const t = r.t}
          <TrackRow
            track={t}
            num={r.i + 1}
            showCover
            columns={columns.list}
            selected={selected.has(r.i)}
            onplay={() => playFrom(r.i)}
            onselect={(e) => select(r.i, e)}
            onmenu={async (e) => {
              e.preventDefault();
              const x = e.clientX,
                y = e.clientY;
              const picked = await pickedTracks(r.i);
              openMenu(new MouseEvent("contextmenu", { clientX: x, clientY: y }), trackMenu(picked));
            }}
            ondragstart={(e) => {
              const n = selected.has(r.i) ? selected.size : 1;
              const ids = selected.has(r.i) && n > 1
                ? [...selected].sort((a, b) => a - b).map((k) => pages[Math.floor(k / PAGE)]?.[k % PAGE]?.id).filter((x): x is number => x != null)
                : [t.id];
              startDrag(e, { ids, label: n > 1 ? tt("select.count", { n }) : t.title });
            }}
          />
        {:else}
          <div class="skeleton"></div>
        {/if}
      </div>
    {/each}
  </div>
  <div style="height:40px"></div>
</div>

<style>
  .tools {
    display: flex;
    gap: 10px;
    align-items: center;
  }
  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    padding: 0 32px 16px;
  }
  .chip {
    height: 32px;
    padding: 0 14px;
    border-radius: 16px;
    background: var(--bg-active);
    color: var(--text-2);
    font-size: 13px;
    font-weight: 500;
    transition: background-color 0.12s ease-out, color 0.12s ease-out;
  }
  .chip:hover {
    color: var(--text);
  }
  .chip.on {
    background: var(--accent);
    color: var(--on-accent);
  }
  .chip.clear {
    background: none;
    color: var(--accent-text);
  }
  .chip-select {
    height: 32px;
    border-radius: 16px;
    font-size: 13px;
  }
  .chip-select.on {
    border-color: var(--accent);
  }
  .head-row {
    display: grid;
    align-items: center;
    gap: 12px;
    height: 32px;
    margin: 0 20px;
    padding: 0 12px;
    border-bottom: 1px solid var(--border, var(--bg-active));
    font-size: 12px;
    color: var(--text-3);
  }
  .head-row > * {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: start;
    font-size: 12px;
    color: inherit;
  }
  .head-row button:hover,
  .head-row .on {
    color: var(--text);
  }
  .head-row .on {
    font-weight: 600;
  }
  .head-row .end {
    text-align: end;
  }
  .list {
    position: relative;
    margin: 0 20px;
  }
  .slot {
    position: absolute;
    left: 0;
    right: 0;
    top: 0;
  }
  .skeleton {
    height: 52px;
    margin: 0 12px;
    border-bottom: 1px solid rgba(255, 255, 255, 0.03);
  }
</style>
