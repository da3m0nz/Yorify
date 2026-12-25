<script lang="ts">
  import { api } from "../lib/api";
  import { isHiRes, quality, time } from "../lib/format";
  import { name, num, t } from "../lib/i18n.svelte";
  import { live, nav, openMenu, panel, playbackMenu, player, togglePanel, toggleFavorite } from "../lib/state.svelte";
  import { openPlugin } from "../lib/plugins.svelte";
  import LiveArt from "./LiveArt.svelte";
  import LiveLabel from "./LiveLabel.svelte";
  import { extras } from "../lib/nowplaying.svelte";
  import Cover from "./Cover.svelte";
  import Icon from "./Icon.svelte";
  import { wheelSeek, wheelVolume } from "../lib/wheel";
  import CastButton from "./CastButton.svelte";
  import Slider from "./Slider.svelte";

  let { floating = false }: { floating?: boolean } = $props();
  // While a plugin plays (YoRHa FM), the bar shows it instead of the song.
  const tr = $derived(live.on ? null : player.track);
  const s = $derived(player.s);
  let lastVolume = 0.8;
  const pillLabel = $derived(
    [
      s.stop_after ? t("sleep.endOfSong") : s.sleep_ms ? t("sleep.left", { n: Math.ceil(s.sleep_ms / 60000) }) : "",
      s.speed !== 1 ? `${t("speed.label")} ${num(s.speed)}×` : "",
    ]
      .filter(Boolean)
      .join(" · "),
  );

  function toggleMute() {
    if (player.volume > 0) {
      lastVolume = player.volume;
      player.setVolume(0);
    } else player.setVolume(lastVolume || 0.8);
  }
  // The system-wide shortcut for the mini player, shown in its tooltip.
  const miniKeys = navigator.userAgent.includes("Mac") ? "⌥⌘M" : "Ctrl+Alt+M";
</script>

