<script lang="ts">
  // The player above the page: playback controls on the left, a now-playing
  // display (artwork, song, progress) in the middle, and the rest on the right.
  import { api } from "../lib/api";
  import { isHiRes, quality, time } from "../lib/format";
  import { name, num, t } from "../lib/i18n.svelte";
  import { extras } from "../lib/nowplaying.svelte";
  import { live, nav, openMenu, panel, playbackMenu, player, togglePanel, toggleFavorite } from "../lib/state.svelte";
  import { openPlugin } from "../lib/plugins.svelte";
  import LiveArt from "./LiveArt.svelte";
  import LiveLabel from "./LiveLabel.svelte";
  import Cover from "./Cover.svelte";
  import Icon from "./Icon.svelte";
  import { wheelSeek, wheelVolume } from "../lib/wheel";
  import CastButton from "./CastButton.svelte";
  import Slider from "./Slider.svelte";

  // While a plugin plays (YoRHa FM), the display shows it instead of the song.
  const tr = $derived(live.on ? null : player.track);
  const s = $derived(player.s);
  let lastVolume = 0.8;
  function toggleMute() {
    if (player.volume > 0) {
      lastVolume = player.volume;
      player.setVolume(0);
    } else player.setVolume(lastVolume || 0.8);
  }
  const pillLabel = $derived(
    [
      s.stop_after ? t("sleep.endOfSong") : s.sleep_ms ? t("sleep.left", { n: Math.ceil(s.sleep_ms / 60000) }) : "",
      s.speed !== 1 ? `${t("speed.label")} ${num(s.speed)}×` : "",
    ]
      .filter(Boolean)
      .join(" · "),
  );
  const miniKeys = navigator.userAgent.includes("Mac") ? "⌥⌘M" : "Ctrl+Alt+M";
  const left = $derived(Math.max(0, s.duration_ms - player.position));
</script>

