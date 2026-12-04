<script lang="ts">
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { api } from "../lib/api";
  import { time } from "../lib/format";
  import { name, t } from "../lib/i18n.svelte";
  import { player } from "../lib/state.svelte";
  import Cover from "../components/Cover.svelte";
  import Icon from "../components/Icon.svelte";

  const tr = $derived(player.track);
  const s = $derived(player.s);
  const pct = $derived(s.duration_ms ? Math.min(100, (player.position / s.duration_ms) * 100) : 0);
</script>

<div class="mini" data-tauri-drag-region>
  <Cover id={tr?.album_id} has={!!tr?.has_cover} size="72px" radius="10px" />
  <div class="info" data-tauri-drag-region>
    <div class="title ellipsis" data-tauri-drag-region><bdi>{tr?.title ?? t("player.nothing")}</bdi></div>
    <div class="artist ellipsis" data-tauri-drag-region><bdi>{tr ? name(tr.artist) : ""}</bdi></div>
    <div class="controls" dir="ltr">
      <button class="icon-btn" aria-label={t("player.previous")} onclick={player.prev}><Icon name="prev" size={18} /></button>
      <button class="play" aria-label={s.playing ? t("action.pause") : t("action.play")} onclick={player.toggle}>
        <Icon name={s.playing ? "pause" : "play"} size={18} />
      </button>
      <button class="icon-btn" aria-label={t("player.next")} onclick={player.next}><Icon name="next" size={18} /></button>
      <span class="time tabular">{time(player.position)}</span>
    </div>
  </div>
  <div class="side">
    <button class="icon-btn sm" aria-label={t("mini.expand")} onclick={() => api.showMain()}><Icon name="home" size={15} /></button>
    <button class="icon-btn sm" aria-label={t("mini.close")} onclick={() => getCurrentWindow().close()}><Icon name="close" size={15} /></button>
  </div>
  <div class="bar" dir="ltr"><div class="fill" style="transform:scaleX({pct / 100})"></div></div>
</div>

<style>
  .mini {
    position: relative;
    display: flex;
    align-items: center;
    gap: 16px;
    height: 100vh;
    padding: 0 8px 0 16px;
    background: var(--bg-elev);
    overflow: hidden;
  }
  .info {
    flex: 1;
    min-width: 0;
  }
  .title {
    font-weight: 600;
  }
  .artist {
    font-size: 13px;
    color: var(--text-2);
  }
  .controls {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-top: 4px;
  }
  .controls .icon-btn {
    color: var(--text);
    width: 32px;
    height: 32px;
  }
  .play {
    width: 32px;
    height: 32px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: var(--text);
    color: var(--bg);
  }
  .time {
    margin-inline-start: 8px;
    font-size: 12px;
    color: var(--text-3);
  }
  .side {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .icon-btn.sm {
    width: 28px;
    height: 28px;
  }
  .bar {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 3px;
    background: var(--bg-active);
  }
  .fill {
    height: 100%;
    background: var(--accent);
    transform-origin: left center;
  }
</style>
