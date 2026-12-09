<script lang="ts">
  import type { Track } from "../lib/api";
  import { t } from "../lib/i18n.svelte";
  import { nav, onDrop, openMenu, player, startDrag, trackMenu, type MenuItem } from "../lib/state.svelte";
  import TrackRow from "./TrackRow.svelte";
  import Cover from "./Cover.svelte";

  let {
    tracks,
    showCover = false,
    showAlbum = true,
    showArtist = true,
    albumNumbers = false,
    discHeaders = false,
    groupAlbums = false,
    extraMenu,
    reorder,
    onreorder,
  }: {
    tracks: Track[];
    showCover?: boolean;
    showAlbum?: boolean;
    showArtist?: boolean;
    /** Show tag track numbers instead of list positions. */
    albumNumbers?: boolean;
    discHeaders?: boolean;
    /** A heading with the cover wherever the album changes. */
    groupAlbums?: boolean;
    extraMenu?: (index: number) => MenuItem[];
    /** List id (like "playlist:3") when songs can be dragged into a new order. */
    reorder?: string;
    onreorder?: (from: number, to: number) => void;
  } = $props();

  $effect(() => {
    if (!reorder) return;
    const list = reorder;
    return onDrop((target, p) => {
      if (p.from?.list !== list || !target.startsWith(`row:${list}:`)) return;
      const to = Number(target.slice(`row:${list}:`.length));
      if (to !== p.from.index) onreorder?.(p.from.index, to > p.from.index ? to - 1 : to);
    });
  });

  function dragStart(i: number, e: PointerEvent) {
    const picked = selected.has(i) ? [...selected].sort((a, b) => a - b) : [i];
    const label = picked.length > 1 ? t("select.count", { n: picked.length }) : tracks[i].title;
    startDrag(e, {
      ids: picked.map((k) => tracks[k].id),
      label,
      from: reorder && picked.length === 1 ? { list: reorder, index: i } : undefined,
    });
  }

  let selected = $state(new Set<number>());
  let anchor = -1;

  const multiDisc = $derived(discHeaders && new Set(tracks.map((t) => t.disc_no ?? 1)).size > 1);

  function select(i: number, e: MouseEvent) {
    const next = new Set(e.metaKey || e.ctrlKey ? selected : []);
    if (e.shiftKey && anchor >= 0) {
      const [a, b] = [Math.min(anchor, i), Math.max(anchor, i)];
      for (let k = a; k <= b; k++) next.add(k);
    } else if ((e.metaKey || e.ctrlKey) && selected.has(i)) {
      next.delete(i);
    } else {
      next.add(i);
      anchor = i;
    }
    selected = next;
  }

  function menu(i: number, e: MouseEvent) {
    if (!selected.has(i)) selected = new Set([i]);
    const picked = [...selected].sort((a, b) => a - b).map((k) => tracks[k]);
    const moves =
      reorder && picked.length === 1
        ? [
            ...(i > 0 ? [{ label: t("action.moveUp"), action: () => onreorder?.(i, i - 1) }] : []),
            ...(i < tracks.length - 1 ? [{ label: t("action.moveDown"), action: () => onreorder?.(i, i + 1) }] : []),
          ]
        : [];
    openMenu(e, trackMenu(picked, [...(picked.length === 1 && extraMenu ? extraMenu(i) : []), ...moves]));
  }
</script>

<div class="list">
  {#each tracks as tr, i (tr.id + ":" + i)}
    {#if multiDisc && (i === 0 || (tracks[i - 1].disc_no ?? 1) !== (tr.disc_no ?? 1))}
      <h3 class="disc">{t("album.disc", { n: tr.disc_no ?? 1 })}</h3>
    {/if}
    {#if groupAlbums && (i === 0 || tracks[i - 1].album_id !== tr.album_id)}
      <button class="group" onclick={() => nav.go({ name: "album", id: tr.album_id })}>
        <Cover id={tr.album_id} has={tr.has_cover} title={tr.album} size="40px" radius="6px" />
        <span class="ellipsis"><bdi>{tr.album}</bdi></span>
        <span class="by ellipsis"><bdi>{tr.artist}</bdi>{tr.year ? ` · ${String(tr.year)}` : ""}</span>
      </button>
    {/if}
    <TrackRow
      track={tr}
      num={albumNumbers ? (tr.track_no ?? i + 1) : i + 1}
      {showCover}
      {showAlbum}
      {showArtist}
      selected={selected.has(i)}
      onplay={() => player.playTracks(tracks, i)}
      onselect={(e) => select(i, e)}
      onmenu={(e) => menu(i, e)}
      ondragstart={(e) => dragStart(i, e)}
      drop={reorder ? `row:${reorder}:${i}` : undefined}
    />
  {/each}
</div>

<style>
  .list {
    padding: 0 20px;
  }
  .group {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    margin-top: 16px;
    padding: 8px 12px;
    border-radius: var(--radius-sm);
    font-weight: 600;
    text-align: start;
  }
  .group:hover {
    background: var(--bg-hover);
  }
  .group .by {
    font-weight: 400;
    color: var(--text-2);
    font-size: 13px;
  }
  .disc {
    margin: 0;
    padding: 16px 12px 8px;
    font-size: 13px;
    font-weight: 600;
    color: var(--text-3);
  }
</style>
