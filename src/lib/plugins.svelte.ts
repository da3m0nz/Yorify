// Plugins: other YoRHa Software apps inside Yorify (see src-tauri/src/plugins.rs).
//
// A plugin runs in a frame of its own origin (plugin://localhost/<id>/…) and
// talks to Yorify only with window messages, checked by sender:
//   plugin → Yorify: ready, state (what's playing), call (fetch, icy)
//   Yorify → plugin: theme, command (toggle, play, pause, next, prev, volume), reply
// The frame stays loaded once opened, so its sound keeps playing on other pages.

import { listen } from "@tauri-apps/api/event";
import { api, type PluginInfo } from "./api";
import { live, nav, player } from "./state.svelte";
import { theme } from "./theme.svelte";

const SIDEBAR_KEY = "yorify.pluginSidebar";

function readHidden(): string[] {
  try {
    const v = JSON.parse(localStorage.getItem(SIDEBAR_KEY) ?? "[]");
    return Array.isArray(v) ? v : [];
  } catch {
    return [];
  }
}

export const plugins = $state<{
  list: PluginInfo[];
  /** Plugins whose frame has been opened (and stays loaded). */
  opened: string[];
  /** Plugins left out of the sidebar. */
  hidden: string[];
}>({ list: [], opened: [], hidden: readHidden() });

export const installed = () => plugins.list.filter((p) => p.installed);
export const inSidebar = () => installed().filter((p) => !plugins.hidden.includes(p.id));

export function setInSidebar(id: string, show: boolean) {
  plugins.hidden = show ? plugins.hidden.filter((x) => x !== id) : [...plugins.hidden.filter((x) => x !== id), id];
  localStorage.setItem(SIDEBAR_KEY, JSON.stringify(plugins.hidden));
}

export async function loadPlugins() {
  plugins.list = await api.pluginsList().catch(() => []);
}

/** Where a plugin's page is served (Windows uses http://<scheme>.localhost). */
export function pluginUrl(p: PluginInfo) {
  const base = navigator.userAgent.includes("Windows") ? "http://plugin.localhost" : "plugin://localhost";
  // A new version gets a new address, so the frame never shows old files.
  return `${base}/${p.id}/${p.entry ?? "index.html"}?v=${encodeURIComponent(p.installed ?? "")}`;
}

export function openPlugin(id: string) {
  if (!plugins.opened.includes(id)) plugins.opened = [...plugins.opened, id];
  nav.go({ name: "plugin", id });
}

/** Unloads a plugin's frame (before an update or removal). */
export function closePlugin(id: string) {
  frames.delete(id);
  plugins.opened = plugins.opened.filter((x) => x !== id);
  if (live.plugin === id) stopLive();
  if (nav.current.name === "plugin" && nav.current.id === id) nav.replace({ name: "home" });
}

const frames = new Map<string, HTMLIFrameElement>();
const ORIGIN_SOURCE: Record<string, string> = { "yorha-fm": "yorha-fm" };

function post(id: string, type: string, data: Record<string, unknown> = {}) {
  frames.get(id)?.contentWindow?.postMessage({ ...data, source: "yorify", type }, "*");
}

/** Svelte action for a plugin's frame. */
export function pluginFrame(el: HTMLIFrameElement, id: string) {
  frames.set(id, el);
  return {
    destroy() {
      if (frames.get(id) === el) frames.delete(id);
    },
  };
}

function stopLive() {
  if (!live.on) return;
  live.on = false;
  live.plugin = "";
  api.pluginLive(null).catch(() => {});
}

function sendTheme(id: string) {
  post(id, "theme", { dark: theme.dark });
}

function onState(id: string, m: Record<string, any>) {
  const st = m.station as { name: string; network: string; color: string; glyph: string } | null;
  const playing = m.status === "playing" || m.status === "loading" || m.status === "retrying";
  if (!st) {
    if (live.plugin === id) stopLive();
    return;
  }
  // The plugin started playing: it becomes the player, and Yorify's song pauses.
  if (playing && (!live.on || live.plugin !== id)) {
    if (player.s.playing) api.toggle();
    live.on = true;
    live.plugin = id;
  }
  if (live.plugin !== id) return;
  live.status = String(m.status ?? "");
  live.title = String(m.title || st.name);
  live.artist = m.title ? String(m.artist || st.name) : st.network;
  live.station = st.name;
  live.color = st.color;
  live.glyph = st.glyph;
  live.art = String(m.art ?? "");
  if (typeof m.volume === "number") live.volume = m.volume;
  const name = plugins.list.find((p) => p.id === id)?.name ?? id;
  api
    .pluginLive({
      title: live.title,
      artist: live.artist,
      album: `${st.name} · ${name}`,
      art: /^https?:\/\//.test(live.art) ? live.art : null,
      playing,
    })
    .catch(() => {});
}

async function onCall(id: string, m: Record<string, any>) {
  const reply = (ok: boolean, result?: unknown, error?: string) => post(id, "reply", { id: m.id, ok, result, error });
  try {
    const p = (m.params ?? {}) as { url?: string; headers?: Record<string, string> };
    if (typeof p.url !== "string") throw new Error("no address");
    if (m.method === "fetch") reply(true, await api.pluginFetch(p.url, p.headers ?? {}));
    else if (m.method === "icy") reply(true, await api.pluginIcy(p.url));
    else throw new Error("unknown request");
  } catch (e) {
    reply(false, undefined, String(e));
  }
}

let started = false;
export function startPlugins() {
  if (started) return;
  started = true;
  loadPlugins();
  live.send = (command, value) => {
    if (live.plugin) post(live.plugin, "command", { command, value });
  };
  window.addEventListener("message", (e) => {
    const m = e.data as Record<string, any>;
    if (!m || typeof m !== "object" || typeof m.type !== "string") return;
    // Only messages from a plugin's own frame count.
    const id = [...frames].find(([, f]) => f.contentWindow === e.source)?.[0];
    if (!id || m.source !== ORIGIN_SOURCE[id]) return;
    if (m.type === "ready") sendTheme(id);
    else if (m.type === "state") onState(id, m);
    else if (m.type === "call") onCall(id, m);
  });
  // Media keys while the plugin plays (media.rs sends them here).
  listen<string>("plugin-media", (e) => live.on && live.send(e.payload));
  $effect.root(() => {
    // Light or dark follows Yorify.
    $effect(() => {
      const dark = theme.dark;
      for (const id of frames.keys()) post(id, "theme", { dark });
    });
    // Yorify started a song (not playing → playing): the plugin pauses and Yorify's player is back.
    let was = player.s.playing;
    $effect(() => {
      const now = player.s.playing;
      if (now && !was && live.on) {
        if (live.playing) live.send("pause");
        stopLive();
      }
      was = now;
    });
  });
}
