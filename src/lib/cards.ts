// Share cards: pictures of a song, a few lyric lines or a listening recap,
// in the colours of the artwork, drawn on a canvas and saved as PNG.
import { coverUrl } from "./covers.svelte";
import appIcon from "../assets/icon.png";
import { genColours, genCover } from "./gencover";

export const CARD_W = 1080;
export const CARD_H = 1350;
const FONT = 'Inter, "Vazirmatn", system-ui, sans-serif';
const INK = "#14140F";

export function loadImage(src: string): Promise<HTMLImageElement | null> {
  return new Promise((resolve) => {
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onload = () => resolve(img);
    img.onerror = () => resolve(null);
    img.src = src;
  });
}

export const cover = (albumId: number | null | undefined, has = true) =>
  albumId != null && has ? loadImage(coverUrl(albumId)) : Promise.resolve(null);

/** The artwork's main colour, as [r, g, b] (a soft violet without artwork). */
export function mainColour(img: HTMLImageElement | null): [number, number, number] {
  if (!img) return [94, 74, 190];
  const c = document.createElement("canvas");
  c.width = c.height = 24;
  const g = c.getContext("2d", { willReadFrequently: true })!;
  g.drawImage(img, 0, 0, 24, 24);
  const d = g.getImageData(0, 0, 24, 24).data;
  // Average weighted by saturation, so a coloured cover doesn't turn grey.
  let r = 0, gr = 0, b = 0, w = 0;
  for (let i = 0; i < d.length; i += 4) {
    const max = Math.max(d[i], d[i + 1], d[i + 2]);
    const min = Math.min(d[i], d[i + 1], d[i + 2]);
    const weight = 0.08 + (max - min) / 255;
    r += d[i] * weight;
    gr += d[i + 1] * weight;
    b += d[i + 2] * weight;
    w += weight;
  }
  return [r / w, gr / w, b / w].map(Math.round) as [number, number, number];
}

const rgb = ([r, g, b]: number[], a = 1) => `rgba(${r},${g},${b},${a})`;
const mix = (a: number[], b: number[], t: number) => a.map((v, i) => Math.round(v + (b[i] - v) * t));

export function canvas(): [HTMLCanvasElement, CanvasRenderingContext2D] {
  const c = document.createElement("canvas");
  c.width = CARD_W;
  c.height = CARD_H;
  return [c, c.getContext("2d")!];
}

/** The background: the artwork colour fading into ink, with a soft light at the top. */
export function background(g: CanvasRenderingContext2D, colour: number[], art: HTMLImageElement | null) {
  const top = mix(colour, [20, 20, 15], 0.25);
  const bottom = mix(colour, [20, 20, 15], 0.85);
  const grad = g.createLinearGradient(0, 0, CARD_W * 0.3, CARD_H);
  grad.addColorStop(0, rgb(top));
  grad.addColorStop(1, rgb(bottom));
  g.fillStyle = grad;
  g.fillRect(0, 0, CARD_W, CARD_H);
  if (art) {
    // The artwork itself, very blurred, for some texture.
    g.save();
    g.globalAlpha = 0.35;
    g.filter = "blur(80px) saturate(1.3)";
    // Larger than the card on every side, so the blur has no visible edge.
    const size = CARD_H + 500;
    g.drawImage(art, (CARD_W - size) / 2, -250, size, size);
    g.restore();
    const fade = g.createLinearGradient(0, CARD_H * 0.35, 0, CARD_H);
    fade.addColorStop(0, rgb(bottom, 0));
    fade.addColorStop(1, rgb(bottom, 0.95));
    g.fillStyle = fade;
    g.fillRect(0, 0, CARD_W, CARD_H);
  }
}

export function roundRect(g: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, r: number) {
  g.beginPath();
  g.roundRect(x, y, w, h, r);
}

/** The colour of a generated cover (for albums without artwork), as [r, g, b]. */
export function genColour(id: number | null | undefined, title: string): [number, number, number] | null {
  const gc = genCover(id, title);
  if (!gc) return null;
  const c = document.createElement("canvas").getContext("2d")!;
  c.fillStyle = genColours(gc)[0];
  c.fillRect(0, 0, 1, 1);
  const d = c.getImageData(0, 0, 1, 1).data;
  return [d[0], d[1], d[2]];
}

