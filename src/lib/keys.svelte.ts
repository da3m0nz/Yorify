import { api } from "./api";
import { t, type Key } from "./i18n.svelte";
import { modal, nav, player, toggleFavorite } from "./state.svelte";

/** Things a key can do. `app`: inside the window; `global`: system-wide. */
export const ACTIONS: { id: string; app: boolean; global: boolean }[] = [
  { id: "playPause", app: true, global: true },
  { id: "next", app: true, global: true },
  { id: "prev", app: true, global: true },
  { id: "seekForward", app: true, global: true },
  { id: "seekBack", app: true, global: true },
  { id: "volumeUp", app: true, global: true },
  { id: "volumeDown", app: true, global: true },
  { id: "mute", app: true, global: true },
  { id: "favorite", app: true, global: true },
  { id: "shuffle", app: true, global: true },
  { id: "repeat", app: true, global: true },
  { id: "mini", app: true, global: true },
  { id: "showApp", app: false, global: true },
  { id: "search", app: true, global: false },
  { id: "palette", app: true, global: false },
  { id: "nowPlaying", app: true, global: false },
  { id: "visualizer", app: true, global: false },
];

export const actionLabel = (id: string) => t(`keys.${id}` as Key);

/** Set while Settings waits for a new key, so the key doesn't also run its action. */
export const keyState = $state<{ recording: boolean; app: Record<string, string> }>({ recording: false, app: {} });

export async function loadKeys() {
  keyState.app = (await api.appSettings()).app_keys;
}

/** The in-window action for a key press, if any. */
export function appAction(e: KeyboardEvent): string | null {
  const combo = comboOf(e);
  if (!combo) return null;
  return Object.entries(keyState.app).find(([, k]) => k === combo)?.[0] ?? null;
}

const MODIFIER_CODES = ["ControlLeft", "ControlRight", "AltLeft", "AltRight", "ShiftLeft", "ShiftRight", "MetaLeft", "MetaRight"];

/** "Ctrl+Alt+KeyP" from a key press (key names as in KeyboardEvent.code); null for a lone modifier. */
export function comboOf(e: KeyboardEvent): string | null {
  if (MODIFIER_CODES.includes(e.code) || !e.code) return null;
  const parts = [];
  if (e.ctrlKey) parts.push("Ctrl");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  if (e.metaKey) parts.push("Super");
  parts.push(e.code);
  return parts.join("+");
}

const mac = navigator.userAgent.includes("Mac");
const NAMES: Record<string, string> = {
  ArrowRight: "→",
  ArrowLeft: "←",
  ArrowUp: "↑",
  ArrowDown: "↓",
  Space: "Space",
  Enter: "Return",
  Escape: "Esc",
  Comma: ",",
  Period: ".",
  Slash: "/",
  Semicolon: ";",
  Quote: "'",
  BracketLeft: "[",
  BracketRight: "]",
  Minus: "-",
  Equal: "=",
  Backquote: "`",
  Backslash: "\\",
};

/** The keys of a combination as people read them: ["⌃", "⌥", "P"] or ["Ctrl", "Alt", "P"]. */
export function keyCaps(combo: string): string[] {
  if (!combo) return [];
  return combo.split("+").map((k) => {
    if (k === "Ctrl") return mac ? "⌃" : "Ctrl";
    if (k === "Alt") return mac ? "⌥" : "Alt";
    if (k === "Shift") return mac ? "⇧" : "Shift";
    if (k === "Super") return mac ? "⌘" : "Win";
    if (k.startsWith("Key")) return k.slice(3);
    if (k.startsWith("Digit")) return k.slice(5);
    if (k.startsWith("Numpad")) return "Num " + k.slice(6);
    return NAMES[k] ?? k;
  });
}

let lastVolume = 0.8;

export function runAction(id: string) {
  const s = player.s;
  switch (id) {
    case "playPause":
      return player.toggle();
    case "next":
      return player.next();
    case "prev":
      return player.prev();
    case "seekForward":
      return player.seek(Math.min(s.duration_ms, player.position + 10000));
    case "seekBack":
      return player.seek(Math.max(0, player.position - 10000));
    case "volumeUp":
      return player.setVolume(Math.min(1, s.volume + 0.05));
    case "volumeDown":
      return player.setVolume(Math.max(0, s.volume - 0.05));
    case "mute":
      if (s.volume > 0) {
        lastVolume = s.volume;
        return player.setVolume(0);
      }
      return player.setVolume(lastVolume || 0.8);
    case "favorite":
      return player.track && toggleFavorite(player.track);
    case "shuffle":
      return player.toggleShuffle();
    case "repeat":
      return player.cycleRepeat();
    case "mini":
      return api.toggleMini();
    case "showApp":
      return api.showMain();
    case "nowPlaying":
      return nav.go({ name: "now" });
    case "palette":
      return void (modal.palette = !modal.palette);
    case "visualizer":
      return void (modal.visualizer = !modal.visualizer);
  }
}
