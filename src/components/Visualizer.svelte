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

  type Visual = { bands: number[]; wave: number[]; level: number; peak: [number, number]; rms: [number, number] };
  const MODES = ["bars", "ring", "wave", "glow", "meters"] as const;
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
  let target: Visual = { bands: new Array(64).fill(0), wave: new Array(256).fill(0), level: 0, peak: [0, 0], rms: [0, 0] };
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
    else if (mode === "meters") meters(ctx, W, H);
    else glow(ctx, W, H);
  }

  // ---- Meters: oscilloscope, spectrogram, peak and VU meters.
  const dB = (x: number) => 20 * Math.log10(Math.max(x, 1e-6));
  // Peak: falls 20 dB a second, holds its top for 1.5 s. VU: about 300 ms to settle.
  const meter = { peak: [-90, -90], hold: [-90, -90], holdAt: [0, 0], vu: [-90, -90], clipAt: [0, 0], at: 0 };
  let history: HTMLCanvasElement | null = null;

  function meters(ctx: CanvasRenderingContext2D, W: number, H: number) {
    const now = performance.now();
    const dt = Math.min(0.1, (now - (meter.at || now)) / 1000);
    meter.at = now;
    for (const c of [0, 1]) {
      const p = dB(target.peak[c]);
      meter.peak[c] = Math.max(p, meter.peak[c] - 20 * dt);
      if (p >= meter.hold[c] || now - meter.holdAt[c] > 1500) {
        meter.hold[c] = p;
        meter.holdAt[c] = now;
      }
      if (target.peak[c] >= 0.999) meter.clipAt[c] = now;
      // 0 VU is -18 dBFS.
      const vu = dB(target.rms[c]) + 18;
      meter.vu[c] += (vu - meter.vu[c]) * Math.min(1, dt / 0.3);
    }

    const pad = Math.max(32, W * 0.04);
    const top = 80;
    const bottom = H - 190;
    const gap = 24;
    const graphH = Math.max(120, (bottom - top) * 0.6);
    const scopeW = (W - pad * 2 - gap) * 0.4;
    const ink = "rgba(242, 241, 236, ";
    ctx.font = '600 11px Inter, "Vazirmatn", system-ui, sans-serif';
    ctx.textBaseline = "middle";

    const panel = (x: number, y: number, w: number, h: number, label: string) => {
      ctx.fillStyle = "rgba(0, 0, 0, 0.35)";
      ctx.beginPath();
      ctx.roundRect(x, y, w, h, 12);
      ctx.fill();
      ctx.fillStyle = ink + "0.6)";
      ctx.textAlign = "left";
      ctx.fillText(label, x + 12, y + 16);
    };

    // Oscilloscope.
    const sx = pad;
    panel(sx, top, scopeW, graphH, t("viz.scope").toUpperCase());
    const cy = top + graphH / 2 + 8;
    const amp = (graphH - 40) / 2;
    ctx.strokeStyle = ink + "0.12)";
    ctx.lineWidth = 1;
    for (const k of [-1, -0.5, 0, 0.5, 1]) {
      ctx.beginPath();
      ctx.moveTo(sx + 12, cy + k * amp);
      ctx.lineTo(sx + scopeW - 12, cy + k * amp);
      ctx.stroke();
    }
    ctx.strokeStyle = colors.accent;
    ctx.lineWidth = 2;
    ctx.lineJoin = "round";
    ctx.beginPath();
    const n = shown.wave.length;
    for (let i = 0; i < n; i++) {
      const x = sx + 12 + (i / (n - 1)) * (scopeW - 24);
      const y = cy - shown.wave[i] * amp;
      if (i) ctx.lineTo(x, y);
      else ctx.moveTo(x, y);
    }
    ctx.stroke();

    // Spectrogram: time runs left to right, low notes at the bottom.
    const gx = sx + scopeW + gap;
    const gw = W - pad - gx;
    panel(gx, top, gw, graphH, t("viz.spectrogram").toUpperCase());
    const iw = Math.max(1, Math.floor(gw - 24));
    const ih = Math.max(1, Math.floor(graphH - 40));
    if (!history || history.width !== iw || history.height !== ih) {
      history = document.createElement("canvas");
      history.width = iw;
      history.height = ih;
    }
    const hctx = history.getContext("2d");
    if (hctx) {
      hctx.drawImage(history, -2, 0);
      hctx.clearRect(iw - 2, 0, 2, ih);
      const bands = target.bands;
      const bh = ih / bands.length;
      for (let i = 0; i < bands.length; i++) {
        hctx.fillStyle = heat(bands[i]);
        hctx.fillRect(iw - 2, ih - (i + 1) * bh, 2, Math.ceil(bh));
      }
      ctx.drawImage(history, gx + 12, top + 28);
    }

    // Peak and VU meters, left and right.
    const my = top + graphH + gap;
    const mh = Math.min(132, Math.max(96, bottom - my));
    const mw = (W - pad * 2 - gap) / 2;
    bar(ctx, pad, my, mw, mh, t("viz.peak").toUpperCase(), meter.peak, meter.hold, -60, 0, [-60, -40, -20, -12, -6, -3, 0], 0, now, "dBFS");
    bar(ctx, pad + mw + gap, my, mw, mh, "VU", meter.vu, null, -20, 3, [-20, -10, -7, -5, -3, -1, 0, 1, 3], 0, now, "VU");

    function bar(
      ctx: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, label: string,
      v: number[], hold: number[] | null, lo: number, hi: number, ticks: number[], red: number, now: number, unit: string,
    ) {
      panel(x, y, w, h, label);
      const lx = x + 36;
      const lw = w - 36 - 84;
      const pos = (d: number) => lx + ((Math.min(hi, Math.max(lo, d)) - lo) / (hi - lo)) * lw;
      const rowH = Math.min(18, (h - 64) / 2);
      ["L", "R"].forEach((name, c) => {
        const ry = y + 32 + c * (rowH + 10);
        ctx.fillStyle = ink + "0.6)";
        ctx.textAlign = "left";
        ctx.fillText(name, x + 14, ry + rowH / 2);
        ctx.fillStyle = ink + "0.08)";
        ctx.beginPath();
        ctx.roundRect(lx, ry, lw, rowH, 4);
        ctx.fill();
        const end = pos(v[c]);
        const redAt = pos(red);
        ctx.fillStyle = colors.accent;
        ctx.beginPath();
        ctx.roundRect(lx, ry, Math.max(0, Math.min(end, redAt) - lx), rowH, 4);
        ctx.fill();
        if (end > redAt) {
          ctx.fillStyle = "#E2664C";
          ctx.fillRect(redAt, ry, end - redAt, rowH);
        }
        if (hold && hold[c] > lo) {
          ctx.fillStyle = "#ffffff";
          ctx.fillRect(pos(hold[c]) - 1, ry, 2, rowH);
        }
        // The reading, and a red light for a sample at full scale in the last two seconds.
        const clip = unit === "dBFS" && now - meter.clipAt[c] < 2000;
        ctx.fillStyle = clip ? "#E2664C" : ink + "0.9)";
        ctx.textAlign = "right";
        const val = (hold ? hold[c] : v[c]);
        ctx.fillText(val < lo - 40 ? "−∞" : (val > 0 ? "+" : val < 0 ? "−" : "") + Math.abs(val).toFixed(1), x + w - 14, ry + rowH / 2);
      });
      const ty = y + 32 + 2 * (rowH + 10) + 4;
      ctx.fillStyle = ink + "0.5)";
      ctx.textAlign = "center";
      for (const d of ticks) {
        ctx.fillRect(pos(d), ty - 2, 1, 4);
        ctx.fillText((d > 0 ? "+" : d < 0 ? "−" : "") + Math.abs(d), pos(d), ty + 10);
      }
    }
  }

  /** Clear to the accent colour to white, for the spectrogram. */
  function rgbOf(color: string): [number, number, number] {
    if (color.startsWith("#") && color.length >= 7) return [1, 3, 5].map((i) => parseInt(color.slice(i, i + 2), 16)) as [number, number, number];
    const m = color.match(/\d+(\.\d+)?/g);
    return m && m.length >= 3 ? [+m[0], +m[1], +m[2]] : [224, 162, 59];
  }
  function heat(v: number) {
    const x = Math.max(0, Math.min(1, v));
    if (x < 0.15) return "rgba(0, 0, 0, 0)";
    const a = Math.min(1, (x - 0.15) / 0.4);
    const w = Math.max(0, (x - 0.75) / 0.25) * 0.85;
    const [r, g, b] = rgbOf(colors.accent).map((c) => Math.round(c + (255 - c) * w));
    return `rgba(${r}, ${g}, ${b}, ${a.toFixed(3)})`;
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
