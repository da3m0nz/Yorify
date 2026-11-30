<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  let { playing = true }: { playing?: boolean } = $props();
</script>

<span class="eq" class:paused={!playing} role="img" aria-label={t("queue.nowPlaying")}>
  <i></i><i></i><i></i>
</span>

<style>
  .eq {
    display: inline-flex;
    align-items: flex-end;
    gap: 2px;
    width: 14px;
    height: 13px;
  }
  i {
    flex: 1;
    background: var(--accent);
    border-radius: 1px;
    animation: bar 0.9s ease-in-out infinite;
  }
  i:nth-child(2) {
    animation-delay: -0.3s;
  }
  i:nth-child(3) {
    animation-delay: -0.6s;
  }
  .paused i {
    animation-play-state: paused;
  }
  @keyframes bar {
    0%,
    100% {
      height: 25%;
    }
    50% {
      height: 100%;
    }
  }
</style>
