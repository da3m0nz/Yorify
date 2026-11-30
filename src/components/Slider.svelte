<script lang="ts">
  // Pointer and keyboard slider. Media sliders always run left to right, also in
  // Persian (Apple HIG: don't mirror controls that represent playback).
  let {
    value,
    max = 1,
    label,
    valueText,
    step,
    oninput,
    onchange,
    onstart,
  }: {
    value: number;
    max?: number;
    label: string;
    valueText?: string;
    step?: number;
    oninput?: (v: number) => void;
    onchange?: (v: number) => void;
    onstart?: () => void;
  } = $props();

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
  <div class="track">
    <div class="fill" style="transform:scaleX({pct / 100})"></div>
  </div>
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
