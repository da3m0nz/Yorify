import type { Track, TrackSort } from "./api";
import { quality } from "./format";
import { t, type Key } from "./i18n.svelte";

/** Extra columns the Songs list can show, after title and album. */
export type Column = "track" | "year" | "format" | "quality" | "bitrate" | "dr" | "plays" | "rating" | "path";

export const COLUMNS: { id: Column; width: string; sort?: TrackSort; end?: boolean }[] = [
  { id: "track", width: "48px", end: true },
  { id: "year", width: "56px", sort: "year", end: true },
  { id: "format", width: "64px", sort: "format" },
  { id: "quality", width: "112px", sort: "quality" },
  { id: "bitrate", width: "80px", sort: "bitrate", end: true },
  { id: "dr", width: "48px", end: true },
  { id: "plays", width: "56px", sort: "plays", end: true },
  { id: "rating", width: "72px", sort: "rating" },
  { id: "path", width: "minmax(0, 1fr)" },
];

function load(): Column[] {
  try {
    const v = JSON.parse(localStorage.getItem("songColumns") || "[]");
    return Array.isArray(v) ? v.filter((c) => COLUMNS.some((k) => k.id === c)) : [];
  } catch {
    return [];
  }
}

export const columns = $state<{ list: Column[] }>({ list: load() });

export function toggleColumn(c: Column) {
  const on = columns.list.includes(c);
  // Keep the order of COLUMNS whatever order they were switched on in.
  columns.list = COLUMNS.map((k) => k.id).filter((k) => (k === c ? !on : columns.list.includes(k)));
  localStorage.setItem("songColumns", JSON.stringify(columns.list));
}

export const columnLabel = (c: Column) => t(`column.${c}` as Key);

/** The extra grid tracks for a row, in pixels or fractions. */
export const columnWidths = (list: Column[]) => list.map((c) => COLUMNS.find((k) => k.id === c)!.width).join(" ");

export function cell(c: Column, tr: Track): string {
  switch (c) {
    case "track":
      return tr.track_no ? (tr.disc_no && tr.disc_no > 1 ? `${tr.disc_no}.${tr.track_no}` : String(tr.track_no)) : "";
    case "year":
      return tr.year ? String(tr.year) : "";
    case "format":
      return tr.codec ?? "";
    case "quality":
      return quality(tr);
    case "bitrate":
      return tr.bitrate ? `${tr.bitrate} kbps` : "";
    case "dr":
      return tr.dr != null ? `DR${Math.round(tr.dr)}` : "";
    case "plays":
      return tr.play_count ? String(tr.play_count) : "";
    case "rating":
      return tr.rating ? "★".repeat(tr.rating) : "";
    case "path":
      return tr.path;
  }
}
