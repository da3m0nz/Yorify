<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { api } from "../lib/api";

  let { height = 56 }: { height?: number } = $props();
  let canvas: HTMLCanvasElement;
  let width = $state(0);

  // Ask the audio thread for bands only while this is on screen.
  $effect(() => {
    api.setSpectrum(true);
    const off = listen<number[]>("spectrum", (e) => draw(e.payload));
    return () => {
      api.setSpectrum(false);
      off.then((f) => f());
    };
  });

  function draw(bands: number[]) {
    if (!canvas || !width) return;
    const dpr = window.devicePixelRatio || 1;
    if (canvas.width !== Math.round(width * dpr)) {
      canvas.width = Math.round(width * dpr);
      canvas.height = Math.round(height * dpr);
    }
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, width, height);
    ctx.fillStyle = getComputedStyle(canvas).color;
    const gap = 4;
    const w = (width - gap * (bands.length - 1)) / bands.length;
    bands.forEach((b, i) => {
      const h = Math.max(3, b * height);
      const x = i * (w + gap);
      ctx.beginPath();
      ctx.roundRect(x, height - h, w, h, Math.min(3, w / 2));
      ctx.fill();
    });
  }
</script>

<div class="spectrum" bind:clientWidth={width} aria-hidden="true">
  <canvas bind:this={canvas} style="width:{width}px;height:{height}px"></canvas>
</div>

<style>
  .spectrum {
    width: 100%;
    color: var(--accent);
    opacity: 0.85;
  }
  canvas {
    display: block;
  }
  @media (prefers-reduced-motion: reduce) {
    .spectrum {
      display: none;
    }
  }
</style>
