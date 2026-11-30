<script lang="ts">
  import { api, type Track, type TrackSort } from "../lib/api";
  import { count, t } from "../lib/i18n.svelte";
  import { library, openMenu, player, trackMenu } from "../lib/state.svelte";
  import Icon from "../components/Icon.svelte";
  import TrackRow from "../components/TrackRow.svelte";

  // Virtualised and paged: only ~30 rows exist in the DOM and pages of 200 rows
  // are fetched on demand, so 100k songs cost the same as 100.
  const ROW = 52;
  const PAGE = 200;

  let sort = $state<TrackSort>((localStorage.getItem("songSort") as TrackSort) || "title");
  let total = $state(0);
  let pages = $state<Record<number, Track[]>>({});
  let loading = new Set<number>();
  let el: HTMLDivElement;
  let height = $state(0);
  let scrollTop = $state(0);
  let headerH = $state(0);
  let selected = $state<number | null>(null);

  $effect(() => {
    library.version;
    localStorage.setItem("songSort", sort);
    pages = {};
    loading = new Set();
    api.trackCount().then((c) => (total = c));
  });

  const first = $derived(Math.max(0, Math.floor((scrollTop - headerH) / ROW) - 8));
  const last = $derived(Math.min(total, Math.ceil((scrollTop - headerH + height) / ROW) + 8));

  $effect(() => {
    for (let p = Math.floor(first / PAGE); p <= Math.floor(Math.max(first, last - 1) / PAGE); p++) {
      if (pages[p] || loading.has(p) || p * PAGE >= total) continue;
      loading.add(p);
      const s = sort;
      api.tracksPage(s, p * PAGE, PAGE).then((rows) => {
        if (s === sort) pages[p] = rows;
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
    const ids = await api.trackIds(sort);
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
        </select>
      </div>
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
            selected={selected === r.i}
            onplay={() => playFrom(r.i)}
            onselect={() => (selected = r.i)}
            onmenu={(e) => {
              selected = r.i;
              openMenu(e, trackMenu([t]));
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
