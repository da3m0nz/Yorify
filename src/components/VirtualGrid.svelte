<script lang="ts" generics="T">
  import type { Snippet } from "svelte";
  import { isRtl } from "../lib/i18n.svelte";

  // Only the rows on screen are rendered, so 10,000 albums scroll as smoothly as 10.
  let {
    items,
    key,
    min = 176,
    gap = 22,
    extra = 52,
    header,
    item,
  }: {
    items: T[];
    key: (t: T) => string | number;
    min?: number;
    gap?: number;
    extra?: number;
    header?: Snippet;
    item: Snippet<[T]>;
  } = $props();

  const pad = 32;
  let el: HTMLDivElement;
  let width = $state(0);
  let height = $state(0);
  let headerH = $state(0);
  let scrollTop = $state(0);

  const inner = $derived(Math.max(0, width - pad * 2));
  const cols = $derived(Math.max(1, Math.floor((inner + gap) / (min + gap))));
  const tile = $derived((inner - gap * (cols - 1)) / cols);
  const rowH = $derived(tile + extra + gap);
  const rows = $derived(Math.ceil(items.length / cols));
  const first = $derived(Math.max(0, Math.floor((scrollTop - headerH) / rowH) - 1));
  const last = $derived(Math.min(rows, Math.ceil((scrollTop - headerH + height) / rowH) + 1));
  const visible = $derived.by(() => {
    const out: { it: T; x: number; y: number }[] = [];
    for (let r = first; r < last; r++)
      for (let c = 0; c < cols; c++) {
        const i = r * cols + c;
        if (i >= items.length) break;
        const x = c * (tile + gap);
        // Right to left: the first item sits at the right edge.
        out.push({ it: items[i], x: isRtl() ? inner - tile - x : x, y: r * rowH });
      }
    return out;
  });

  export function scrollToTop() {
    el?.scrollTo({ top: 0 });
  }
</script>

<div
  class="page"
  bind:this={el}
  bind:clientWidth={width}
  bind:clientHeight={height}
  onscroll={() => (scrollTop = el.scrollTop)}
>
  <div bind:clientHeight={headerH}>{@render header?.()}</div>
  <div class="grid" style="height:{rows * rowH}px;margin:0 {pad}px">
    {#each visible as v (key(v.it))}
      <div class="cell" style="width:{tile}px;transform:translate({v.x}px,{v.y}px)">
        {@render item(v.it)}
      </div>
    {/each}
  </div>
  <div style="height:40px"></div>
</div>

<style>
  .grid {
    position: relative;
  }
  .cell {
    position: absolute;
    top: 0;
    left: 0;
    will-change: transform;
  }
</style>
