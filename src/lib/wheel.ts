import { player } from "./state.svelte";

/**
 * Changes the volume with the scroll wheel or a two-finger swipe over an element.
 * Trackpads send many small steps, so the movement is added up and every
 * 40 units change the volume by 5%.
 */
export function wheelVolume(node: HTMLElement) {
  let acc = 0;
  function wheel(e: WheelEvent) {
    const d = Math.abs(e.deltaY) >= Math.abs(e.deltaX) ? e.deltaY : -e.deltaX;
    if (!d) return;
    e.preventDefault();
    // Line-based wheels (deltaMode 1) send about 3 per notch.
    acc += e.deltaMode === 1 ? d * 13.4 : d;
    const steps = Math.trunc(acc / 40);
    if (!steps) return;
    acc -= steps * 40;
    const v = Math.round((player.s.volume - steps * 0.05) * 20) / 20;
    player.setVolume(Math.min(1, Math.max(0, v)));
  }
  node.addEventListener("wheel", wheel, { passive: false });
  return { destroy: () => node.removeEventListener("wheel", wheel) };
}
