import { listen } from "@tauri-apps/api/event";
import { api, type PlayerState, type Playlist, type ScanProgress, type ScanSummary, type Track } from "./api";
import { t } from "./i18n.svelte";

// ---------------- navigation ----------------

export type Route =
  | { name: "home" }
  | { name: "albums" }
  | { name: "album"; id: number }
  | { name: "artists" }
  | { name: "artist"; artist: string }
  | { name: "songs" }
  | { name: "search"; q: string }
  | { name: "playlist"; id: number }
  | { name: "favorites" }
  | { name: "settings" };

class Nav {
  stack = $state<Route[]>([{ name: "home" }]);
  forwardStack = $state<Route[]>([]);
  current = $derived(this.stack[this.stack.length - 1]);

  go(r: Route) {
    const cur = this.current;
    if (JSON.stringify(cur) === JSON.stringify(r)) return;
    // Typing in search replaces the search entry instead of stacking every keystroke.
    if (cur.name === "search" && r.name === "search") this.stack[this.stack.length - 1] = r;
    else this.stack.push(r);
    this.forwardStack = [];
  }
  back() {
    if (this.stack.length > 1) this.forwardStack.push(this.stack.pop()!);
  }
  forward() {
    const r = this.forwardStack.pop();
    if (r) this.stack.push(r);
  }
  get canBack() {
    return this.stack.length > 1;
  }
}
export const nav = new Nav();

// ---------------- player ----------------

const emptyState: PlayerState = {
  track_id: null,
  playing: false,
  position_ms: 0,
  duration_ms: 0,
  index: 0,
  queue_len: 0,
  shuffle: false,
  repeat: "off",
  volume: 0.8,
  output_rate: null,
  queue_version: 0,
  error: null,
};

class Player {
  s = $state<PlayerState>(emptyState);
  track = $state<Track | null>(null);
  queue = $state<Track[]>([]);
  /** Smoothly interpolated position for the progress bar. */
  position = $state(0);
  scrubbing = $state(false);
  private base = 0;
  private baseAt = 0;
  private loadedVersion = -1;

  async init() {
    this.apply(await api.playerState());
    await listen<PlayerState>("player", (e) => this.apply(e.payload));
    const tick = () => {
      if (this.s.playing && !this.scrubbing) {
        const p = this.base + (performance.now() - this.baseAt);
        this.position = Math.min(p, this.s.duration_ms || p);
      }
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  }

  private apply(s: PlayerState) {
    const trackChanged = s.track_id !== this.s.track_id;
    this.s = s;
    this.base = s.position_ms;
    this.baseAt = performance.now();
    if (!this.scrubbing) this.position = s.position_ms;
    if (trackChanged) {
      if (s.track_id == null) this.track = null;
      else api.tracks([s.track_id]).then((t) => (this.track = t[0] ?? null));
    }
    if (s.queue_version !== this.loadedVersion && panel.open === "queue") this.loadQueue();
  }

  async loadQueue() {
    this.loadedVersion = this.s.queue_version;
    this.queue = await api.queue();
  }

  playTracks(tracks: Track[], start = 0, shuffle = false) {
    if (tracks.length) api.play(tracks.map((t) => t.id), start, shuffle);
  }
  playIds(ids: number[], start = 0, shuffle = false) {
    if (ids.length) api.play(ids, start, shuffle);
  }
  toggle = () => api.toggle();
  next = () => api.next();
  prev = () => api.prev();
  seek(ms: number) {
    this.position = ms;
    this.base = ms;
    this.baseAt = performance.now();
    api.seek(ms);
  }
  setVolume(v: number) {
    this.s.volume = v;
    api.setVolume(v);
  }
  toggleShuffle = () => api.setShuffle(!this.s.shuffle);
  cycleRepeat = () => api.setRepeat(this.s.repeat === "off" ? "all" : this.s.repeat === "all" ? "one" : "off");
}
export const player = new Player();

/** The side panel next to the page: queue, lyrics or equalizer. */
export type PanelName = "queue" | "lyrics" | "eq";
export const panel = $state<{ open: PanelName | null }>({ open: null });
export function togglePanel(name: PanelName) {
  panel.open = panel.open === name ? null : name;
  if (panel.open === "queue") player.loadQueue();
}

// ---------------- library ----------------

class Library {
  playlists = $state<Playlist[]>([]);
  scan = $state<ScanProgress | null>(null);
  lastScan = $state<ScanSummary | null>(null);
  /** Bumped when the library content changes so views refetch. */
  version = $state(0);
  hasFolders = $state<boolean | null>(null);

