<script lang="ts">
  // The mini player: a small window that can stand in for the whole app.
  // Full: artwork (or lyrics, or the queue), the song, progress and every
  // playback control. Bar: one line. Either fades when left alone.
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { api, coverUrl } from "../lib/api";
  import { time } from "../lib/format";
  import { name, t } from "../lib/i18n.svelte";
  import { miniPrefs } from "../lib/mini.svelte";
  import { extras } from "../lib/nowplaying.svelte";
  import { panel, player, toggleFavorite } from "../lib/state.svelte";
  import Cover from "../components/Cover.svelte";
  import Icon from "../components/Icon.svelte";
  import LyricsView from "../components/LyricsView.svelte";
  import { wheelSeek, wheelVolume } from "../lib/wheel";
  import Slider from "../components/Slider.svelte";

  const win = getCurrentWindow();
  const tr = $derived(player.track);
  const s = $derived(player.s);
  const left = $derived(Math.max(0, s.duration_ms - player.position));

  let mode = $state<"full" | "bar">("full");
  let view = $state<"art" | "lyrics" | "queue">("art");
  let pinned = $state(true);
  api.getMiniMode().then((m) => (mode = m === "bar" ? "bar" : "full"));
  win.isAlwaysOnTop().then((p) => (pinned = p));

  function setMode(m: "full" | "bar") {
    mode = m;
    api.setMiniMode(m);
  }
  async function togglePin() {
    pinned = !pinned;
    await win.setAlwaysOnTop(pinned);
  }
  function show(v: "lyrics" | "queue") {
    view = view === v ? "art" : v;
    // The queue loads only while someone is looking at it.
    panel.open = view === "queue" ? "queue" : null;
    if (view === "queue") player.loadQueue();
  }

  // Up next, kept short: this is a small window.
  const upcoming = $derived(player.queue.slice(s.index + 1, s.index + 51));

  let lastVolume = 0.8;
  function toggleMute() {
    if (s.volume > 0) {
      lastVolume = s.volume;
      player.setVolume(0);
    } else player.setVolume(lastVolume || 0.8);
  }

  // Fading when left alone: after a few seconds without the pointer.
  let idle = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  function wake() {
    idle = false;
    clearTimeout(timer);
    timer = setTimeout(() => (idle = true), 3000);
  }
  function away() {
    clearTimeout(timer);
    timer = setTimeout(() => (idle = true), 1200);
  }
  $effect(() => {
    wake();
    return () => clearTimeout(timer);
  });
  const faded = $derived(idle && miniPrefs.fade !== "off");

  // Drag the window from anywhere that isn't a control.
  function drag(e: PointerEvent) {
    if (e.button !== 0) return;
    const el = e.target as HTMLElement;
    if (el.closest("button, input, [role='slider'], .scroll, a")) return;
    win.startDragging();
  }

  function onKey(e: KeyboardEvent) {
    if (e.target instanceof HTMLInputElement) return;
    if (e.key === "ArrowRight" && e.altKey) player.next();
    else if (e.key === "ArrowLeft" && e.altKey) player.prev();
    else return;
    e.preventDefault();
  }
</script>

<svelte:window onkeydown={onKey} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="mini {mode}"
  class:paused={!s.playing}
  class:idle={faded}
  class:fade-all={faded && miniPrefs.fade === "player"}
  onpointerdown={drag}
  onpointermove={wake}
  onpointerenter={wake}
  onpointerleave={away}
  onfocusin={wake}
