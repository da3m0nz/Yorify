<script lang="ts">
  // Pointer and keyboard slider, always left to right.
  let {
    value,
    max = 1,
    label,
    valueText,
    step,
    oninput,
    onchange,
    onstart,
    wave = null,
  }: {
    value: number;
    max?: number;
    label: string;
    valueText?: string;
    step?: number;
    oninput?: (v: number) => void;
    onchange?: (v: number) => void;
    onstart?: () => void;
    /** Loudness slices (0–255) to draw instead of a plain line. */
    wave?: number[] | null;
  } = $props();
  // One bar per slice; quiet parts still show as a thin line.
  const bars = $derived(
    wave?.length ? wave.map((v, i) => `M${i + 0.5} ${0.5 - Math.max(0.04, v / 255) / 2}V${0.5 + Math.max(0.04, v / 255) / 2}`).join("") : "",
  );

  let el: HTMLDivElement;
  let dragging = $state(false);
  const pct = $derived(max > 0 ? Math.min(100, Math.max(0, (value / max) * 100)) : 0);

  function valueAt(e: PointerEvent) {
    const r = el.getBoundingClientRect();
    return Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)) * max;
  }
  function down(e: PointerEvent) {
    if (e.button !== 0) return;
    el.setPointerCapture(e.pointerId);
    dragging = true;
    onstart?.();
    oninput?.(valueAt(e));
  }
  function move(e: PointerEvent) {
    if (dragging) oninput?.(valueAt(e));
  }
  function up(e: PointerEvent) {
    if (!dragging) return;
    dragging = false;
    onchange?.(valueAt(e));
  }
  function key(e: KeyboardEvent) {
    const s = step ?? max / 20;
    const next =
      e.key === "ArrowRight" || e.key === "ArrowUp"
        ? value + s
        : e.key === "ArrowLeft" || e.key === "ArrowDown"
          ? value - s
          : e.key === "PageUp"
            ? value + s * 4
            : e.key === "PageDown"
              ? value - s * 4
              : e.key === "Home"
                ? 0
                : e.key === "End"
                  ? max
                  : null;
    if (next == null) return;
    e.preventDefault();
    e.stopPropagation();
    const v = Math.min(max, Math.max(0, next));
    oninput?.(v);
    onchange?.(v);
  }
</script>

<div
  class="slider"
  class:dragging
  dir="ltr"
  bind:this={el}
  onpointerdown={down}
  onpointermove={move}
  onpointerup={up}
  onkeydown={key}
  role="slider"
  tabindex="0"
  aria-label={label}
  aria-valuemin={0}
  aria-valuemax={Math.round(max)}
  aria-valuenow={Math.round(value)}
  aria-valuetext={valueText}
>
  {#if bars}
    <svg class="wave" viewBox="0 0 {wave!.length} 1" preserveAspectRatio="none" aria-hidden="true">
      <path class="rest" d={bars} />
      <path class="done" d={bars} style="clip-path:inset(0 {100 - pct}% 0 0)" />
    </svg>
  {:else}
    <div class="track">
      <div class="fill" style="transform:scaleX({pct / 100})"></div>
    </div>
  {/if}
  <div class="thumb" style="left:{pct}%"></div>
</div>

<style>
  .slider {
    position: relative;
    height: 20px;
    display: flex;
    align-items: center;
    cursor: pointer;
    touch-action: none;
    border-radius: 4px;
  }
  .track {
    position: relative;
    width: 100%;
    height: 4px;
    border-radius: 2px;
    background: var(--bg-active);
    overflow: hidden;
  }
  .fill {
    width: 100%;
    height: 100%;
    background: var(--text-2);
    transform-origin: left center;
  }
  .slider:hover .fill,
  .slider:focus-visible .fill,
  .dragging .fill {
    background: var(--accent);
  }
  .slider:has(.wave) {
    height: 28px;
  }
  .wave {
    width: 100%;
    height: 24px;
    overflow: visible;
  }
  .wave path {
    fill: none;
    stroke-width: 0.6;
    vector-effect: none;
  }
  .wave .rest {
    stroke: var(--bg-active);
  }
  .wave .done {
    stroke: var(--text-2);
  }
  .slider:hover .wave .done,
  .slider:focus-visible .wave .done,
  .dragging .wave .done {
    stroke: var(--accent);
  }
  .slider:has(.wave) .thumb {
    width: 3px;
    height: 24px;
    margin: -12px 0 0 -1.5px;
    border-radius: 2px;
    background: var(--text);
    box-shadow: none;
  }
  .thumb {
    position: absolute;
    top: 50%;
    width: 12px;
    height: 12px;
    margin: -6px 0 0 -6px;
    border-radius: 50%;
    background: var(--bg-elev);
    box-shadow: 0 0 0 1px var(--border), 0 1px 4px rgba(0, 0, 0, 0.3);
    opacity: 0;
    transform: scale(0.6);
    transition: opacity 0.12s ease-out, transform 0.12s ease-out;
  }
  .slider:hover .thumb,
  .slider:focus-visible .thumb,
  .dragging .thumb {
    opacity: 1;
    transform: none;
  }
</style>