<footer class="material" class:floating>
  <div class="now">
    {#if live.on}
      <button class="art" onclick={() => openPlugin(live.plugin)} aria-label={t("live.open")}>
        <LiveArt size="56px" radius="8px" />
      </button>
      <div class="meta">
        <div class="title ellipsis"><bdi>{live.title}</bdi></div>
        <div class="artist ellipsis"><bdi>{live.artist}</bdi></div>
      </div>
    {:else if tr}
      <button class="art" onclick={() => (nav.current.name === "now" ? nav.back() : nav.go({ name: "now" }))} aria-label={t("now.open")}>
        <Cover id={tr.album_id} has={tr.has_cover} title={tr.album} size="56px" radius="8px" />
      </button>
      <div class="meta">
        <div class="title ellipsis"><bdi>{tr.title}</bdi></div>
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div class="artist ellipsis">
          <bdi class="link" onclick={() => nav.go({ name: "artist", artist: tr.artist })}>{name(tr.artist)}</bdi>
          <span class="dot" aria-hidden="true">·</span>
          <bdi class="link" onclick={() => nav.go({ name: "album", id: tr.album_id })}>{name(tr.album)}</bdi>
        </div>
      </div>
      <button
        class="icon-btn"
        class:on={tr.favorite}
        onclick={() => tr && toggleFavorite(tr)}
        aria-label={tr.favorite ? t("action.removeFavorite") : t("action.addFavorite")}
        aria-pressed={tr.favorite}
      >
        <Icon name={tr.favorite ? "heart-fill" : "heart"} size={18} />
      </button>
    {/if}
  </div>

  <!-- Playback controls are never mirrored (Apple HIG). -->
  <div class="center" dir="ltr">
    <div class="controls">
      {#if !live.on}
      <button class="icon-btn quiet" class:on={s.shuffle} aria-label={t("player.shuffle")} aria-pressed={s.shuffle} onclick={player.toggleShuffle}>
        <Icon name="shuffle" size={18} />
      </button>
      {/if}
      <button class="icon-btn" aria-label={t("player.previous")} onclick={player.prev}><Icon name="prev" size={20} /></button>
      <button class="play" aria-label={player.playing ? t("action.pause") : t("action.play")} onclick={player.toggle}>
        <Icon name={player.playing ? "pause" : "play"} size={20} />
      </button>
      <button class="icon-btn" aria-label={t("player.next")} onclick={player.next}><Icon name="next" size={20} /></button>
      {#if !live.on}
      <button
        class="icon-btn quiet repeat"
        class:on={s.repeat !== "off"}
        aria-label={t(`player.repeat.${s.repeat}`)}
        aria-pressed={s.repeat !== "off"}
        onclick={player.cycleRepeat}
      >
        <Icon name="repeat" size={18} />
        {#if s.repeat === "one"}<span class="one">1</span>{/if}
      </button>
      {/if}
    </div>
    {#if live.on}
      <LiveLabel />
    {:else}
    <div class="progress" use:wheelSeek>
      <span class="time tabular">{time(player.position)}</span>
      <Slider
        label={t("player.position")}
        valueText={`${time(player.position)} / ${time(s.duration_ms)}`}
        value={player.position}
        max={s.duration_ms || 1}
        step={5000}
        wave={extras.wave}
        onstart={() => (player.scrubbing = true)}
        oninput={(v) => (player.position = v)}
        onchange={(v) => {
          player.scrubbing = false;
          player.seek(v);
        }}
      />
      <span class="time tabular">{time(s.duration_ms)}</span>
    </div>
    {/if}
  </div>

  <div class="right">
    {#if tr && tr.codec}
      <span
        class="badge"
        class:hires={isHiRes(tr)}
        title={[
          s.output_rate ? t("player.output", { rate: s.output_rate / 1000 }) : "",
          s.output_device ?? "",
          s.gain_db != null ? t("player.gain", { db: (s.gain_db > 0 ? "+" : "") + s.gain_db.toFixed(1) }) : "",
        ]
          .filter(Boolean)
          .join(" · ")}>{quality(tr)}{s.dop ? " · DoP" : ""}{s.exclusive ? " · EX" : ""}</span
      >
    {/if}
    <CastButton />
    <button class="icon-btn" class:on={panel.open === "lyrics"} aria-label={t("player.lyrics")} aria-pressed={panel.open === "lyrics"} onclick={() => togglePanel("lyrics")}>
      <Icon name="lyrics" size={18} />
    </button>
    <button class="icon-btn" class:on={panel.open === "eq"} aria-label={t("player.equalizer")} aria-pressed={panel.open === "eq"} onclick={() => togglePanel("eq")}>
      <Icon name="sliders" size={18} />
    </button>
    {#if s.speed !== 1 || s.sleep_ms || s.stop_after}
      <!-- Sleep timer and speed, when set, in place of the "more" button. -->
      <button class="pill" onclick={(e) => openMenu(e, playbackMenu())} aria-label={pillLabel}>
        {#if s.sleep_ms || s.stop_after}
          <Icon name="moon" size={14} />
          {#if s.sleep_ms && !s.stop_after}<span class="tabular">{num(Math.ceil(s.sleep_ms / 60000))}</span>{/if}
        {/if}
        {#if s.speed !== 1}<span class="tabular" dir="ltr">{num(s.speed)}×</span>{/if}
      </button>
    {:else}
      <button class="icon-btn" aria-label={t("player.more")} title={t("player.more")} onclick={(e) => openMenu(e, playbackMenu())}>
        <Icon name="more" size={18} />
      </button>
    {/if}
    <button class="icon-btn" aria-label={t("player.mini")} title={`${t("player.mini")} (${miniKeys})`} onclick={() => api.toggleMini()}>
      <Icon name="mini" size={18} />
    </button>
    <button class="icon-btn" class:on={panel.open === "queue"} aria-label={t("player.queue")} aria-pressed={panel.open === "queue"} onclick={() => togglePanel("queue")}>
      <Icon name="queue" size={18} />
    </button>
    <div class="volume" dir="ltr" use:wheelVolume>
      <button class="icon-btn" aria-label={player.volume === 0 ? t("player.unmute") : t("player.mute")} onclick={toggleMute}>
        <Icon name={player.volume === 0 ? "mute" : player.volume < 0.5 ? "volume-low" : "volume"} size={18} />
      </button>
      <Slider label={t("player.volume")} valueText={`${Math.round(player.volume * 100)}%`} value={player.volume} step={0.05} oninput={(v) => player.setVolume(v)} />
    </div>
  </div>
</footer>

<style>
  footer {
    position: relative;
    z-index: var(--z-chrome);
    display: grid;
    grid-template-columns: minmax(180px, 1fr) minmax(300px, 1.3fr) auto;
    align-items: center;
    gap: 24px;
    height: var(--player-h);
    padding: 0 16px;
    border-top: 1px solid var(--border);
  }
  /* Floating: a rounded bar over the page, like a capsule. */
  footer.floating {
    position: absolute;
    inset-inline: 24px;
    bottom: 16px;
    height: 72px;
    padding-inline: 8px 16px;
    gap: 16px;
    grid-template-columns: minmax(140px, 1fr) minmax(220px, 1.3fr) auto;
    border: 1px solid var(--border);
    border-radius: 36px;
    box-shadow: var(--shadow);
  }
  @container main (max-width: 760px) {
    footer.floating .volume,
    footer.floating .badge,
    footer.floating .pill {
      display: none;
    }
  }
  .now {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }
  .art {
    border-radius: 8px;
    box-shadow: var(--shadow);
  }
  .meta {
    min-width: 0;
  }
  .title {
    font-weight: 600;
  }
  .artist {
    color: var(--text-2);
    font-size: 13px;
  }
  .dot {
    margin: 0 4px;
    color: var(--text-3);
  }
  .center {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
  }
  .controls {
    display: flex;
    align-items: center;
    gap: 16px;
  }
  .controls .icon-btn {
    color: var(--text);
  }
  .controls .icon-btn.quiet:not(.on) {
    color: var(--text-2);
  }
  .controls .icon-btn.on {
    color: var(--accent-text);
  }
  .play {
    width: 40px;
    height: 40px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: var(--text);
    color: var(--bg);
    transition: transform 0.12s ease-out;
  }
  .play:hover {
    transform: scale(1.05);
  }
  .play:active {
    transform: scale(0.95);
  }
  .repeat {
    position: relative;
  }
  .one {
    position: absolute;
    top: 4px;
    right: 4px;
    font-size: 9px;
    font-weight: 800;
  }
  .progress {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    max-width: 640px;
  }
  .progress :global(.slider) {
    flex: 1;
  }
  .time {
    width: 44px;
    font-size: 12px;
    color: var(--text-3);
    text-align: center;
  }
  .right {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 4px;
  }
  .badge {
    margin-inline-end: 4px;
  }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 24px;
    padding: 0 8px;
    border-radius: 12px;
    background: var(--bg-active);
    color: var(--accent-text);
    font-size: 12px;
    font-weight: 600;
    white-space: nowrap;
  }
  .volume {
    display: flex;
    align-items: center;
    gap: 4px;
    width: 136px;
    flex-shrink: 0;
  }
  .volume :global(.slider) {
    flex: 1;
  }
</style>