>
  <div class="bg" aria-hidden="true">
    {#if tr?.has_cover}
      {#key tr.album_id}<img src={coverUrl(tr.album_id)} alt="" />{/key}
    {/if}
  </div>

  <div class="chrome" dir="ltr">
    <button class="chip" class:on={pinned} aria-pressed={pinned} aria-label={t("mini.pin")} title={t("mini.pin")} onclick={togglePin}>
      <Icon name={pinned ? "pin-fill" : "pin"} size={14} />
    </button>
    <span class="spacer"></span>
    {#if mode === "full"}
      <button class="chip" aria-label={t("mini.bar")} title={t("mini.bar")} onclick={() => setMode("bar")}><Icon name="collapse" size={14} /></button>
    {:else}
      <button class="chip" aria-label={t("mini.full")} title={t("mini.full")} onclick={() => setMode("full")}><Icon name="expand" size={14} /></button>
    {/if}
    <button class="chip" aria-label={t("mini.expand")} title={t("mini.expand")} onclick={() => api.expandMini()}><Icon name="app" size={14} /></button>
    <button class="chip" aria-label={t("mini.close")} title={t("mini.close")} onclick={() => win.close()}><Icon name="close" size={14} /></button>
  </div>

  {#if mode === "full"}
    <div class="stage">
      {#if view === "art"}
        <div class="art">
          <Cover id={tr?.album_id} has={!!tr?.has_cover} title={tr?.album ?? ""} size="100%" radius="12px" />
        </div>
      {:else if view === "lyrics"}
        <div class="sheet lyrics"><LyricsView editable={false} /></div>
      {:else}
        <div class="sheet scroll">
          {#if upcoming.length}
            <h2 class="label">{t("queue.upNext")}</h2>
            {#each upcoming as q, i (q.id + ":" + i)}
              <button class="q" ondblclick={() => api.jumpTo(s.index + 1 + i)} title={t("mini.playThis")}>
                <Cover id={q.album_id} has={q.has_cover} title={q.album} size="36px" radius="6px" />
                <span class="q-meta">
                  <span class="q-title ellipsis"><bdi>{q.title}</bdi></span>
                  <span class="q-artist ellipsis"><bdi>{name(q.artist)}</bdi></span>
                </span>
                <span class="q-time tabular">{time(q.duration_ms)}</span>
              </button>
            {/each}
          {:else}
            <p class="empty">{t("mini.queueEmpty")}</p>
          {/if}
        </div>
      {/if}
    </div>

    <div class="song">
      <div class="lines">
        <div class="title ellipsis"><bdi>{tr?.title ?? t("player.nothing")}</bdi></div>
        <div class="artist ellipsis">{#if tr}<bdi>{name(tr.artist)}</bdi> — <bdi>{name(tr.album)}</bdi>{/if}</div>
      </div>
      {#if tr}
        <button
          class="icon-btn fav"
          class:on={tr.favorite}
          aria-pressed={tr.favorite}
          aria-label={tr.favorite ? t("action.removeFavorite") : t("action.addFavorite")}
          onclick={() => tr && toggleFavorite(tr)}
        >
          <Icon name={tr.favorite ? "heart-fill" : "heart"} size={18} />
        </button>
      {/if}
    </div>

    <div class="seek" dir="ltr" use:wheelSeek>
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
      <div class="times tabular"><span>{time(player.position)}</span><span>−{time(left)}</span></div>
    </div>

    <div class="transport" dir="ltr">
      <button class="icon-btn quiet" class:on={s.shuffle} aria-pressed={s.shuffle} aria-label={t("player.shuffle")} onclick={player.toggleShuffle}>
        <Icon name="shuffle" size={18} />
      </button>
      <button class="icon-btn strong" aria-label={t("player.previous")} onclick={player.prev}><Icon name="prev" size={26} /></button>
      <button class="icon-btn strong play" aria-label={s.playing ? t("action.pause") : t("action.play")} onclick={player.toggle}>
        <Icon name={s.playing ? "pause" : "play"} size={34} />
      </button>
      <button class="icon-btn strong" aria-label={t("player.next")} onclick={player.next}><Icon name="next" size={26} /></button>
      <button class="icon-btn quiet" class:on={s.repeat !== "off"} aria-pressed={s.repeat !== "off"} aria-label={t(`player.repeat.${s.repeat}`)} onclick={player.cycleRepeat}>
        <Icon name={s.repeat === "one" ? "repeat-one" : "repeat"} size={18} />
      </button>
    </div>

    <div class="foot" dir="ltr" use:wheelVolume>
      <button class="icon-btn" aria-label={s.volume === 0 ? t("player.unmute") : t("player.mute")} onclick={toggleMute}>
        <Icon name={s.volume === 0 ? "mute" : s.volume < 0.5 ? "volume-low" : "volume"} size={16} />
      </button>
      <div class="vol">
        <Slider label={t("player.volume")} valueText={`${Math.round(s.volume * 100)}%`} value={s.volume} step={0.05} oninput={(v) => player.setVolume(v)} />
      </div>
      <button class="icon-btn" class:on={view === "lyrics"} aria-pressed={view === "lyrics"} aria-label={t("player.lyrics")} title={t("player.lyrics")} onclick={() => show("lyrics")}>
        <Icon name="lyrics" size={17} />
      </button>
      <button class="icon-btn" class:on={view === "queue"} aria-pressed={view === "queue"} aria-label={t("player.queue")} title={t("player.queue")} onclick={() => show("queue")}>
        <Icon name="queue" size={17} />
      </button>
    </div>
  {:else}
    <div class="row">
      <div class="thumb"><Cover id={tr?.album_id} has={!!tr?.has_cover} title={tr?.album ?? ""} size="56px" radius="8px" /></div>
      <div class="lines">
        <div class="title ellipsis"><bdi>{tr?.title ?? t("player.nothing")}</bdi></div>
        <div class="artist ellipsis">{#if tr}<bdi>{name(tr.artist)}</bdi>{/if}</div>
      </div>
      <div class="transport" dir="ltr">
        <button class="icon-btn strong" aria-label={t("player.previous")} onclick={player.prev}><Icon name="prev" size={20} /></button>
        <button class="icon-btn strong play" aria-label={s.playing ? t("action.pause") : t("action.play")} onclick={player.toggle}>
          <Icon name={s.playing ? "pause" : "play"} size={26} />
        </button>
        <button class="icon-btn strong" aria-label={t("player.next")} onclick={player.next}><Icon name="next" size={20} /></button>
      </div>
    </div>
    <div class="line-seek" dir="ltr" use:wheelSeek>
      <Slider
        label={t("player.position")}
        valueText={`${time(player.position)} / ${time(s.duration_ms)}`}
        value={player.position}
        max={s.duration_ms || 1}
        step={5000}
        onstart={() => (player.scrubbing = true)}
        oninput={(v) => (player.position = v)}
        onchange={(v) => {
          player.scrubbing = false;
          player.seek(v);
        }}
      />
    </div>
  {/if}
</div>

<style>
  :global(html:has(.mini)),
  :global(body:has(.mini)) {
    background: transparent;
  }
  .mini {
    position: relative;
    height: 100vh;
    overflow: hidden;
    border-radius: 16px;
    isolation: isolate;
    display: flex;
    flex-direction: column;
    padding: 16px;
    gap: 8px;
    color: var(--text);
    background: var(--bg);
    box-shadow: inset 0 0 0 1px var(--border);
    transition: opacity 0.4s ease-out;
    user-select: none;
  }
  .mini.bar {
    padding: 0;
    gap: 0;
    /* Linux may make the window taller than asked; the rest stays see-through. */
    height: 88px;
  }

  /* The artwork, blurred, behind a tinted veil: the window takes the song's colour. */
  .bg {
    position: absolute;
    inset: 0;
    z-index: -1;
    overflow: hidden;
    background: var(--art, var(--bg));
  }
  .bg img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    transform: scale(1.6);
    filter: blur(48px) saturate(1.4);
    opacity: 0.9;
    animation: fade-in 0.4s ease-out both;
  }
  .bg::after {
    content: "";
    position: absolute;
    inset: 0;
    background: color-mix(in srgb, var(--bg) 62%, transparent);
  }

  /* Window buttons: shown while the pointer is over the player. */
  .chrome {
    position: absolute;
    top: 8px;
    left: 8px;
    right: 8px;
    display: flex;
    gap: 4px;
    z-index: 1;
    opacity: 0;
    transform: translateY(-4px);
    transition:
      opacity 0.15s ease-out,
      transform 0.15s ease-out;
  }
  .mini:hover .chrome,
  .mini:focus-within .chrome {
    opacity: 1;
    transform: none;
  }
  .spacer {
    flex: 1;
  }
  .chip {
    width: 28px;
    height: 28px;
    display: grid;
    place-items: center;
    border-radius: 50%;
    color: var(--text);
    background: color-mix(in srgb, var(--bg-elev) 72%, transparent);
    backdrop-filter: blur(12px);
    box-shadow: 0 1px 4px rgb(0 0 0 / 0.18);
    transition: transform 0.15s ease-out;
  }
  .chip:hover {
    transform: scale(1.08);
  }
  .chip:active {
    transform: scale(0.94);
  }
  .chip.on {
    color: var(--accent-text);
  }
  .bar .chrome {
    top: 4px;
    left: auto;
    right: 4px;
  }
  .bar .chip {
    width: 24px;
    height: 24px;
  }

  .stage {
    flex: 1;
    min-height: 0;
    display: grid;
    place-items: center;
    container-type: size;
  }
  .art {
    /* As large a square as the space allows. */
    width: min(100cqw, 100cqh);
    aspect-ratio: 1;
    border-radius: 12px;
    box-shadow: 0 12px 32px rgb(0 0 0 / 0.28);
    transition: transform 0.3s cubic-bezier(0.2, 0.8, 0.2, 1);
  }
  .art :global(img),
  .art :global(.cover) {
    width: 100%;
    height: 100%;
  }
  /* Paused: the artwork steps back a little. */
  .paused .art {
    transform: scale(0.92);
  }
  .sheet {
    width: 100%;
    height: 100%;
    border-radius: 12px;
    background: color-mix(in srgb, var(--bg-elev) 45%, transparent);
    box-shadow: inset 0 0 0 1px var(--border);
    overflow: hidden;
    animation: fade-in 0.2s ease-out both;
  }
  .lyrics {
    display: flex;
    flex-direction: column;
  }
  .lyrics :global(.line) {
    font-size: 17px;
  }
  .lyrics :global(.scroll) {
    padding-inline: 16px;
  }
  .scroll {
    overflow-y: auto;
    padding: 8px;
  }
  .label {
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--text-2);
    padding: 4px 8px 8px;
  }
  .q {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 4px 8px;
    border-radius: 8px;
    text-align: start;
  }
  .q:hover {
    background: var(--bg-hover);
  }
  .q-meta {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .q-title {
    font-size: 13px;
    font-weight: 500;
  }
  .q-artist,
  .q-time {
    font-size: 12px;
    color: var(--text-2);
  }
  .empty {
    padding: 24px 16px;
    text-align: center;
    color: var(--text-2);
    font-size: 13px;
  }

  .song {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 8px;
  }
  .lines {
    flex: 1;
    min-width: 0;
  }
  .title {
    font-size: 16px;
    font-weight: 650;
    line-height: 1.3;
  }
  .artist {
    font-size: 13px;
    color: var(--text-2);
    line-height: 1.35;
  }
  .fav.on {
    color: var(--accent-text);
  }

  .seek :global(.slider) {
    height: 20px;
  }
  .times {
    display: flex;
    justify-content: space-between;
    font-size: 11px;
    color: var(--text-2);
    margin-top: 2px;
  }

  .transport {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .full .transport {
    padding: 0 8px;
  }
  .icon-btn.strong {
    color: var(--text);
  }
  .icon-btn.strong:hover {
    background: none;
    transform: scale(1.06);
  }
  .icon-btn.strong:active {
    transform: scale(0.94);
  }
  .icon-btn.quiet:not(.on) {
    color: var(--text-2);
  }
  .icon-btn.on {
    color: var(--accent-text);
  }
  .full .play {
    width: 56px;
    height: 56px;
  }

  .foot {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .vol {
    flex: 1;
    margin-inline-end: 8px;
  }

  /* Bar */
  .row {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 16px 0 16px;
  }
  .thumb {
    flex-shrink: 0;
    border-radius: 8px;
    box-shadow: 0 4px 12px rgb(0 0 0 / 0.22);
  }
  .bar .title {
    font-size: 14px;
  }
  .bar .transport {
    gap: 2px;
  }
  .bar .play {
    width: 40px;
    height: 40px;
  }
  .bar:hover .lines {
    /* Room for the window buttons. */
    padding-top: 8px;
  }
  .line-seek {
    position: absolute;
    left: 16px;
    right: 16px;
    bottom: 2px;
  }
  .line-seek :global(.slider) {
    height: 12px;
  }

  /* Left alone: the controls fade, leaving the artwork and the song; or the
     whole player fades, to see what is behind it. */
  .idle .seek,
  .idle .transport,
  .idle .foot,
  .idle .fav,
  .idle .line-seek,
  .idle .chrome {
    opacity: 0;
    transition: opacity 0.6s ease-out;
  }
  .seek,
  .transport,
  .foot,
  .fav,
  .line-seek {
    transition: opacity 0.2s ease-out;
  }
  .mini.fade-all {
    opacity: 0.35;
    transition: opacity 0.8s ease-out;
  }
</style>