<header class="topbar material" data-tauri-drag-region>
  <!-- Playback controls are never mirrored (Apple HIG). -->
  <div class="transport" dir="ltr">
    <button class="icon-btn quiet" class:on={s.shuffle} aria-label={t("player.shuffle")} aria-pressed={s.shuffle} onclick={player.toggleShuffle} disabled={live.on}>
      <Icon name="shuffle" size={17} />
    </button>
    <button class="icon-btn strong" aria-label={t("player.previous")} onclick={player.prev}><Icon name="prev" size={22} /></button>
    <button class="icon-btn strong play" aria-label={player.playing ? t("action.pause") : t("action.play")} onclick={player.toggle}>
      <Icon name={player.playing ? "pause" : "play"} size={28} />
    </button>
    <button class="icon-btn strong" aria-label={t("player.next")} onclick={player.next}><Icon name="next" size={22} /></button>
    <button
      class="icon-btn quiet"
      class:on={s.repeat !== "off"}
      aria-label={t(`player.repeat.${s.repeat}`)}
      aria-pressed={s.repeat !== "off"}
      onclick={player.cycleRepeat}
      disabled={live.on}
    >
      <Icon name={s.repeat === "one" ? "repeat-one" : "repeat"} size={17} />
    </button>
  </div>

  <div class="lcd" class:empty={!tr && !live.on}>
    {#if live.on}
      <button class="art" onclick={() => openPlugin(live.plugin)} aria-label={t("live.open")}>
        <LiveArt size="52px" radius="0" />
      </button>
      <div class="lcd-main">
        <div class="lines">
          <div class="title ellipsis"><bdi>{live.title}</bdi></div>
          <div class="sub ellipsis"><bdi>{live.artist}</bdi></div>
        </div>
        <LiveLabel />
      </div>
    {:else if tr}
      <button class="art" onclick={() => (nav.current.name === "now" ? nav.back() : nav.go({ name: "now" }))} aria-label={t("now.open")}>
        <Cover id={tr.album_id} has={tr.has_cover} title={tr.album} size="52px" radius="0" />
      </button>
      <div class="lcd-main">
        <div class="lines">
          <div class="title ellipsis"><bdi>{tr.title}</bdi></div>
          <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
          <div class="sub ellipsis">
            <bdi class="link" onclick={() => nav.go({ name: "artist", artist: tr.artist })}>{name(tr.artist)}</bdi>
            <span aria-hidden="true">—</span>
            <bdi class="link" onclick={() => nav.go({ name: "album", id: tr.album_id })}>{name(tr.album)}</bdi>
          </div>
        </div>
        <div class="progress" dir="ltr" use:wheelSeek>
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
          <span class="time tabular">−{time(left)}</span>
        </div>
      </div>
      <div class="lcd-side">
        {#if tr.codec}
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
        <button
          class="icon-btn fav"
          class:on={tr.favorite}
          onclick={() => tr && toggleFavorite(tr)}
          aria-label={tr.favorite ? t("action.removeFavorite") : t("action.addFavorite")}
          aria-pressed={tr.favorite}
        >
          <Icon name={tr.favorite ? "heart-fill" : "heart"} size={16} />
        </button>
      </div>
    {:else}
      <div class="idle" data-tauri-drag-region><Icon name="song" size={20} /></div>
    {/if}
  </div>

  <div class="tools">
    {#if s.speed !== 1 || s.sleep_ms || s.stop_after}
      <button class="pill" onclick={(e) => openMenu(e, playbackMenu())} aria-label={pillLabel} title={pillLabel}>
        {#if s.sleep_ms || s.stop_after}
          <Icon name="moon" size={14} />
          {#if s.sleep_ms && !s.stop_after}<span class="tabular">{num(Math.ceil(s.sleep_ms / 60000))}</span>{/if}
        {/if}
        {#if s.speed !== 1}<span class="tabular" dir="ltr">{num(s.speed)}×</span>{/if}
      </button>
    {/if}
    <div class="volume" dir="ltr" use:wheelVolume>
      <button class="icon-btn" aria-label={player.volume === 0 ? t("player.unmute") : t("player.mute")} onclick={toggleMute}>
        <Icon name={player.volume === 0 ? "mute" : player.volume < 0.5 ? "volume-low" : "volume"} size={17} />
      </button>
      <Slider label={t("player.volume")} valueText={`${Math.round(player.volume * 100)}%`} value={player.volume} step={0.05} oninput={(v) => player.setVolume(v)} />
    </div>
    <CastButton />
    <button class="icon-btn" class:on={panel.open === "lyrics"} aria-label={t("player.lyrics")} title={t("player.lyrics")} aria-pressed={panel.open === "lyrics"} onclick={() => togglePanel("lyrics")}>
      <Icon name="lyrics" size={18} />
    </button>
    <button class="icon-btn" class:on={panel.open === "queue"} aria-label={t("player.queue")} title={t("player.queue")} aria-pressed={panel.open === "queue"} onclick={() => togglePanel("queue")}>
      <Icon name="queue" size={18} />
    </button>
    <button class="icon-btn eq" class:on={panel.open === "eq"} aria-label={t("player.equalizer")} title={t("player.equalizer")} aria-pressed={panel.open === "eq"} onclick={() => togglePanel("eq")}>
      <Icon name="sliders" size={18} />
    </button>
    <button class="icon-btn" aria-label={t("player.mini")} title={`${t("player.mini")} (${miniKeys})`} onclick={() => api.toggleMini()}>
      <Icon name="mini" size={18} />
    </button>
    <button class="icon-btn" aria-label={t("player.more")} title={t("player.more")} onclick={(e) => openMenu(e, playbackMenu())}>
      <Icon name="more" size={18} />
    </button>
  </div>
</header>

<style>
  .topbar {
    position: relative;
    z-index: var(--z-chrome);
    display: grid;
    /* The sides are never narrower than their buttons; the display gives way. */
    grid-template-columns: minmax(max-content, 1fr) minmax(240px, 640px) minmax(max-content, 1fr);
    align-items: center;
    gap: 16px;
    height: 72px;
    padding: 0 16px;
    border-bottom: 1px solid var(--border);
  }
  .transport {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .icon-btn.strong {
    color: var(--text);
  }
  .icon-btn.quiet:not(.on) {
    color: var(--text-2);
  }
  .icon-btn.on {
    color: var(--accent-text);
  }
  .play {
    width: 44px;
    height: 44px;
  }
  .icon-btn.strong:hover {
    background: none;
    transform: scale(1.06);
  }
  .icon-btn.strong:active {
    transform: scale(0.94);
  }

  /* The now-playing display: one rounded panel, like a small screen. */
  .lcd {
    display: flex;
    align-items: stretch;
    height: 52px;
    min-width: 0;
    border-radius: 10px;
    overflow: hidden;
    background: var(--bg-hover);
    box-shadow: inset 0 0 0 1px var(--border);
  }
  .lcd.empty {
    justify-content: center;
  }
  .idle {
    flex: 1;
    display: grid;
    place-items: center;
    color: var(--text-3);
  }
  .art {
    flex-shrink: 0;
    width: 52px;
    height: 52px;
  }
  .lcd-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    justify-content: center;
    padding: 4px 8px 0;
  }
  .lines {
    text-align: center;
    min-width: 0;
  }
  .title {
    font-size: 13px;
    font-weight: 600;
    line-height: 1.3;
  }
  .sub {
    font-size: 12px;
    color: var(--text-2);
    line-height: 1.3;
  }
  .sub span {
    margin: 0 4px;
    color: var(--text-3);
  }
  .progress {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 14px;
  }
  .progress :global(.slider) {
    flex: 1;
    height: 14px;
  }
  .progress :global(.slider:has(.wave)) {
    height: 14px;
  }
  .progress :global(.wave) {
    height: 12px;
  }
  .progress :global(.slider:has(.wave) .thumb) {
    height: 14px;
    margin-top: -7px;
  }
  .time {
    font-size: 10px;
    color: var(--text-3);
    min-width: 32px;
    text-align: center;
    opacity: 0;
    transition: opacity 0.15s ease-out;
  }
  .lcd:hover .time,
  .lcd:focus-within .time {
    opacity: 1;
  }
  .lcd-side {
    display: flex;
    align-items: center;
    gap: 2px;
    padding-inline-end: 4px;
  }
  .lcd-side .badge {
    font-size: 10px;
    height: 18px;
  }
  .fav {
    width: 30px;
    height: 30px;
  }

  .tools > :global(*) {
    flex-shrink: 0;
  }
  .tools {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 2px;
    min-width: 0;
  }
  .volume {
    display: flex;
    align-items: center;
    width: 128px;
    margin-inline-end: 8px;
    flex-shrink: 0;
  }
  .volume :global(.slider) {
    flex: 1;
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

  /* Narrow windows: the display keeps its room; the extras go first. */
  @container column (max-width: 1080px) {
    .volume {
      width: auto;
      margin: 0;
    }
    .volume :global(.slider),
    .lcd-side .badge {
      display: none;
    }
  }
  @container column (max-width: 880px) {
    .transport .quiet,
    .tools .pill,
    .tools .eq {
      display: none;
    }
  }
</style>