  async init() {
    let lastRefresh = 0;
    await listen<ScanProgress>("scan-progress", (e) => {
      this.scan = e.payload;
      // Show new albums as soon as they are grouped, then let artwork fill in
      // progressively (views refetch at most every 1.5 s; queries take ~2 ms).
      const now = performance.now();
      if (e.payload.phase === "covers" && (e.payload.done === 0 || now - lastRefresh > 1500)) {
        lastRefresh = now;
        this.version++;
      }
    });
    await listen<ScanSummary>("scan-done", (e) => {
      this.scan = null;
      this.lastScan = e.payload;
      this.version++;
    });
    await listen<string>("scan-error", (e) => {
      this.scan = null;
      toast(t("scan.failed", { error: e.payload }));
    });
    this.hasFolders = (await api.folders()).length > 0;
    await this.loadPlaylists();
    if (await api.isScanning()) this.scan = { phase: "discover", done: 0, total: 0 };
    else if (this.hasFolders) api.scan(); // pick up changes made while the app was closed
  }

  async loadPlaylists() {
    this.playlists = await api.playlists();
  }
}
export const library = new Library();

// ---------------- toasts & menus ----------------

export const toasts = $state<{ list: { id: number; text: string }[] }>({ list: [] });
let toastId = 0;
export function toast(text: string) {
  const id = ++toastId;
  toasts.list.push({ id, text });
  setTimeout(() => (toasts.list = toasts.list.filter((t) => t.id !== id)), 2600);
}

export interface MenuItem {
  label: string;
  action?: () => void;
  submenu?: MenuItem[];
  danger?: boolean;
  separator?: boolean;
}
export const menu = $state<{ open: boolean; x: number; y: number; items: MenuItem[] }>({
  open: false,
  x: 0,
  y: 0,
  items: [],
});
export function openMenu(e: MouseEvent, items: MenuItem[]) {
  e.preventDefault();
  e.stopPropagation();
  menu.items = items;
  menu.x = e.clientX;
  menu.y = e.clientY;
  menu.open = true;
}

/** The standard right-click menu for one or more tracks. */
export function trackMenu(tracks: Track[], extra: MenuItem[] = []): MenuItem[] {
  const ids = tracks.map((t) => t.id);
  const one = tracks.length === 1 ? tracks[0] : null;
  const items: MenuItem[] = [
    { label: t("action.playNext"), action: () => api.enqueue(ids, true).then(() => toast(t("toast.playingNext"))) },
    { label: t("action.addToQueue"), action: () => api.enqueue(ids, false).then(() => toast(t("toast.addedToQueue"))) },
    {
      label: t("action.addToPlaylist"),
      submenu: [
        {
          label: t("action.newPlaylist"),
          action: async () => {
            const name = await ask(t("nav.newPlaylist"), one ? one.title : t("playlist.defaultName"), t("action.create"));
            if (!name) return;
            await api.createPlaylist(name, ids);
            await library.loadPlaylists();
            toast(t("toast.created", { name }));
          },
        },
        ...(library.playlists.length ? [{ label: "", separator: true }] : []),
        ...library.playlists.map((p) => ({
          label: p.name,
          action: async () => {
            await api.addToPlaylist(p.id, ids);
            await library.loadPlaylists();
            toast(t("toast.addedTo", { name: p.name }));
          },
        })),
      ],
    },
  ];
  if (one) {
    items.push(
      { label: "", separator: true },
      {
        label: one.favorite ? t("action.removeFavorite") : t("action.addFavorite"),
        action: async () => {
          await api.setFavorite(one.id, !one.favorite);
          one.favorite = !one.favorite;
          if (player.track?.id === one.id) player.track.favorite = one.favorite;
        },
      },
      { label: t("action.goToAlbum"), action: () => nav.go({ name: "album", id: one.album_id }) },
      { label: t("action.goToArtist"), action: () => nav.go({ name: "artist", artist: one.artist }) },
    );
  }
  if (extra.length) items.push({ label: "", separator: true }, ...extra);
  return items;
}

export async function toggleFavorite(t: Track) {
  t.favorite = !t.favorite;
  if (player.track?.id === t.id) player.track.favorite = t.favorite;
  await api.setFavorite(t.id, t.favorite);
}

// ---------------- dialogs ----------------
// In-app replacements for window.prompt/confirm, which WKWebView (macOS) does not support.

export const dialog = $state<{
  open: boolean;
  title: string;
  message: string;
  value: string | null; // null = confirm dialog, string = text input
  okLabel: string;
  danger: boolean;
  resolve: (v: string | null) => void;
}>({ open: false, title: "", message: "", value: null, okLabel: "", danger: false, resolve: () => {} });

export function ask(title: string, initial = "", okLabel = t("action.save")): Promise<string | null> {
  return new Promise((resolve) => {
    Object.assign(dialog, { open: true, title, message: "", value: initial, okLabel, danger: false, resolve });
  });
}

export function confirmAction(title: string, message: string, okLabel = t("action.delete")): Promise<boolean> {
  return new Promise((resolve) => {
    Object.assign(dialog, {
      open: true,
      title,
      message,
      value: null,
      okLabel,
      danger: true,
      resolve: (v: string | null) => resolve(v !== null),
    });
  });
}
