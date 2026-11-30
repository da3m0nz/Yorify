<script lang="ts">
  import type { Track } from "../lib/api";
  import { t } from "../lib/i18n.svelte";
  import { openMenu, player, trackMenu, type MenuItem } from "../lib/state.svelte";
  import TrackRow from "./TrackRow.svelte";

  let {
    tracks,
    showCover = false,
    showAlbum = true,
    showArtist = true,
    albumNumbers = false,
    discHeaders = false,
    extraMenu,
  }: {
    tracks: Track[];
    showCover?: boolean;
    showAlbum?: boolean;
    showArtist?: boolean;
    /** Show tag track numbers instead of list positions. */
    albumNumbers?: boolean;
    discHeaders?: boolean;
    extraMenu?: (index: number) => MenuItem[];
  } = $props();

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
    openMenu(e, trackMenu(picked, picked.length === 1 && extraMenu ? extraMenu(i) : []));
  }
</script>

<div class="list">
  {#each tracks as tr, i (tr.id + ":" + i)}
    {#if multiDisc && (i === 0 || (tracks[i - 1].disc_no ?? 1) !== (tr.disc_no ?? 1))}
      <h3 class="disc">{t("album.disc", { n: tr.disc_no ?? 1 })}</h3>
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
    />
  {/each}
</div>

<style>
  .list {
    padding: 0 20px;
  }
  .disc {
    margin: 0;
    padding: 16px 12px 8px;
    font-size: 13px;
    font-weight: 600;
    color: var(--text-3);
  }
</style>
