<script lang="ts">
  import { api, type Track } from "../lib/api";
  import { count, name, t, type Key } from "../lib/i18n.svelte";
  import { library, player } from "../lib/state.svelte";
  import Icon from "../components/Icon.svelte";
  import TrackList from "../components/TrackList.svelte";

  // Ways to arrange the tree. Each level is a field the backend can group by.
  const presets: { id: string; levels: string[] }[] = [
    { id: "genre", levels: ["genre", "album_artist", "album"] },
    { id: "artist", levels: ["album_artist", "album"] },
    { id: "year", levels: ["year", "album"] },
    { id: "decade", levels: ["decade", "year", "album"] },
    { id: "format", levels: ["format", "album_artist", "album"] },
    { id: "quality", levels: ["quality", "album"] },
    { id: "rating", levels: ["rating", "album_artist", "album"] },
  ];

  type Node = { value: string; count: number; path: string[]; children?: Node[]; open: boolean };

  let presetId = $state(localStorage.getItem("browsePreset") ?? "genre");
  let levels = $derived(presets.find((p) => p.id === presetId)?.levels ?? presets[0].levels);
  let roots = $state<Node[]>([]);
  let selected = $state<string[] | null>(null);
  let tracks = $state<Track[]>([]);
  const LIMIT = 500;

  async function load(path: string[]): Promise<Node[]> {
    const rows = await api.browseChildren(levels, path);
    return rows.map((r) => ({ value: r.value, count: r.count, path: [...path, r.value], open: false }));
  }

  $effect(() => {
    library.version;
    levels;
    localStorage.setItem("browsePreset", presetId);
    selected = null;
    tracks = [];
    load([]).then((n) => (roots = n));
  });

  async function toggle(n: Node) {
    if (n.path.length >= levels.length) return;
    if (!n.children) n.children = await load(n.path);
    n.open = !n.open;
  }

  async function select(n: Node) {
    selected = n.path;
    tracks = await api.browseTracks(levels, n.path);
  }

  function label(level: string, value: string): string {
    if (value === "") return t("browse.unknown");
    if (level === "rating") return value === "0" ? t("browse.unrated") : "★".repeat(Number(value));
    if (level === "artist" || level === "album_artist" || level === "album") return name(value);
    return value;
  }

  const same = (a: string[] | null, b: string[]) => !!a && a.length === b.length && a.every((v, i) => v === b[i]);

  function keydown(e: KeyboardEvent, n: Node) {
    if (e.key === "ArrowRight" && !n.open) {
      e.preventDefault();
      toggle(n);
    } else if (e.key === "ArrowLeft" && n.open) {
      e.preventDefault();
      n.open = false;
    }
  }
</script>

{#snippet branch(nodes: Node[], depth: number)}
  {#each nodes as n (n.value)}
    {@const leaf = n.path.length >= levels.length}
    <div class="node" class:active={same(selected, n.path)} style:padding-inline-start="{8 + depth * 16}px">
      <button
        class="twisty"
        class:open={n.open}
        class:hidden={leaf}
        aria-label={n.open ? t("browse.collapse") : t("browse.expand")}
        aria-expanded={leaf ? undefined : n.open}
        tabindex="-1"
        onclick={() => toggle(n)}
      >
        <Icon name="chev-right" size={14} />
      </button>
      <button class="label" onclick={() => select(n)} ondblclick={() => toggle(n)} onkeydown={(e) => keydown(e, n)}>
        <span class="ellipsis"><bdi>{label(levels[depth], n.value)}</bdi></span>
        <span class="count">{n.count}</span>
      </button>
    </div>
    {#if n.open && n.children}
      {@render branch(n.children, depth + 1)}
    {/if}
  {/each}
{/snippet}

<div class="page browse">
  <div class="page-head">
    <div>
      <h1>{t("nav.browse")}</h1>
      <div class="sub">{levels.map((l) => t(`browse.level.${l}` as Key)).join(" › ")}</div>
    </div>
    <label class="preset">
      <select bind:value={presetId} aria-label={t("browse.arrange")}>
        {#each presets as p (p.id)}
          <option value={p.id}>{p.levels.map((l) => t(`browse.level.${l}` as Key)).join(" › ")}</option>
        {/each}
      </select>
    </label>
  </div>
  <div class="panes">
    <nav class="tree" aria-label={t("nav.browse")}>
      {@render branch(roots, 0)}
      {#if !roots.length}<p class="hint">{t("browse.empty")}</p>{/if}
    </nav>
    <section class="songs">
      {#if selected}
        <div class="songs-head">
          <div class="ellipsis">
            <h2 class="ellipsis"><bdi>{label(levels[selected.length - 1], selected[selected.length - 1])}</bdi></h2>
            <div class="sub">{count(tracks.length, "song")}</div>
          </div>
          {#if tracks.length}
            <button class="btn primary" onclick={() => player.playTracks(tracks, 0)}><Icon name="play" size={16} /> {t("action.play")}</button>
            <button class="btn" onclick={() => player.playTracks(tracks, 0, true)}><Icon name="shuffle" size={16} /> {t("action.shuffle")}</button>
          {/if}
        </div>
        <TrackList tracks={tracks.slice(0, LIMIT)} showCover />
        {#if tracks.length > LIMIT}<p class="hint">{t("search.more", { shown: LIMIT, n: tracks.length })}</p>{/if}
      {:else}
        <div class="empty">
          <Icon name="list" size={36} />
          <h2>{t("browse.pick")}</h2>
        </div>
      {/if}
    </section>
  </div>
</div>

<style>
  .browse {
    display: flex;
    flex-direction: column;
    min-height: 100%;
  }
  .preset select {
    max-width: 280px;
  }
  .panes {
    display: grid;
    grid-template-columns: minmax(220px, 300px) 1fr;
    gap: 16px;
    padding: 0 32px 48px;
    align-items: start;
  }
  .tree {
    position: sticky;
    top: 8px;
    max-height: calc(100vh - 220px);
    overflow: auto;
    padding: 8px 0;
    border-radius: var(--radius);
    background: var(--bg-hover);
  }
  .node {
    display: flex;
    align-items: center;
    gap: 2px;
    padding-inline-end: 8px;
  }
  .node.active .label {
    background: var(--bg-active);
    color: var(--text);
    font-weight: 600;
  }
  .twisty {
    width: 24px;
    height: 24px;
    display: grid;
    place-items: center;
    flex: none;
    color: var(--text-2);
    border-radius: 6px;
    transition: transform 0.15s ease-out;
  }
  .twisty.open {
    transform: rotate(90deg);
  }
  .twisty.hidden {
    visibility: hidden;
  }
  .label {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 8px;
    border-radius: 6px;
    text-align: start;
    color: var(--text-2);
  }
  .label:hover {
    background: var(--bg-active);
    color: var(--text);
  }
  .label .ellipsis {
    flex: 1;
  }
  .count {
    font-size: 12px;
    color: var(--text-3, var(--text-2));
    font-variant-numeric: tabular-nums;
  }
  .songs {
    min-width: 0;
  }
  .songs-head {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 8px;
  }
  .songs-head > div {
    flex: 1;
    min-width: 0;
  }
  .songs-head h2 {
    margin: 0;
    font-size: 20px;
  }
  .sub {
    font-size: 13px;
    color: var(--text-2);
  }
  .hint {
    padding: 8px 16px;
    color: var(--text-2);
    font-size: 13px;
  }
  @media (prefers-reduced-motion: reduce) {
    .twisty {
      transition: none;
    }
  }
</style>
