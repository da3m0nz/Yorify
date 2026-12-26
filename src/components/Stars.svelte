<script lang="ts">
  import { t } from "../lib/i18n.svelte";

  let { value, onchange, size = 18 }: { value: number; onchange: (n: number) => void; size?: number } = $props();
  let hover = $state(0);

  // Clicking the current rating again clears it, as in Music.
  const pick = (n: number) => onchange(n === value ? 0 : n);

  function key(e: KeyboardEvent) {
    const step = e.key === "ArrowRight" || e.key === "ArrowUp" ? 1 : e.key === "ArrowLeft" || e.key === "ArrowDown" ? -1 : 0;
    if (step) {
      e.preventDefault();
      onchange(Math.max(0, Math.min(5, value + step)));
    }
  }
</script>

<!-- Stars fill from the left in both languages, like the playback controls. -->
<div
  class="stars"
  dir="ltr"
  role="slider"
  tabindex="0"
  aria-label={t("rating.label")}
  aria-valuemin={0}
  aria-valuemax={5}
  aria-valuenow={value}
  aria-valuetext={value ? (value === 1 ? t("rating.one") : t("rating.stars", { n: value })) : t("rating.none")}
  onkeydown={key}
  onmouseleave={() => (hover = 0)}
>
  {#each [1, 2, 3, 4, 5] as n}
    <button
      tabindex="-1"
      aria-hidden="true"
      class:on={(hover || value) >= n}
      style="font-size:{size}px"
      onmouseenter={() => (hover = n)}
      onclick={() => pick(n)}>★</button
    >
  {/each}
</div>

<style>
  .stars {
    display: inline-flex;
    gap: 2px;
    border-radius: 6px;
  }
  button {
    line-height: 1;
    padding: 2px;
    color: var(--text-3);
    opacity: 0.5;
    transition: color 0.12s ease-out, opacity 0.12s ease-out, transform 0.12s ease-out;
  }
  button.on {
    color: var(--accent-text);
    opacity: 1;
  }
  button:active {
    transform: scale(0.9);
  }
</style>
