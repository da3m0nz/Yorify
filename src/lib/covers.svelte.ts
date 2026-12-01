import { convertFileSrc } from "@tauri-apps/api/core";

// Raised when artwork changes, so the webview loads the new picture instead of its cached copy.
export const covers = $state({ epoch: 0 });

export const coverUrl = (albumId: number) =>
  convertFileSrc(String(albumId), "cover") + (covers.epoch ? `?v=${covers.epoch}` : "");
