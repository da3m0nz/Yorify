<script lang="ts">
  // The full-screen visualizer: the music drawn as bars, a ring, the wave or a
  // soft glow, in the colors of the artwork. The audio thread sends the detail
  // ("visual" events) only while this is open.
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount } from "svelte";
  import { api, coverUrl } from "../lib/api";
  import { name, t, type Key } from "../lib/i18n.svelte";
  import { modal, player } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";

  type Visual = { bands: number[]; wave: number[]; level: number };
  const MODES = ["bars", "ring", "wave", "glow"] as const;
  type Mode = (typeof MODES)[number];

  const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;
  let mode = $state<Mode>((MODES as readonly string[]).includes(localStorage.getItem("vizMode") ?? "") ? (localStorage.getItem("vizMode") as Mode) : "bars");
  let width = $state(0);
  let height = $state(0);
  let canvas = $state<HTMLCanvasElement>();
  let artEl: HTMLSpanElement;
  let accentEl: HTMLSpanElement;
  let idle = $state(false);
  let root: HTMLDivElement;

  const tr = $derived(player.track);

  // What the audio thread sent last, and what is on screen (eased toward it).
  let target: Visual = { bands: new Array(64).fill(0), wave: new Array(256).fill(0), level: 0 };
  const shown = { bands: new Array(64).fill(0), wave: new Array(256).fill(0), level: 0 };
  let cover: HTMLImageElement | null = null;
  let colors = { art: "#E0A23B", accent: "#E0A23B" };

  function setMode(m: Mode) {
    mode = m;
    localStorage.setItem("vizMode", m);
  }
  function step(d: number) {
    setMode(MODES[(MODES.indexOf(mode) + d + MODES.length) % MODES.length]);
  }
  const close = () => (modal.visualizer = false);

  // The artwork, for the ring, and the colors, whenever the song changes.
  $effect(() => {
    const id = tr?.album_id;
    const has = tr?.has_cover;
    cover = null;
    if (id != null && has) {
      const img = new Image();
      img.onload = () => {
        if (player.track?.album_id === id) cover = img;
      };
      img.src = coverUrl(id);
    }
    // --art changes a moment after the song does.
    const timer = setTimeout(readColors, 600);
    readColors();
    return () => clearTimeout(timer);
  });
  function readColors() {
    if (!artEl || !accentEl) return;
    colors = { art: getComputedStyle(artEl).color, accent: getComputedStyle(accentEl).color };
  }

  onMount(() => {
    const win = getCurrentWindow();
    let wasFull = false;
    win.isFullscreen().then((f) => {
      wasFull = f;
      if (!f) win.setFullscreen(true).catch(() => {});
    });
    root.focus();
    // These keys belong to the visualizer while it's open.
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") close();
      else if (e.key === "ArrowLeft") step(-1);
      else if (e.key === "ArrowRight") step(1);
      else return;
      e.preventDefault();
      e.stopPropagation();
    };
    window.addEventListener("keydown", onKey, true);

    let frame = 0;
    let off: Promise<() => void> | null = null;
    if (!reduced) {
      api.setVisualizer(true);
      off = listen<Visual>("visual", (e) => (target = e.payload));
      const loop = () => {
        draw();
        frame = requestAnimationFrame(loop);
      };
      frame = requestAnimationFrame(loop);
    }
    return () => {
      window.removeEventListener("keydown", onKey, true);
      cancelAnimationFrame(frame);
      if (!reduced) api.setVisualizer(false);
      off?.then((f) => f());
      if (!wasFull) win.setFullscreen(false).catch(() => {});
    };
  });

  // The controls fade away while the mouse rests.
  let idleTimer: ReturnType<typeof setTimeout> | undefined;
  function wake() {
    idle = false;
    clearTimeout(idleTimer);
    idleTimer = setTimeout(() => (idle = true), 2500);
  }
  onMount(() => {
    wake();
    return () => clearTimeout(idleTimer);
  });

  function ease() {
    const k = 0.35;
    for (let i = 0; i < shown.bands.length; i++) shown.bands[i] += ((target.bands[i] ?? 0) - shown.bands[i]) * k;
    for (let i = 0; i < shown.wave.length; i++) shown.wave[i] += ((target.wave[i] ?? 0) - shown.wave[i]) * 0.5;
    shown.level += (target.level - shown.level) * 0.2;
  }

  let spin = 0;
  function draw() {
    if (!canvas || !width || !height) return;
    const dpr = window.devicePixelRatio || 1;
    const W = width;
    const H = height;
    if (canvas.width !== Math.round(W * dpr) || canvas.height !== Math.round(H * dpr)) {
      canvas.width = Math.round(W * dpr);
      canvas.height = Math.round(H * dpr);
    }
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ease();
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, W, H);
    spin += 0.002 + shown.level * 0.004;
    if (mode === "bars") bars(ctx, W, H);
    else if (mode === "ring") ring(ctx, W, H);
    else if (mode === "wave") wave(ctx, W, H);
    else glow(ctx, W, H);
  }

  function bars(ctx: CanvasRenderingContext2D, W: number, H: number) {
    const n = shown.bands.length;
    const side = Math.max(32, W * 0.06);
    const gap = Math.max(3, (W - side * 2) / n / 4);
    const w = (W - side * 2 - gap * (n - 1)) / n;
    const base = H * 0.68;
    const tall = H * 0.5;
    const grad = ctx.createLinearGradient(0, base - tall, 0, base);
    grad.addColorStop(0, colors.accent);
    grad.addColorStop(1, colors.art);
    for (let i = 0; i < n; i++) {
      const h = Math.max(4, shown.bands[i] * tall);
      const x = side + i * (w + gap);
      ctx.fillStyle = grad;
      ctx.globalAlpha = 1;
      ctx.beginPath();
      ctx.roundRect(x, base - h, w, h, Math.min(6, w / 2));
      ctx.fill();
      // A faint reflection underneath.
      ctx.globalAlpha = 0.18;
      ctx.beginPath();
      ctx.roundRect(x, base + 6, w, h * 0.35, Math.min(6, w / 2));
      ctx.fill();
    }
    ctx.globalAlpha = 1;
  }

  function ring(ctx: CanvasRenderingContext2D, W: number, H: number) {
    const cx = W / 2;
    const cy = H / 2;
    const r0 = Math.min(W, H) * 0.17 * (1 + shown.level * 0.06);
    const reach = Math.min(W, H) * 0.22;
    const n = shown.bands.length;
    ctx.lineCap = "round";
    ctx.lineWidth = Math.max(3, (2 * Math.PI * r0) / (n * 2) * 0.55);
    for (let i = 0; i < n * 2; i++) {
      // Mirrored, so low notes meet at the top and the bottom.
      const b = shown.bands[i < n ? i : n * 2 - 1 - i];
      const a = (i / (n * 2)) * Math.PI * 2 - Math.PI / 2 + spin;
      const len = 4 + b * reach;
      ctx.strokeStyle = i % 2 ? colors.accent : colors.art;
      ctx.beginPath();
      ctx.moveTo(cx + Math.cos(a) * (r0 + 10), cy + Math.sin(a) * (r0 + 10));
      ctx.lineTo(cx + Math.cos(a) * (r0 + 10 + len), cy + Math.sin(a) * (r0 + 10 + len));
      ctx.stroke();
    }
    ctx.save();
    ctx.beginPath();
    ctx.arc(cx, cy, r0, 0, Math.PI * 2);
    ctx.clip();
    if (cover) ctx.drawImage(cover, cx - r0, cy - r0, r0 * 2, r0 * 2);
    else {
      ctx.fillStyle = colors.art;
      ctx.fill();
    }
    ctx.restore();
  }

  function wave(ctx: CanvasRenderingContext2D, W: number, H: number) {
    const n = shown.wave.length;
    const cy = H * 0.5;
    const amp = H * 0.32;
    const line = (scale: number, color: string, width: number, alpha: number) => {
      ctx.strokeStyle = color;
      ctx.globalAlpha = alpha;
      ctx.lineWidth = width;
      ctx.lineJoin = "round";
      ctx.beginPath();
      for (let i = 0; i < n; i++) {
        const x = (i / (n - 1)) * W;
        // Soften the ends so the line meets the edges at the middle.
        const edge = Math.sin((i / (n - 1)) * Math.PI);
        const y = cy + shown.wave[i] * amp * scale * edge;
        if (i) ctx.lineTo(x, y);
        else ctx.moveTo(x, y);
      }
      ctx.stroke();
    };
    line(1.25, colors.accent, 10, 0.12);
    line(1.1, colors.art, 5, 0.3);
    line(1, "#ffffff", 2.5, 0.95);
    ctx.globalAlpha = 1;
  }

  /** The same color, fully see-through, so gradients don't pass through black. */
  function clear(color: string) {
    const m = color.match(/\d+(\.\d+)?/g);
    if (color.startsWith("#")) return color.slice(0, 7) + "00";
    return m && m.length >= 3 ? `rgba(${m[0]}, ${m[1]}, ${m[2]}, 0)` : "rgba(255, 255, 255, 0)";
  }

  function glow(ctx: CanvasRenderingContext2D, W: number, H: number) {
    const b = shown.bands;
    const avg = (from: number, to: number) => b.slice(from, to).reduce((s, x) => s + x, 0) / (to - from);
    const parts = [
      { v: avg(0, 10), color: colors.art, r: 0.42, speed: 1 },
      { v: avg(10, 30), color: colors.accent, r: 0.34, speed: -1.4 },
      { v: avg(30, 64), color: "#ffffff", r: 0.2, speed: 2.1 },
    ];
    const size = Math.min(W, H);
    ctx.globalCompositeOperation = "lighter";
    parts.forEach((p, i) => {
      const a = spin * p.speed + (i * Math.PI * 2) / 3;
      const x = W / 2 + Math.cos(a) * size * 0.12;
      const y = H / 2 + Math.sin(a) * size * 0.1;
      const r = size * p.r * (0.6 + p.v * 0.7);
      const g = ctx.createRadialGradient(x, y, 0, x, y, r);
      g.addColorStop(0, p.color);
      g.addColorStop(1, clear(p.color));
      ctx.globalAlpha = 0.25 + p.v * 0.6;
      ctx.fillStyle = g;
      ctx.fillRect(0, 0, W, H);
    });
    ctx.globalAlpha = 1;
    ctx.globalCompositeOperation = "source-over";
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div
  class="viz"
  class:idle
  bind:this={root}
  bind:clientWidth={width}
  bind:clientHeight={height}
  role="dialog"
  aria-modal="true"
  aria-label={t("viz.title")}
  tabindex="-1"
  onpointermove={wake}
  onpointerdown={wake}
>
  {#if tr?.has_cover}
    <img class="backdrop" src={coverUrl(tr.album_id)} alt="" aria-hidden="true" />
  {/if}
  <span class="probe art" bind:this={artEl}></span>
  <span class="probe accent" bind:this={accentEl}></span>
  {#if reduced}
    <!-- Reduce motion: the artwork stands still instead. -->
    <div class="still">
      {#if tr?.has_cover}<img src={coverUrl(tr.album_id)} alt="" />{/if}
    </div>
  {:else}
    <canvas bind:this={canvas} style="width:{width}px;height:{height}px" aria-hidden="true"></canvas>
  {/if}

  <button class="icon-btn close chrome" aria-label={t("viz.close")} title={t("viz.close")} onclick={close}>
    <Icon name="close" size={20} />
  </button>

  <div class="bottom">
    {#if tr}
      <div class="song">
        <div class="title" dir="auto">{tr.title}</div>
        <div class="artist" dir="auto"><bdi>{name(tr.artist)}</bdi> · <bdi>{name(tr.album)}</bdi></div>
      </div>
    {/if}
    <div class="chrome controls">
      <div class="modes" role="radiogroup" aria-label={t("viz.modes")}>
        {#each MODES as m (m)}
          <button role="radio" aria-checked={mode === m} class:on={mode === m} onclick={() => setMode(m)}>
            {t(`viz.${m}` as Key)}
          </button>
        {/each}
      </div>
      <div class="transport">
        <button class="icon-btn" aria-label={t("player.previous")} onclick={() => player.prev()}><Icon name="prev" size={20} /></button>
        <button class="icon-btn play" aria-label={player.s.playing ? t("action.pause") : t("action.play")} onclick={() => player.toggle()}>
          <Icon name={player.s.playing ? "pause" : "play"} size={22} />
        </button>
        <button class="icon-btn" aria-label={t("player.next")} onclick={() => player.next()}><Icon name="next" size={20} /></button>
      </div>
      <div class="hint">{t("viz.hint")}</div>
    </div>
  </div>
</div>

<style>
  .viz {
    position: fixed;
    inset: 0;
    z-index: 200;
    overflow: hidden;
    background: #14140f;
    color: #f2f1ec;
    outline: none;
    animation: in 0.3s ease-out;
  }
  .viz.idle {
    cursor: none;
  }
  @keyframes in {
    from {
      opacity: 0;
    }
  }
  .backdrop {
    position: absolute;
    inset: -10%;
    width: 120%;
    height: 120%;
    object-fit: cover;
    filter: blur(80px) saturate(1.3);
    opacity: 0.35;
  }
  .probe {
    display: none;
  }
  .probe.art {
    color: var(--art, var(--accent));
  }
  .probe.accent {
    color: var(--accent);
  }
  canvas {
    position: absolute;
    inset: 0;
    display: block;
  }
  .still {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
  }
  .still img {
    width: min(48vh, 480px);
    aspect-ratio: 1;
    object-fit: cover;
    border-radius: var(--radius-lg, 16px);
    box-shadow: 0 24px 64px rgba(0, 0, 0, 0.5);
  }
  .chrome {
    transition: opacity 0.4s ease;
  }
  .idle .chrome {
    opacity: 0;
    pointer-events: none;
  }
  .close {
    position: absolute;
    top: 24px;
    right: 24px;
    color: inherit;
    background: rgba(255, 255, 255, 0.1);
  }
  .bottom {
    position: absolute;
    left: 48px;
    right: 48px;
    bottom: 40px;
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 24px;
  }
  .song {
    min-width: 0;
    text-shadow: 0 1px 12px rgba(0, 0, 0, 0.4);
  }
  .title {
    font-size: 32px;
    font-weight: 700;
    letter-spacing: -0.01em;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .artist {
    margin-top: 4px;
    font-size: 17px;
    opacity: 0.75;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .controls {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 12px;
    flex-shrink: 0;
  }
  .modes {
    display: flex;
    padding: 4px;
    gap: 2px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.1);
    backdrop-filter: blur(20px);
  }
  .modes button {
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    font-size: 13px;
    font-weight: 500;
    padding: 6px 14px;
    border-radius: 999px;
    cursor: pointer;
    opacity: 0.75;
  }
  .modes button.on {
    background: rgba(255, 255, 255, 0.9);
    color: #14140f;
    opacity: 1;
  }
  .modes button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .transport {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .transport .icon-btn {
    color: inherit;
  }
  .transport .play {
    width: 48px;
    height: 48px;
    border-radius: 50%;
    background: rgba(255, 255, 255, 0.9);
    color: #14140f;
  }
  .hint {
    font-size: 12px;
    opacity: 0.55;
  }
  @media (prefers-reduced-motion: reduce) {
    .viz {
      animation: none;
    }
  }
</style>
