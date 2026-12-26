// Two styles, each light or dark (or following the system):
// - Default: solid paper or ink.
// - Glass: see-through panels over the blurred artwork of the song that is playing.
// Either can take its accent colour from the artwork.

export type Mode = "system" | "light" | "dark";
export type Style = "default" | "glass";

const media = window.matchMedia("(prefers-color-scheme: dark)");

// Before 1.3 one setting held all four choices ("glass" was always dark).
function migrate(): { mode: Mode; style: Style } {
  const old = localStorage.getItem("theme");
  if (old === "glass") return { mode: "dark", style: "glass" };
  return { mode: old === "light" || old === "dark" ? old : "system", style: "default" };
}
const first = migrate();

export const theme = $state<{ mode: Mode; style: Style; artAccent: boolean; dark: boolean }>({
  mode: (localStorage.getItem("themeMode") as Mode) || first.mode,
  style: (localStorage.getItem("themeStyle") as Style) || first.style,
  artAccent: localStorage.getItem("artAccent") === "1",
  dark: media.matches,
});

/** The colour of the playing album's artwork ("#rrggbb"), when it has one. */
export const art = $state<{ color: string | null }>({ color: null });

function rgb(hex: string): [number, number, number] | null {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return null;
  const n = parseInt(m[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function luminance([r, g, b]: [number, number, number]): number {
  const c = (v: number) => {
    v /= 255;
    return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * c(r) + 0.7152 * c(g) + 0.0722 * c(b);
}

function mix(a: [number, number, number], b: [number, number, number], t: number): [number, number, number] {
  return [0, 1, 2].map((i) => Math.round(a[i] + (b[i] - a[i]) * t)) as [number, number, number];
}

const hex = (c: [number, number, number]) => "#" + c.map((v) => v.toString(16).padStart(2, "0")).join("");

/** Moves a colour toward black or white until text in it reads at 4.5:1 on the page. */
function readable(c: [number, number, number], dark: boolean): [number, number, number] {
  const page = dark ? 0.012 : 0.88; // ink-deep / paper
  const target = dark ? [255, 255, 255] : [0, 0, 0];
  for (let t = 0; t <= 1; t += 0.05) {
    const m = mix(c, target as [number, number, number], t);
    const l = luminance(m);
    const ratio = dark ? (l + 0.05) / (page + 0.05) : (page + 0.05) / (l + 0.05);
    if (ratio >= 4.5) return m;
  }
  return target as [number, number, number];
}

function applyAccent() {
  const s = document.documentElement.style;
  const c = theme.artAccent && art.color ? rgb(art.color) : null;
  if (!c) {
    s.removeProperty("--accent");
    s.removeProperty("--accent-text");
    s.removeProperty("--on-accent");
    return;
  }
  // Very dark or grey artwork makes a poor accent: lift it a little.
  const fill = luminance(c) < 0.08 ? mix(c, [255, 255, 255], 0.35) : c;
  s.setProperty("--accent", hex(fill));
  s.setProperty("--accent-text", hex(readable(fill, theme.dark)));
  // Ink or white, whichever reads better on the accent (they tie near 0.18).
  const l = luminance(fill);
  s.setProperty("--on-accent", (l + 0.05) / 0.064 > 1.05 / (l + 0.05) ? "#1f1e1c" : "#ffffff");
}

function apply() {
  theme.dark = theme.mode === "dark" || (theme.mode === "system" && media.matches);
  const root = document.documentElement;
  root.dataset.theme = theme.dark ? "dark" : "light";
  if (theme.style === "glass") root.dataset.glass = "";
  else delete root.dataset.glass;
  applyAccent();
}

export function setMode(mode: Mode) {
  theme.mode = mode;
  localStorage.setItem("themeMode", mode);
  apply();
}

export function setStyle(style: Style) {
  theme.style = style;
  localStorage.setItem("themeStyle", style);
  apply();
}

export function setArtAccent(on: boolean) {
  theme.artAccent = on;
  localStorage.setItem("artAccent", on ? "1" : "0");
  applyAccent();
}

export function setArtColor(color: string | null) {
  art.color = color;
  if (color) document.documentElement.style.setProperty("--art", color);
  else document.documentElement.style.removeProperty("--art");
  applyAccent();
}

// The main window and the mini player share these settings.
window.addEventListener("storage", (e) => {
  if (e.key === "themeMode" && e.newValue) theme.mode = e.newValue as Mode;
  else if (e.key === "themeStyle" && e.newValue) theme.style = e.newValue as Style;
  else if (e.key === "artAccent") theme.artAccent = e.newValue === "1";
  else return;
  apply();
});

media.addEventListener("change", apply);
apply();
