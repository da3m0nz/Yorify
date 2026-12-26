<script lang="ts">
  // The edge bar (edge.rs): a handle at an edge of the screen that opens the
  // player controls. They fold back a few seconds after the pointer leaves,
  // when you click elsewhere, or on Escape.
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount } from "svelte";
  import { time } from "../lib/format";
  import { name, t } from "../lib/i18n.svelte";
  import { extras } from "../lib/nowplaying.svelte";
  import { player } from "../lib/state.svelte";
  import { wheelSeek, wheelVolume } from "../lib/wheel";
  import Cover from "../components/Cover.svelte";
  import Icon from "../components/Icon.svelte";
  import Slider from "../components/Slider.svelte";

  const CLOSE_AFTER = 3000;

  let mode = $state("bottom");
  let open = $state(false);
  const side = $derived(mode !== "bottom");
  const s = $derived(player.s);
  const tr = $derived(player.track);
  const left = $derived(Math.max(0, s.duration_ms - player.position));

  let timer: ReturnType<typeof setTimeout> | undefined;
  // When it opened: moving and resizing the window can take focus away for a
  // moment (Linux), which must not fold the controls straight back.
  let openedAt = 0;
  let hovering = false;
  function setOpen(v: boolean) {
    clearTimeout(timer);
    if (open === v) return;
    if (v) openedAt = Date.now();
    if (!v) {
      open = false;
      hovering = false;
    }
    invoke("edge_open", { open: v });
    // The bar opens beside the pointer, not under it: if the pointer never
    // comes onto it, fold it back as if it had left.
    if (v) timer = setTimeout(() => !hovering && setOpen(false), CLOSE_AFTER);
  }
  const leave = () => {
    hovering = false;
    clearTimeout(timer);
    if (open) timer = setTimeout(() => setOpen(false), CLOSE_AFTER);
  };
  // Only a pointer really over the open bar counts. The bar is drawn while the
  // window still has the handle's size, under the pointer that clicked it; the
  // window then moves away from the pointer without a "leave".
  const enter = (e: MouseEvent) => {
    if (Math.min(innerWidth, innerHeight) <= 40) return;
    if (e.clientX < 0 || e.clientY < 0 || e.clientX >= innerWidth || e.clientY >= innerHeight) return;
    hovering = true;
    clearTimeout(timer);
  };

  onMount(() => {
    invoke<string>("edge_mode").then((m) => (mode = m));
    const un = [
      listen<[string, boolean]>("edge-state", (e) => {
        mode = e.payload[0];
        open = e.payload[1];
      }),
      getCurrentWindow().onFocusChanged(({ payload: focused }) => {
        if (!focused && open && !player.scrubbing && !hovering && Date.now() - openedAt > 600) setOpen(false);
      }),
    ];
    return () => un.forEach((p) => p.then((f) => f()));
  });

  let lastVolume = 1;
  function toggleMute() {
    if (s.volume > 0) {
      lastVolume = s.volume;
      player.setVolume(0);
    } else player.setVolume(lastVolume || 1);
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && setOpen(false)} />