/** Artwork in a rounded square with a shadow; without artwork, the same generated cover as in the app. */
export function drawCover(
  g: CanvasRenderingContext2D,
  img: HTMLImageElement | null,
  x: number,
  y: number,
  size: number,
  r: number,
  colour: number[],
  round = false,
  gen?: { id: number | null | undefined; title: string },
) {
  g.save();
  g.shadowColor = "rgba(0,0,0,0.35)";
  g.shadowBlur = size / 10;
  g.shadowOffsetY = size / 40;
  roundRect(g, x, y, size, size, round ? size / 2 : r);
  g.fillStyle = rgb(mix(colour, [20, 20, 15], 0.4));
  g.fill();
  g.restore();
  g.save();
  roundRect(g, x, y, size, size, round ? size / 2 : r);
  g.clip();
  if (img) g.drawImage(img, x, y, size, size);
  else {
    const gc = gen ? genCover(gen.id, gen.title) : null;
    const grad = g.createLinearGradient(x, y, x + size, y + size);
    if (gc) {
      const [a, b] = genColours(gc);
      // Same direction as the CSS gradient: 0deg points up, angles turn clockwise.
      const rad = ((gc.angle - 90) * Math.PI) / 180;
      const cx = x + size / 2, cy = y + size / 2, len = size / 2;
      const lg = g.createLinearGradient(cx - Math.cos(rad) * len, cy - Math.sin(rad) * len, cx + Math.cos(rad) * len, cy + Math.sin(rad) * len);
      lg.addColorStop(0, a);
      lg.addColorStop(1, b);
      g.fillStyle = lg;
    } else {
      grad.addColorStop(0, rgb(mix(colour, [255, 255, 255], 0.2)));
      grad.addColorStop(1, rgb(mix(colour, [20, 20, 15], 0.5)));
      g.fillStyle = grad;
    }
    g.fillRect(x, y, size, size);
    const light = g.createRadialGradient(x + size * 0.25, y + size * 0.2, 0, x + size * 0.25, y + size * 0.2, size * 0.75);
    light.addColorStop(0, "rgba(255,255,255,0.22)");
    light.addColorStop(1, "rgba(255,255,255,0)");
    g.fillStyle = light;
    g.fillRect(x, y, size, size);
    if (gc?.letter) {
      g.fillStyle = "rgba(255,255,255,0.92)";
      g.font = `600 ${Math.round(size * 0.46)}px ${FONT}`;
      g.textAlign = "center";
      g.textBaseline = "middle";
      g.shadowColor = "rgba(0,0,0,0.18)";
      g.shadowBlur = size / 30;
      g.fillText(gc.letter, x + size / 2, y + size / 2 + size * 0.02);
      g.textAlign = "left";
      g.textBaseline = "alphabetic";
    }
  }
  g.restore();
}

export function font(g: CanvasRenderingContext2D, weight: number, size: number) {
  g.font = `${weight} ${size}px ${FONT}`;
}

/** Breaks text into lines that fit `width`; the last allowed line ends with "…". */
export function wrap(g: CanvasRenderingContext2D, text: string, width: number, maxLines: number): string[] {
  const words = text.split(/\s+/).filter(Boolean);
  const lines: string[] = [];
  let line = "";
  for (const w of words) {
    const next = line ? `${line} ${w}` : w;
    if (g.measureText(next).width <= width || !line) line = next;
    else {
      lines.push(line);
      line = w;
    }
  }
  if (line) lines.push(line);
  if (lines.length > maxLines) {
    const kept = lines.slice(0, maxLines);
    let last = kept[maxLines - 1];
    while (last && g.measureText(last + "…").width > width) last = last.slice(0, -1);
    kept[maxLines - 1] = last + "…";
    return kept;
  }
  return lines.map((l) => {
    if (g.measureText(l).width <= width) return l;
    let s = l;
    while (s && g.measureText(s + "…").width > width) s = s.slice(0, -1);
    return s + "…";
  });
}

/** Text that starts with a right-to-left letter (Persian, Arabic, Hebrew). */
export const isRtl = (s: string) => /^[^A-Za-z0-9]*[\u0590-\u08FF\uFB1D-\uFEFC]/.test(s);

/** Draws text in its own direction (Persian and Arabic run right to left), at the same place. */
export function text(g: CanvasRenderingContext2D, s: string, x: number, y: number, align: CanvasTextAlign = "left") {
  const rtl = /^[^A-Za-z0-9]*[֐-ࣿיִ-ﻼ]/.test(s);
  g.direction = rtl ? "rtl" : "ltr";
  g.textAlign = align;
  g.fillText(s, x, y);
  g.direction = "ltr";
  g.textAlign = "left";
}

/** The small Yorify mark and a line of text at the bottom of every card. */
export async function footer(g: CanvasRenderingContext2D, caption: string) {
  const icon = await loadImage(appIcon);
  const y = CARD_H - 96;
  if (icon) g.drawImage(icon, 72, y - 28, 56, 56);
  g.fillStyle = "rgba(255,255,255,0.92)";
  font(g, 600, 30);
  g.textBaseline = "middle";
  g.textAlign = "left";
  g.fillText("Yorify", 144, y);
  if (caption) {
    g.fillStyle = "rgba(255,255,255,0.6)";
    font(g, 500, 26);
    g.textAlign = "right";
    g.fillText(caption, CARD_W - 72, y);
  }
  g.textBaseline = "alphabetic";
  g.textAlign = "left";
}

export async function fontsReady() {
  await Promise.all([400, 500, 600, 700].flatMap((w) => [document.fonts.load(`${w} 40px Inter`), document.fonts.load(`${w} 40px Vazirmatn`, "\u0645")])).catch(() => {});
}

export { INK, rgb, mix };
