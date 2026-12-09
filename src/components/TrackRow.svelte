<script lang="ts">
  import type { Track } from "../lib/api";
  import { time } from "../lib/format";
  import { name, t } from "../lib/i18n.svelte";
  import { drag, nav, player, toggleFavorite } from "../lib/state.svelte";
  import Cover from "./Cover.svelte";
  import NowBars from "./NowBars.svelte";
  import Icon from "./Icon.svelte";
  import { cell, COLUMNS, columnWidths, type Column } from "../lib/columns.svelte";

  let {
    track,
    num,
    showCover = false,
    showAlbum = true,
    showArtist = true,
    selected = false,
    onplay,
    onselect,
    onmenu,
    ondragstart,
    drop,
    columns = [],
  }: {
    track: Track;
    num: number | string;
    showCover?: boolean;
    showAlbum?: boolean;
    showArtist?: boolean;
    selected?: boolean;
    onplay: () => void;
    onselect?: (e: MouseEvent) => void;
    onmenu?: (e: MouseEvent) => void;
    /** Starts dragging this row (to a playlist, or to reorder). */
    ondragstart?: (e: PointerEvent) => void;
    /** Drop target id when this list can be reordered. */
    drop?: string;
    /** Extra columns (Songs list). */
    columns?: Column[];
  } = $props();
  const grid = $derived(
    columns.length
      ? `40px minmax(0, 1.4fr)${showAlbum ? " minmax(0, 1fr)" : ""} ${columnWidths(columns)} 36px 56px`
      : undefined,
  );

  const current = $derived(player.s.track_id === track.id);
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div
  class="row track-row"
  class:selected
  class:current
  class:with-album={showAlbum}
  style:grid-template-columns={grid}
  ondblclick={onplay}
  onclick={(e) => onselect?.(e)}
  onpointerdown={(e) => ondragstart?.(e)}
  data-drop={drop}
  class:drop-over={drop && drag.active && drag.over === drop}
  oncontextmenu={(e) => onmenu?.(e)}
>
  <div class="num">
    {#if current}
      <NowBars playing={player.s.playing} />
    {:else}
      <span class="n">{String(num)}</span>
    {/if}
    <button
      class="play"
      aria-label="{t('action.play')}: {track.title}"
      onclick={(e) => {
        e.stopPropagation();
        onplay();
      }}><Icon name="play" size={14} /></button
    >
  </div>
  <div class="main">
    {#if showCover}
      <Cover id={track.album_id} has={track.has_cover} title={track.album} size="38px" radius="5px" />
    {/if}
    <div class="text">
      <div class="title ellipsis"><bdi>{track.title}</bdi></div>
      {#if showArtist}
        <div class="sub ellipsis">
          <bdi class="link" onclick={(e) => { e.stopPropagation(); nav.go({ name: "artist", artist: track.artist }); }}>{name(track.artist)}</bdi>
        </div>
      {/if}
    </div>
  </div>
  {#if showAlbum}
    <div class="album ellipsis">
      <bdi class="link" onclick={(e) => { e.stopPropagation(); nav.go({ name: "album", id: track.album_id }); }}>{name(track.album)}</bdi>
    </div>
  {/if}
  {#each columns as c (c)}
    <div class="col ellipsis" class:end={COLUMNS.find((k) => k.id === c)?.end} title={c === "path" ? track.path : undefined}>{cell(c, track)}</div>
  {/each}
  <button
    class="fav"
    class:on={track.favorite}
    aria-label={track.favorite ? t("action.removeFavorite") : t("action.addFavorite")}
    aria-pressed={track.favorite}
    onclick={(e) => {
      e.stopPropagation();
      toggleFavorite(track);
    }}
  >
    <Icon name={track.favorite ? "heart-fill" : "heart"} size={16} />
  </button>
  <div class="dur tabular">{time(track.duration_ms)}</div>
</div>

<style>
  .row {
    display: grid;
    grid-template-columns: 40px minmax(0, 1fr) 36px 56px;
    align-items: center;
    gap: 12px;
    height: 52px;
    padding: 0 12px;
    border-radius: 8px;
    color: var(--text);
  }
  .row.with-album {
    grid-template-columns: 40px minmax(0, 1.4fr) minmax(0, 1fr) 36px 56px;
  }
  .row:hover {
    background: var(--bg-hover);
  }
  .row.selected {
    background: var(--bg-active);
  }
  .row.drop-over {
    box-shadow: inset 0 2px 0 var(--accent);
  }
  .row.current .title {
    color: var(--accent-text);
  }
  .num {
    position: relative;
    display: grid;
    place-items: center;
    color: var(--text-3);
    font-variant-numeric: tabular-nums;
    font-size: 13px;
  }
  .play {
    position: absolute;
    inset: 0;
    display: none;
    place-items: center;
    color: var(--text);
  }
  .row:hover .play {
    display: grid;
  }
  .row:hover .n,
  .row:hover .num :global(.eq) {
    visibility: hidden;
  }
  .main {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }
  .text {
    min-width: 0;
  }
  .title {
    font-weight: 500;
  }
  .sub,
  .album {
    color: var(--text-2);
    font-size: 13px;
  }
  .col {
    color: var(--text-2);
    font-size: 13px;
    font-variant-numeric: tabular-nums;
  }
  .col.end {
    text-align: end;
  }
  .fav {
    display: grid;
    place-items: center;
    color: var(--text-3);
    opacity: 0;
    transition: opacity 0.15s, color 0.15s;
  }
  .row:hover .fav,
  .fav:focus-visible,
  .fav.on {
    opacity: 1;
  }
  .fav.on {
    color: var(--accent-text);
  }
  .fav:hover {
    color: var(--text);
  }
  .dur {
    text-align: end;
    color: var(--text-2);
    font-variant-numeric: tabular-nums;
    font-size: 13px;
  }
</style>