{#if !open}
  <button class="handle" class:side class:left={mode === "left"} class:right={mode === "right"} aria-label={t("edge.open")} title={t("edge.open")} onpointerdown={() => setOpen(true)} onclick={() => setOpen(true)}>
    <span class="grip" aria-hidden="true"></span>
  </button>
{:else}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="bar" class:side onmouseenter={enter} onmousemove={(e) => !hovering && enter(e)} onmouseleave={leave}>
    <div class="bg" aria-hidden="true"></div>
    <div class="art">
      <Cover id={tr?.album_id ?? 0} has={!!tr?.has_cover} title={tr?.album ?? ""} size={side ? "180px" : "64px"} radius={side ? "12px" : "8px"} />
      {#if tr}
        <button class="expand" aria-label={t("edge.openApp")} title={t("edge.openApp")} onclick={() => invoke("edge_open_app")}>
          <Icon name="chev-up" size={side ? 28 : 22} />
        </button>
      {/if}
    </div>

    <div class="text">
      {#if tr}
        <span class="title" dir="auto">{tr.title}</span>
        <span class="sub" dir="auto">{name(tr.artist)}</span>
        {#if tr.album}<span class="sub album" dir="auto">{tr.album}</span>{/if}
      {:else}
        <span class="sub">{t("player.nothing")}</span>
      {/if}
    </div>

    <div class="transport" dir="ltr">
      <button class="icon-btn quiet" class:on={s.shuffle} aria-pressed={s.shuffle} aria-label={t("player.shuffle")} title={t("player.shuffle")} onclick={player.toggleShuffle}>
        <Icon name="shuffle" size={17} />
      </button>
      <button class="icon-btn" aria-label={t("player.previous")} title={t("player.previous")} onclick={player.prev}><Icon name="prev" size={20} /></button>
      <button class="icon-btn play" aria-label={s.playing ? t("action.pause") : t("action.play")} onclick={player.toggle}>
        <Icon name={s.playing ? "pause" : "play"} size={24} />
      </button>
      <button class="icon-btn" aria-label={t("player.next")} title={t("player.next")} onclick={player.next}><Icon name="next" size={20} /></button>
      <button
        class="icon-btn quiet"
        class:on={s.repeat !== "off"}
        aria-pressed={s.repeat !== "off"}
        aria-label={t(`player.repeat.${s.repeat}`)}
        title={t(`player.repeat.${s.repeat}`)}
        onclick={player.cycleRepeat}
      >
        <Icon name={s.repeat === "one" ? "repeat-one" : "repeat"} size={17} />
      </button>
    </div>

    <div class="seek" dir="ltr" use:wheelSeek>
      <span class="time tabular" title={t("edge.elapsed")}>{time(player.position)}</span>
      <div class="slider">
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
      </div>
      <span class="time tabular" title={t("edge.remaining")}>−{time(left)}</span>
    </div>

    <div class="volume" dir="ltr" use:wheelVolume>
      <button class="icon-btn" aria-label={s.volume === 0 ? t("player.unmute") : t("player.mute")} onclick={toggleMute}>
        <Icon name={s.volume === 0 ? "mute" : s.volume < 0.5 ? "volume-low" : "volume"} size={16} />
      </button>
      <div class="slider">
        <Slider label={t("player.volume")} valueText={`${Math.round(s.volume * 100)}%`} value={s.volume} step={0.05} oninput={(v) => player.setVolume(v)} />
      </div>
    </div>
  </div>
{/if}

<style>
  :global(html:has(.handle)),
  :global(body:has(.handle)),
  :global(html:has(.bar)),
  :global(body:has(.bar)) {
    background: transparent;
    overflow: hidden;
  }
  .handle {
    position: fixed;
    inset: 0;
    display: grid;
    /* The grip sits against the screen edge; the window can be thicker. */
    place-items: end center;
    padding: 0;
    border: 0;
    background: transparent;
    cursor: pointer;
  }
  .handle.left {
    place-items: center start;
  }
  .handle.right {
    place-items: center end;
  }
  .grip {
    width: 100%;
    height: 6px;
    border-radius: 6px 6px 0 0;
    background: var(--art, var(--accent));
    opacity: 0.7;
    transition: opacity 0.15s, transform 0.15s;
    transform-origin: bottom;
  }
  .handle.side .grip {
    width: 6px;
    height: 100%;
    margin: 0;
    border-radius: 6px;
  }
  .handle:hover .grip,
  .handle:focus-visible .grip {
    opacity: 1;
    transform: scaleY(1.3);
  }
  .handle.left .grip {
    transform-origin: left;
  }
  .handle.right .grip {
    transform-origin: right;
  }
  .handle.side:hover .grip,
  .handle.side:focus-visible .grip {
    transform: scaleX(1.3);
  }

  .bar {
    position: fixed;
    inset: 0;
    isolation: isolate;
    overflow: hidden;
    border-radius: 16px;
    color: var(--text);
    box-shadow: inset 0 0 0 1px var(--border);
    display: grid;
    grid-template-columns: auto minmax(120px, 220px) auto minmax(200px, 1fr) minmax(100px, 150px);
    align-items: center;
    gap: 16px;
    padding: 0 20px 0 16px;
    user-select: none;
    animation: rise 0.24s cubic-bezier(0.2, 0.8, 0.2, 1) both;
  }
  .bar.side {
    grid-template-columns: 1fr;
    grid-auto-rows: auto;
    justify-items: center;
    align-content: center;
    gap: 14px;
    padding: 20px;
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(12px);
    }
  }
  .bar.side {
    animation-name: fade;
  }
  @keyframes fade {
    from {
      opacity: 0;
      transform: scale(0.97);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .bar {
      animation: none;
    }
  }
  .bg {
    position: absolute;
    inset: 0;
    z-index: -1;
    background: color-mix(in srgb, var(--bg) 82%, transparent);
    backdrop-filter: blur(30px) saturate(1.4);
    -webkit-backdrop-filter: blur(30px) saturate(1.4);
  }
  .bg::before {
    content: "";
    position: absolute;
    inset: 0;
    background: var(--art, transparent);
    opacity: 0.12;
  }
  .art {
    position: relative;
    line-height: 0;
  }
  .expand {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    border: 0;
    border-radius: 8px;
    color: #fff;
    background: rgb(0 0 0 / 0.45);
    cursor: pointer;
    opacity: 0;
    transition: opacity 0.15s;
  }
  .bar.side .expand {
    border-radius: 12px;
  }
  .art:hover .expand,
  .expand:focus-visible {
    opacity: 1;
  }
  .text {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .bar.side .text {
    width: 100%;
    text-align: center;
  }
  .title {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sub {
    font-size: 13px;
    color: var(--text-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .album {
    color: var(--text-3);
  }
  .transport {
    display: flex;
    align-items: center;
    gap: 2px;
  }
  .transport .play {
    width: 44px;
    height: 44px;
  }
  .quiet {
    color: var(--text-3);
  }
  .quiet.on {
    color: var(--accent-text, var(--accent));
  }
  .seek {
    min-width: 0;
    width: 100%;
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .seek .slider {
    flex: 1;
    min-width: 0;
  }
  .time {
    font-size: 12px;
    color: var(--text-2);
    min-width: 40px;
  }
  .seek .time:last-child {
    text-align: end;
  }
  .volume {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
  }
  .volume .slider {
    flex: 1;
  }
</style>
