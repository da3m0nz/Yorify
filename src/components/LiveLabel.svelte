<script lang="ts">
  // In place of the progress bar while a plugin plays live radio.
  import { t } from "../lib/i18n.svelte";
  import { live } from "../lib/state.svelte";
</script>

<div class="live-label" class:paused={!live.playing}>
  <span class="dot" aria-hidden="true"></span>
  <span>{live.status === "loading" || live.status === "retrying" ? t("live.connecting") : live.playing ? t("live.live") : t("live.paused")}</span>
  {#if live.station}<span class="station ellipsis"><bdi>{live.station}</bdi></span>{/if}
</div>

<style>
  .live-label {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    min-width: 0;
    height: 20px;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--accent-text, var(--accent));
  }
  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: currentColor;
    animation: pulse 2s ease-in-out infinite;
  }
  .paused {
    color: var(--text-3);
  }
  .paused .dot {
    animation: none;
  }
  .station {
    max-width: 50%;
    color: var(--text-2);
    font-weight: 500;
    letter-spacing: 0;
    text-transform: none;
  }
  @keyframes pulse {
    50% {
      opacity: 0.35;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .dot {
      animation: none;
    }
  }
</style>
