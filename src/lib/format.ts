import { digits, i18n, num, t } from "./i18n.svelte";

export function time(ms: number): string {
  if (!isFinite(ms) || ms < 0) ms = 0;
  const s = Math.floor(ms / 1000);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = String(s % 60).padStart(2, "0");
  return digits(h ? `${h}:${String(m).padStart(2, "0")}:${sec}` : `${m}:${sec}`);
}

export function longDuration(ms: number): string {
  const min = Math.round(ms / 60000);
  if (min < 60) return t("dur.min", { m: min });
  return t("dur.hr", { h: Math.floor(min / 60), m: min % 60 });
}

export function bytes(n: number): string {
  const u = i18n.lang === "fa" ? ["بایت", "کیلوبایت", "مگابایت", "گیگابایت", "ترابایت"] : ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  while (n >= 1024 && i < u.length - 1) {
    n /= 1024;
    i++;
  }
  return `${digits(n.toFixed(i >= 3 ? 1 : 0))} ${u[i]}`;
}

export { num };

/** Technical format labels stay in Latin script in both languages. */
export function quality(t: { codec: string | null; bit_depth: number | null; sample_rate: number | null }): string {
  if (!t.codec) return "";
  if (t.codec === "DSD" && t.sample_rate) return `DSD${Math.round(t.sample_rate / 44100)}`;
  if (t.bit_depth && t.sample_rate) return `${t.codec} ${t.bit_depth}/${+(t.sample_rate / 1000).toFixed(1)}`;
  return t.codec;
}

/** Hi-res: anything above CD quality. */
export const isHiRes = (t: { bit_depth: number | null; sample_rate: number | null }) =>
  (t.bit_depth ?? 0) > 16 || (t.sample_rate ?? 0) > 48000;
