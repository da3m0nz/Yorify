<script lang="ts">
  // Vertical slider for one EQ band, -max..+max dB. Keyboard: arrows (0.5 dB),
  // Page Up/Down (3 dB), Home/End, and 0 or double-click to reset.
  let {
    value,
    max = 12,
    label,
    disabled = false,
    oninput,
  }: { value: number; max?: number; label: string; disabled?: boolean; oninput: (v: number) => void } = $props();

  let el: HTMLDivElement;
  let dragging = $state(false);
  const pct = $derived(((value + max) / (2 * max)) * 100);
  const round = (v: number) => Math.round(Math.min(max, Math.max(-max, v)) * 2) / 2;

  function valueAt(e: PointerEvent) {
    const r = el.getBoundingClientRect();
    return round((1 - (e.clientY - r.top) / r.height) * 2 * max - max);
  }
  function down(e: PointerEvent) {
    if (e.button !== 0) return;
    el.setPointerCapture(e.pointerId);
    dragging = true;
    oninput(valueAt(e));
  }
  function key(e: KeyboardEvent) {
    const map: Record<string, number> = {
      ArrowUp: value + 0.5,
      ArrowRight: value + 0.5,
      ArrowDown: value - 0.5,
      ArrowLeft: value - 0.5,
      PageUp: value + 3,
      PageDown: value - 3,
      Home: max,
      End: -max,
      "0": 0,
    };
    if (!(e.key in map)) return;
    e.preventDefault();
    e.stopPropagation();
    oninput(round(map[e.key]));
  }
  const fmt = (v: number) => (v > 0 ? "+" : "") + v.toFixed(1) + " dB";
</script>

<div
  class="vs"
  class:dragging
  class:disabled
  bind:this={el}
  role="slider"
  tabindex={disabled ? -1 : 0}
  aria-label={label}
  aria-orientation="vertical"
  aria-valuemin={-max}
  aria-valuemax={max}
  aria-valuenow={value}
  aria-valuetext={fmt(value)}
  aria-disabled={disabled}
  onpointerdown={down}
  onpointermove={(e) => dragging && oninput(valueAt(e))}
  onpointerup={() => (dragging = false)}
  ondblclick={() => oninput(0)}
  onkeydown={key}
>
  <div class="rail"></div>
  <div class="zero"></div>
  <div class="thumb" style="bottom:{pct}%"></div>
</div>

<style>
  .vs {
    position: relative;
    width: 24px;
    height: 100%;
    cursor: pointer;
    touch-action: none;
    border-radius: 6px;
  }
  .disabled {
    opacity: 0.45;
  }
  .rail {
    position: absolute;
    left: 50%;
    top: 6px;
    bottom: 6px;
    width: 4px;
    margin-left: -2px;
    border-radius: 2px;
    background: var(--bg-active);
  }
  .zero {
    position: absolute;
    left: 6px;
    right: 6px;
    top: 50%;
    height: 1px;
    background: var(--text-3);
    opacity: 0.5;
  }
  .thumb {
    position: absolute;
    left: 50%;
    width: 18px;
    height: 18px;
    margin: 0 0 -9px -9px;
    border-radius: 50%;
    background: var(--bg-elev);
    box-shadow: 0 0 0 2px var(--accent), 0 1px 4px rgba(0, 0, 0, 0.3);
    transition: transform 0.12s ease-out;
  }
  .vs:hover .thumb,
  .dragging .thumb,
  .vs:focus-visible .thumb {
    transform: scale(1.12);
  }
</style>
