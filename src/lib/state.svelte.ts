import { listen } from "@tauri-apps/api/event";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { api, type CheckSummary, type FolderPlaylist, type Chapter, type ConvertDone, type AudioSettings, type PlayerState, type Playlist, type ScanProgress, type ScanSummary, type Track } from "./api";
import { num, t } from "./i18n.svelte";
import { time } from "./format";
import { covers } from "./covers.svelte";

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
  | { name: "settings" }
  | { name: "genres" }
  | { name: "group"; kind: "genre" | "decade"; key: string }
  | { name: "folders"; dir: string }
  | { name: "folderlist"; dir: string }
  | { name: "smart"; id: string }
  | { name: "now" }
  | { name: "tools" }
  | { name: "stats" }
  | { name: "browse" }
  | { name: "cd" }
  | { name: "mix"; id: string }
  | { name: "plugin"; id: string };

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
  /** Swaps the current page for another, without a new history entry. */
  replace(r: Route) {
    this.stack[this.stack.length - 1] = r;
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
  output_device: null,
  exclusive: false,
  gain_db: null,
  queue_version: 0,
  speed: 1,
  dop: false,
  sleep_ms: null,
  stop_after: false,
  error: null,
  casting: null,
};

class Player {
  s = $state<PlayerState>(emptyState);
  track = $state<Track | null>(null);
  /** Chapters of the song playing (from the file or set in Yorify). */
  chapters = $state<Chapter[]>([]);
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
        const p = this.base + (performance.now() - this.baseAt) * (this.s.speed || 1);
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
      this.chapters = [];
      if (s.track_id == null) this.track = null;
      else {
        const id = s.track_id;
        api.tracks([id]).then((t) => (this.track = t[0] ?? null));
        api.chapters(id).then((c) => {
          if (this.s.track_id === id) this.chapters = c;
        });
      }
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
  /** The volume and play state the player bar shows: Yorify's own, or a plugin's while it plays. */
  get volume() {
    return live.on ? live.volume : this.s.volume;
  }
  get playing() {
    return live.on ? live.playing : this.s.playing;
  }
  // While a plugin (YoRHa FM) is the one playing, the player's buttons control it.
  toggle = () => (live.on ? live.send("toggle") : api.toggle());
  next = () => (live.on ? live.send("next") : api.next());
  prev = () => (live.on ? live.send("prev") : api.prev());
  seek(ms: number) {
    this.position = ms;
    this.base = ms;
    this.baseAt = performance.now();
    api.seek(ms);
  }
  setVolume(v: number) {
    if (live.on) {
      live.volume = v;
      live.send("volume", v);
      return;
    }
    this.s.volume = v;
    api.setVolume(v);
  }
  toggleShuffle = () => api.setShuffle(!this.s.shuffle);
  cycleRepeat = () => api.setRepeat(this.s.repeat === "off" ? "all" : this.s.repeat === "all" ? "one" : "off");
}
export const player = new Player();

/**
 * A plugin that plays sound of its own (YoRHa FM's radio). While `on`, the
 * player bar shows it and its buttons control it; Yorify's own player is
 * paused. `send` is set by lib/plugins.svelte.ts.
 */
class Live {
  on = $state(false);
  plugin = $state("");
  status = $state("");
  title = $state("");
  artist = $state("");
  station = $state("");
  color = $state("");
  glyph = $state("");
  art = $state("");
  volume = $state(0.8);
  playing = $derived(this.status === "playing" || this.status === "loading" || this.status === "retrying");
  send: (command: string, value?: number) => void = () => {};
}
export const live = new Live();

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
  /** Sub-folders of the playlist folders, shown as playlists in the sidebar. */
  folderLists = $state<FolderPlaylist[]>([]);
  playlistFolders = $state<string[]>([]);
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
      this.loadFolderLists();
    });
    // A cover picture in a folder was added, changed or removed.
    await listen("covers-changed", () => {
      covers.epoch++;
      this.loadFolderLists();
    });
    await listen("library-changed", () => {
      this.version++;
      this.loadFolderLists();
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
    await this.loadFolderLists();
  }

  async loadFolderLists() {
    const [lists, settings] = await Promise.all([api.folderPlaylists(), api.appSettings()]);
    this.folderLists = lists;
    this.playlistFolders = settings.playlist_folders;
  }

  /** Shows (or stops showing) the sub-folders of `dir` as playlists. */
  async togglePlaylistFolder(dir: string) {
    const on = !this.playlistFolders.includes(dir);
    await api.setPlaylistFolder(dir, on);
    await this.loadFolderLists();
    toast(t(on ? "folders.shownAsPlaylists" : "folders.hiddenFromPlaylists", { n: this.folderLists.filter((l) => l.parent === dir).length }));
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
  /** Shows a check mark (for choices in a submenu). */
  checked?: boolean;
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
  // Opened from the keyboard: place it at the button instead of the corner.
  const r = e.clientX === 0 && e.clientY === 0 ? (e.currentTarget as HTMLElement | null)?.getBoundingClientRect() : null;
  menu.x = r ? r.left : e.clientX;
  menu.y = r ? r.top : e.clientY;
  menu.open = true;
}

/** The standard right-click menu for one or more tracks. */
export function trackMenu(tracks: Track[], extra: MenuItem[] = []): MenuItem[] {
  const editInfo: MenuItem = { label: t("action.editTags"), action: () => openTagEditor(tracks.map((x) => x.id)) };
  const ids = tracks.map((t) => t.id);
  const current = tracks.every((x) => x.rating === tracks[0].rating) ? tracks[0].rating : -1;
  const rating: MenuItem = {
    label: t("rating.label"),
    submenu: [0, 5, 4, 3, 2, 1].map((n) => ({
      label: n === 0 ? t("rating.none") : `${"★".repeat(n)}${"☆".repeat(5 - n)}  ${n === 1 ? t("rating.one") : t("rating.stars", { n })}`,
      checked: current === n,
      action: () => setRating(tracks, n),
    })),
  };
  const rename: MenuItem = { label: t("action.renameFiles"), action: () => openOrganize(ids) };
  const convert: MenuItem = { label: t("action.convert"), action: () => (modal.convert = ids) };
  // Copy to a USB stick or a phone's folder, as the files are (the converter's "Copy").
  const copyTo: MenuItem = {
    label: t("action.copyTo"),
    action: () => {
      localStorage.setItem("convertFormat", "copy");
      modal.convert = ids;
    },
  };
  const check: MenuItem = { label: t("check.menu"), action: () => checkFiles(ids) };
  const fileItems: MenuItem = {
    label: t("files.menu"),
    submenu: [
      { label: t("files.reveal"), action: () => api.revealTracks(ids).catch((e) => toast(String(e))) },
      { label: t("files.move"), action: () => moveFiles(ids) },
      { label: "", separator: true },
      { label: t("files.delete"), action: () => deleteFiles(ids) },
    ],
  };
  const save: MenuItem = {
    label: t("stats.write"),
    submenu: [
      { label: t("stats.writeAll"), action: () => writeStats(ids, { replaygain: true, rating: true }) },
      { label: t("stats.writeRating"), action: () => writeStats(ids, { replaygain: false, rating: true }) },
      { label: t("stats.writeGain"), action: () => writeStats(ids, { replaygain: true, rating: false }) },
    ],
  };
  const artworkMenu: MenuItem = { label: t("artFiles.menu"), submenu: artworkItems(ids) };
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
        ...library.playlists.filter((p) => !p.smart).map((p) => ({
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
    items.push({ label: t("radio.start"), action: () => import("./mixes.svelte").then((m) => m.startRadio({ song: one.id })) });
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
      rating,
      editInfo,
      save,
      artworkMenu,
      check,
      rename,
      convert,
      copyTo,
      fileItems,
      { label: t("chapters.edit"), action: () => (modal.chapters = one.id) },
      { label: t("action.goToAlbum"), action: () => nav.go({ name: "album", id: one.album_id }) },
      { label: t("action.goToArtist"), action: () => nav.go({ name: "artist", artist: one.artist }) },
      { label: t("share.song"), action: () => (modal.share = { trackId: one.id, lines: [] }) },
    );
  }
  if (!one) items.push({ label: "", separator: true }, rating, editInfo, save, artworkMenu, check, rename, convert, copyTo, fileItems);
  if (extra.length) items.push({ label: "", separator: true }, ...extra);
  return items;
}

/** Windows keeps the playing file open, so move on before moving or deleting it. */
async function letGo(ids: number[]) {
  if (player.track && ids.includes(player.track.id)) {
    await api.next().catch(() => {});
    await new Promise((r) => setTimeout(r, 300));
  }
}

/** Moves song files to another folder; Yorify keeps them, with their plays and playlists. */
export async function moveFiles(ids: number[]) {
  const dest = await openDialog({ directory: true, multiple: false, title: t("files.moveTitle") });
  if (typeof dest !== "string") return;
  try {
    const plan = await api.moveTracksPreview(ids, dest);
    const moving = plan.filter((m) => m.status === "move").length;
    const taken = plan.filter((m) => m.status === "conflict").length;
    const skipped = plan.filter((m) => m.status === "skip").length;
    if (!moving) return toast(taken ? t("files.allTaken") : t("files.nothingToMove"));
    const notes = [taken ? t("files.taken", { n: num(taken) }) : "", skipped ? t("files.skipped", { n: num(skipped) }) : ""].filter(Boolean).join(" ");
    const ok = await confirmAction(
      moving === 1 ? t("files.moveOne") : t("files.moveMany", { n: num(moving) }),
      `${dest}${notes ? `\n\n${notes}` : ""}`,
      t("files.moveButton"),
    );
    if (!ok) return;
    await letGo(plan.filter((m) => m.status === "move").map((m) => m.id));
    const r = await api.moveTracks(ids, dest);
    library.version++;
    toast(r.failed.length ? t("files.movedSome", { n: num(r.moved), f: num(r.failed.length) }) : r.moved === 1 ? t("files.movedOne") : t("files.moved", { n: num(r.moved) }));
  } catch (e) {
    toast(String(e));
  }
}

/** Moves song files to the Recycle Bin or Trash and takes them out of the library. */
export async function deleteFiles(ids: number[]) {
  const ok = await confirmAction(
    ids.length === 1 ? t("files.deleteOne") : t("files.deleteMany", { n: num(ids.length) }),
    t("files.deleteText"),
    t("files.deleteButton"),
  );
  if (!ok) return;
  try {
    await letGo(ids);
    const r = await api.deleteTrackFiles(ids);
    library.version++;
    const parts = [r.deleted === 1 ? t("files.deletedOne") : t("files.deleted", { n: num(r.deleted) })];
    if (r.skipped) parts.push(t("files.deleteSkipped", { n: num(r.skipped) }));
    if (r.failed.length) parts.push(t("files.deleteFailed", { n: num(r.failed.length) }));
    toast(parts.join(" "));
    await library.loadPlaylists();
  } catch (e) {
    toast(String(e));
  }
}

/** Small interface preferences kept in this window's storage. */
export const prefs = $state({ wave: localStorage.getItem("waveSeek") === "1" });
export function setWave(on: boolean) {
  prefs.wave = on;
  localStorage.setItem("waveSeek", on ? "1" : "0");
}

/** Checking files for damage and measuring dynamic range (runs in the background). */
export const fileCheck = $state<{ progress: { done: number; total: number } | null; last: CheckSummary | null }>({
  progress: null,
  last: null,
});
listen<{ done: number; total: number }>("check-progress", (e) => (fileCheck.progress = e.payload));
listen<CheckSummary>("check-done", (e) => {
  fileCheck.progress = null;
  fileCheck.last = e.payload;
  const n = e.payload.problems.length;
  const text = n ? t("check.doneProblems", { n: e.payload.checked, p: n }) : t("check.done", { n: e.payload.checked });
  toast(e.payload.hdcd ? `${text} ${t("check.hdcd", { n: e.payload.hdcd })}` : text);
});

export async function checkFiles(ids: number[] | null) {
  try {
    fileCheck.progress = { done: 0, total: ids?.length ?? 0 };
    await api.checkFiles(ids);
  } catch (e) {
    fileCheck.progress = null;
    toast(String(e));
  }
}

/** Writes ReplayGain, ratings and play counts from the library into the files. */
export async function writeStats(ids: number[], what: { replaygain: boolean; rating: boolean }) {
  toast(t("stats.writing", { n: ids.length }));
  const r = await api.writeStats(ids, what);
  toast(r.failed.length ? t("stats.writtenSome", { n: r.saved, f: r.failed.length }) : t("stats.written", { n: r.saved }));
  if (r.failed.length) console.warn("couldn't write", r.failed);
}

/** Artwork for many songs at once: into the files, out of them, or into their folders. */
export function artworkItems(songs: number[] | (() => Promise<number[]>), n = Array.isArray(songs) ? songs.length : 0): MenuItem[] {
  const run = async (action: "embed" | "remove" | "save") => {
    if (action === "remove" && !(await confirmAction(t("artFiles.removeTitle"), t("artFiles.removeText", { n }), t("artFiles.remove")))) return;
    const ids = Array.isArray(songs) ? songs : await songs();
    if (!ids.length) return;
    toast(t("artFiles.working", { n: ids.length }));
    const r = await api.artworkInFiles(ids, action);
    const key = action === "save" ? "artFiles.saved" : "artFiles.done";
    toast(r.failed.length ? t("artFiles.some", { n: r.saved, f: r.failed.length }) : t(key, { n: r.saved }));
    if (r.failed.length) console.warn("artwork", r.failed);
  };
  return [
    { label: t("artFiles.embed"), action: () => run("embed") },
    { label: t("artFiles.save"), action: () => run("save") },
    { label: t("artFiles.remove"), action: () => run("remove") },
  ];
}

/** Changes one audio setting (speed, balance…) and keeps the rest. */
export async function patchAudio(patch: Partial<AudioSettings>) {
  const a = await api.audio();
  await api.setAudio({ ...a, ...patch });
}

export const SPEEDS = [0.5, 0.75, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2];
export const SLEEP_MINUTES = [15, 30, 45, 60, 90, 120];

/** The playback menu: sleep timer, stop after this song, speed. */
export function playbackMenu(): MenuItem[] {
  const s = player.s;
  return [
    {
      label: t("sleep.label"),
      submenu: [
        { label: t("sleep.off"), checked: !s.sleep_ms && !s.stop_after, action: () => (api.setSleep(null), api.setStopAfter(false)) },
        { label: "", separator: true },
        ...SLEEP_MINUTES.map((m) => ({
          label: t("sleep.minutes", { n: m }),
          action: () => api.setSleep(m * 60).then(() => toast(t("sleep.set", { n: m }))),
        })),
        { label: "", separator: true },
        { label: t("sleep.endOfSong"), checked: s.stop_after, action: () => api.setStopAfter(!s.stop_after) },
      ],
    },
    {
      label: t("speed.label"),
      submenu: SPEEDS.map((v) => ({
        label: v === 1 ? t("speed.normal") : `${num(v)}×`,
        checked: Math.abs(s.speed - v) < 0.001,
        action: () => patchAudio({ speed: v }),
      })),
    },
    ...(player.chapters.length
      ? [
          {
            label: t("chapters.title"),
            submenu: player.chapters.map((c, i) => ({
              label: `${time(c.start_ms)}  ${c.title}`,
              checked: player.position >= c.start_ms && (i === player.chapters.length - 1 || player.position < player.chapters[i + 1].start_ms),
              action: () => player.seek(c.start_ms),
            })),
          },
        ]
      : []),
    { label: "", separator: true },
    ...(player.track ? [{ label: t("bookmark.add"), action: addBookmark }] : []),
    { label: t("bookmark.all"), action: () => (modal.bookmarks = true) },
    { label: t("schedule.title") + "…", action: () => (modal.schedule = true) },
    { label: "", separator: true },
    { label: t("player.mini"), action: () => api.toggleMini() },
  ];
}

export async function setRating(tracks: Track[], rating: number) {
  for (const x of tracks) x.rating = rating;
  if (player.track && tracks.some((x) => x.id === player.track!.id)) player.track.rating = rating;
  await api.setRating(
    tracks.map((x) => x.id),
    rating,
  );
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

// ---------------- modals: tag editor, artwork ----------------

export const modal = $state<{
  tags: number[] | null;
  artwork: { albumId: number; title: string } | null;
  organize: number[] | null;
  lyrics: number | null;
  convert: number[] | null;
  /** Smart playlist editor: a playlist id, or 0 for a new one. */
  smart: number | null;
  bookmarks: boolean;
  chapters: number | null;
  schedule: boolean;
  /** The full-screen visualizer. */
  visualizer: boolean;
  /** The year in music, as story pages (the year). */
  wrapped: number | null;
  /** Quick search (Ctrl+K / ⌘K). */
  palette: boolean;
  /** A share card for the playing song, optionally with lyric lines. */
  share: { trackId: number; lines: string[] } | null;
  /** Release notes shown once after an update. */
  whatsNew: string | null;
  /** First-run setup. */
  onboarding: boolean;
  /** A listening recap card for the last week or year. */
  recap: "week" | "year" | null;
}>({
  tags: null,
  artwork: null,
  organize: null,
  lyrics: null,
  convert: null,
  smart: null,
  bookmarks: false,
  chapters: null,
  schedule: false,
  visualizer: false,
  wrapped: null,
  palette: false,
  share: null,
  whatsNew: null,
  onboarding: false,
  recap: null,
});

/** Plays one song from a position (a bookmark). */
export async function playAt(id: number, ms: number) {
  await api.play([id], 0, false);
  for (let i = 0; i < 40 && player.s.track_id !== id; i++) await new Promise((r) => setTimeout(r, 50));
  player.seek(ms);
}

export async function addBookmark() {
  const tr = player.track;
  if (!tr) return;
  const ms = Math.round(player.position);
  await api.addBookmark(tr.id, ms);
  toast(t("bookmark.added"));
}

/** A conversion running in the background, or the result of the last one. */
export const conversion = $state<{ running: boolean; done: number; total: number; result: ConvertDone | null }>({
  running: false,
  done: 0,
  total: 0,
  result: null,
});

let convertListening = false;
export async function startConvert(ids: number[], format: Parameters<typeof api.convert>[1], dest: string, pattern: string, options: Parameters<typeof api.convert>[4]) {
  if (!convertListening) {
    convertListening = true;
    await listen<{ done: number; total: number }>("convert-progress", (e) => {
      conversion.done = e.payload.done;
      conversion.total = e.payload.total;
    });
    await listen<{ Ok?: ConvertDone; Err?: string }>("convert-done", (e) => {
      conversion.running = false;
      const r = e.payload.Ok;
      if (!r) return toast(e.payload.Err ?? "");
      conversion.result = r;
      if (r.failed.length) toast(t("convert.failed", { n: r.failed.length, why: r.failed[0][1] }));
    });
  }
  conversion.result = null;
  conversion.done = 0;
  conversion.total = options.merge && ids.length > 1 ? 1 : ids.length;
  conversion.running = true;
  try {
    await api.convert(ids, format, dest, pattern, options);
  } catch (e) {
    conversion.running = false;
    toast(String(e));
  }
}

/** Bumped when lyrics are saved, so the lyrics view reloads them. */
export const lyricsState = $state({ version: 0 });
export function lyricsChanged() {
  lyricsState.version++;
}
export function openOrganize(ids: number[]) {
  modal.organize = ids;
}
export function openTagEditor(ids: number[]) {
  modal.tags = ids;
}
export function openArtwork(albumId: number, title: string) {
  modal.artwork = { albumId, title };
}

// ---------------- drag and drop (pointer based) ----------------
// HTML5 drag and drop is off in Tauri windows that accept files from the system,
// so songs are dragged with pointer events: targets carry `data-drop="kind:value"`.

export interface DragPayload {
  ids: number[];
  label: string;
  /** Where the drag started, for reordering: "queue" or "playlist:<id>", and the index. */
  from?: { list: string; index: number };
}

export const drag = $state<{ active: boolean; x: number; y: number; label: string; over: string | null }>({
  active: false,
  x: 0,
  y: 0,
  label: "",
  over: null,
});

type DropHandler = (target: string, payload: DragPayload) => void;
const dropHandlers: DropHandler[] = [];
export function onDrop(h: DropHandler) {
  dropHandlers.push(h);
  return () => dropHandlers.splice(dropHandlers.indexOf(h), 1);
}

export function startDrag(e: PointerEvent, payload: DragPayload) {
  if (e.button !== 0) return;
  const x0 = e.clientX,
    y0 = e.clientY;
  const move = (ev: PointerEvent) => {
    if (!drag.active && Math.hypot(ev.clientX - x0, ev.clientY - y0) < 6) return;
    drag.active = true;
    drag.label = payload.label;
    drag.x = ev.clientX;
    drag.y = ev.clientY;
    const el = document.elementFromPoint(ev.clientX, ev.clientY)?.closest<HTMLElement>("[data-drop]");
    drag.over = el?.dataset.drop ?? null;
  };
  const up = () => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", up);
    if (drag.active && drag.over) {
      const target = drag.over;
      dropHandlers.forEach((h) => h(target, payload));
    }
    drag.active = false;
    drag.over = null;
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", up);
}

// Songs dropped on a playlist in the sidebar.
onDrop(async (target, p) => {
  if (!target.startsWith("playlist:")) return;
  const id = Number(target.slice(9));
  const pl = library.playlists.find((x) => x.id === id);
  if (p.from?.list === `playlist:${id}` || pl?.smart) return;
  await api.addToPlaylist(id, p.ids);
  await library.loadPlaylists();
  library.version++;
  if (pl) toast(t("toast.addedTo", { name: pl.name }));
});

// ---------------- updates ----------------

export type UpdateState =
  | { kind: "idle" }
  | { kind: "checking" }
  | { kind: "none" }
  | { kind: "available"; version: string; install: (() => Promise<void>) | null }
  | { kind: "installing" }
  /** Downloaded in the background: installs when Yorify quits, or with "Restart now". */
  | { kind: "ready"; version: string }
  | { kind: "error" };

export const updates = $state<{ s: UpdateState }>({ s: { kind: "idle" } });
export const RELEASES_URL = "https://github.com/da3m0nz/Yorify/releases/latest";

const newer = (a: string, b: string) => {
  const pa = a.replace(/^v/, "").split(".").map(Number);
  const pb = b.replace(/^v/, "").split(".").map(Number);
  for (let i = 0; i < 3; i++) if ((pa[i] || 0) !== (pb[i] || 0)) return (pa[i] || 0) > (pb[i] || 0);
  return false;
};

/** Follows the background updater, which downloads new versions by itself. */
export async function followUpdates() {
  await listen<string>("update-ready", (e) => (updates.s = { kind: "ready", version: e.payload }));
  const v = await api.updateReady();
  if (v) updates.s = { kind: "ready", version: v };
}

/** Installs the downloaded version now and starts it again. */
export async function restartToUpdate() {
  if (updates.s.kind !== "ready") return;
  const version = updates.s.version;
  updates.s = { kind: "installing" };
  try {
    await api.installUpdateNow();
  } catch {
    updates.s = { kind: "ready", version };
    toast(t("update.error"));
  }
}

/** Signed builds update themselves; otherwise Yorify links to the release page. */
export async function checkForUpdate(quiet = false) {
  // Already downloaded by the background updater.
  if (updates.s.kind === "ready" || updates.s.kind === "installing") return;
  if (!quiet) updates.s = { kind: "checking" };
  try {
    const { check } = await import("@tauri-apps/plugin-updater");
    const update = await check();
    if ((updates.s as UpdateState).kind === "ready") return; // the background updater finished meanwhile
    if (update) {
      updates.s = {
        kind: "available",
        version: update.version,
        install: async () => {
          updates.s = { kind: "installing" };
          try {
            await update.downloadAndInstall();
            const { relaunch } = await import("@tauri-apps/plugin-process");
            await relaunch();
          } catch {
            updates.s = { kind: "error" };
          }
        },
      };
      return;
    }
    updates.s = { kind: "none" };
    return;
  } catch {
    // No signed update package (or no release yet): ask GitHub directly.
  }
  try {
    const { getVersion } = await import("@tauri-apps/api/app");
    const [r, mine] = await Promise.all([
      fetch("https://api.github.com/repos/da3m0nz/Yorify/releases/latest").then((x) => x.json()),
      getVersion(),
    ]);
    if (r?.tag_name && newer(r.tag_name, mine)) updates.s = { kind: "available", version: r.tag_name.replace(/^v/, ""), install: null };
    else updates.s = { kind: "none" };
  } catch {
    updates.s = quiet ? { kind: "idle" } : { kind: "error" };
  }
}
