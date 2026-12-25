import { invoke } from "@tauri-apps/api/core";

export interface Track {
  id: number;
  path: string;
  title: string;
  artist: string;
  album: string;
  album_id: number;
  year: number | null;
  track_no: number | null;
  disc_no: number | null;
  duration_ms: number;
  sample_rate: number | null;
  bit_depth: number | null;
  codec: string | null;
  play_count: number;
  favorite: boolean;
  has_cover: boolean;
  /** 0 (not rated) to 5 stars. */
  rating: number;
  bitrate: number | null;
  /** Dynamic range, once the song has been checked. */
  dr: number | null;
}

export interface FileProblem {
  id: number;
  path: string;
  kind: "unreadable" | "damaged" | "short";
  detail: string;
}
export interface CheckSummary {
  checked: number;
  /** Songs found to be HDCD-encoded. */
  hdcd: number;
  problems: FileProblem[];
  cancelled: boolean;
}

export interface Album {
  id: number;
  title: string;
  artist: string;
  year: number | null;
  genre: string | null;
  track_count: number;
  duration_ms: number;
  has_cover: boolean;
  color: string | null;
  best_format: string | null;
}

export interface Artist {
  name: string;
  album_count: number;
  track_count: number;
  cover_album_id: number | null;
}

export interface Playlist {
  id: number;
  name: string;
  track_count: number;
  duration_ms: number;
  smart: boolean;
}

export interface Rule {
  field: string;
  op: string;
  value: string;
}
export interface Rules {
  all: boolean;
  rules: Rule[];
  order: string;
  limit: number;
}
export interface Bookmark {
  id: number;
  track_id: number;
  position_ms: number;
  note: string;
  created_at: number;
  title: string;
  artist: string;
  album_id: number;
  has_cover: boolean;
}

export interface Stats {
  tracks: number;
  albums: number;
  artists: number;
  duration_ms: number;
  size_bytes: number;
}

export type Repeat = "off" | "all" | "one";

export interface PlayerState {
  track_id: number | null;
  playing: boolean;
  position_ms: number;
  duration_ms: number;
  index: number;
  queue_len: number;
  shuffle: boolean;
  repeat: Repeat;
  volume: number;
  output_rate: number | null;
  output_device: string | null;
  exclusive: boolean;
  gain_db: number | null;
  queue_version: number;
  error: string | null;
  /** The device Yorify is casting to, if any. */
  casting: string | null;
  speed: number;
  dop: boolean;
  sleep_ms: number | null;
  stop_after: boolean;
}

/** A Chromecast or other Google Cast device on the network. */
export interface CastDevice {
  name: string;
  host: string;
  port: number;
  model: string;
}

export interface ScanProgress {
  phase: "discover" | "read" | "albums" | "covers" | "done";
  done: number;
  total: number;
}

export interface ScanSummary {
  found: number;
  updated: number;
  removed: number;
  errors: number;
  millis: number;
}

export interface LyricLine {
  time_ms: number | null;
  text: string;
}
export interface Lyrics {
  synced: boolean;
  lines: LyricLine[];
  source: "file" | "tags" | "online" | "edited";
}

export type RgMode = "off" | "track" | "album" | "auto" | "peak";
export interface AudioSettings {
  device: string | null;
  exclusive: boolean;
  replaygain: RgMode;
  rg_preamp: number;
  crossfade: number;
  /** Blend analyzed songs on the beat. */
  automix: boolean;
  speed: number;
  balance: number;
  mono: boolean;
  crossfeed: "off" | "light" | "strong";
  remember_long: boolean;
  dop: boolean;
  fade_transport: boolean;
  gap_ms: number;
  trim_silence: boolean;
  downmix: boolean;
  output_rate: number | null;
  /** Speakers to spread stereo over: 0 (off), 6 (5.1) or 8 (7.1). */
  upmix: number;
  shuffle_by: "songs" | "albums" | "folders";
}
export interface FxSettings {
  enabled: boolean;
  reverb: number;
  echo: number;
  echo_ms: number;
  chorus: number;
  flanger: number;
  bass: number;
  enhancer: number;
  voice_remover: boolean;
  pitch: number;
  /** The order the effects run in. */
  order: string[];
}
export interface Devices {
  devices: string[];
  default: string | null;
  exclusive_supported: boolean;
}
export interface AppSettings {
  close_to_tray: boolean;
  global_shortcuts: boolean;
  /** Action → key combination, like "Ctrl+Alt+KeyP". */
  global_keys: Record<string, string>;
  app_keys: Record<string, string>;
  hdcd: boolean;
  mini_hides_main: boolean;
  /** A folder for a weekly backup (null: off). */
  auto_backup_dir: string | null;
  discord: boolean;
  acoustid_key: string;
  cd_offset: number;
  /** Download new versions in the background and install them when Yorify quits. */
  auto_update: boolean;
  /** Folders whose sub-folders show up as playlists (changed with setPlaylistFolder). */
  playlist_folders: string[];
  /** The user's first name, for the Home greeting and share cards. */
  user_name: string;
  /** Show each new song in a small window while Yorify is in the background. */
  popup: boolean;
  /** Opened at login: start hidden in the tray. */
  start_in_tray: boolean;
  /** The first-run setup was finished or skipped. */
  onboarded: boolean;
  /** Effect settings saved by name. */
  fx_presets: { name: string; fx: FxSettings }[];
  /** Song popup: seconds on screen (1–10), size (0.8–1.6), opacity (0.3–1), dragged position. */
  popup_seconds: number;
  popup_scale: number;
  popup_opacity: number;
  popup_pos: [number, number] | null;
  /** The bar that slides out from an edge of the screen. */
  edge_bar: "off" | "bottom" | "left" | "right";
  /** Work out tempo, key and energy of new songs in the background. */
  analyze_songs: boolean;
  /** When the queue runs out, keep playing similar songs. */
  autoplay: boolean;
  /** Look up new albums from the artists played most, once a day. */
  new_releases: boolean;
  /** A photo, biography and full discography on artist pages. */
  artist_online: boolean;
}
export interface ImportSummary {
  likes: number;
  plays: number;
  counts: number;
  playlists: string[];
  matched: number;
  missing_total: number;
  missing: [string, string][];
  skipped: string[];
}
export interface Release {
  id: string;
  title: string;
  date: string;
  kind: string;
  extra: string[];
}
export interface ArtistOnline {
  info: { mbid: string; name: string; about: string; bio: string; photo: string | null; wiki_url: string | null; releases: Release[] };
  discography: (Release & { album_id: number | null })[];
}
export type NewRelease = Release & { artist: string };
export interface AnalysisStatus {
  analyzed: number;
  total: number;
  running: boolean;
}
/** A mix made from listening history ("daily-1", "on-repeat", "time-capsule", "forgotten"). */
export interface Mix {
  id: string;
  title: string;
  artists: string[];
  track_ids: number[];
  covers: number[];
}
/** A sub-folder of a playlist folder, shown as a playlist. */
export interface FolderPlaylist {
  path: string;
  name: string;
  parent: string;
  track_count: number;
  cover_album_id: number | null;
  covers: number[];
  art: string | null;
}

export interface Profile {
  id: string;
  name: string;
}
export interface Profiles {
  current: string;
  list: Profile[];
}

export interface BackupSummary {
  songs: number;
  playlists: number;
  matched: number;
  waiting: number;
}
export interface Group {
  key: string;
  album_count: number;
  track_count: number;
  cover_album_id: number | null;
  /** Folders: up to four albums with artwork, and the folder's own picture. */
  covers?: number[];
  art?: string;
}
export interface TagFields {
  id: number;
  path: string;
  title: string;
  artist: string;
  album: string;
  album_artist: string | null;
  genre: string | null;
  year: number | null;
  track: number | null;
  disc: number | null;
  composer: string | null;
  comment: string | null;
  bpm: string | null;
  key: string | null;
  lyrics: string | null;
  /** Fields with no box of their own, by name. */
  custom: [string, string][];
  editable: boolean;
}
export interface TagChoice {
  title: string;
  artist: string;
  album: string;
  album_artist: string;
  year: number | null;
  track: number | null;
  disc: number | null;
  genre: string | null;
}
export interface ReleaseChoice {
  id: string;
  title: string;
  artist: string;
  year: number | null;
  country: string | null;
  format: string;
  tracks: number;
}
export interface ReleaseTrack {
  disc: number;
  number: number;
  title: string;
  artist: string;
  length_ms: number | null;
}
export interface ReleaseDetail {
  id: string;
  title: string;
  artist: string;
  year: number | null;
  genre: string | null;
  tracks: ReleaseTrack[];
}
export interface ScheduleTask {
  id: number;
  enabled: boolean;
  trigger: string;
  time: string;
  days: number[];
  minutes: number;
  armed_at: number | null;
  action: string;
  fade: boolean;
  playlist: number | null;
  volume: number;
  ramp_secs: number;
  last_run: string | null;
  /** An alarm at a time: wake the computer from sleep for it (Windows and macOS). */
  wake: boolean;
}
export interface Chapter {
  start_ms: number;
  title: string;
}
/** null keeps each file's value, "" removes it, anything else sets it. */
export interface TagEdit {
  title?: string | null;
  artist?: string | null;
  album?: string | null;
  album_artist?: string | null;
  genre?: string | null;
  year?: string | null;
  track?: string | null;
  disc?: string | null;
  composer?: string | null;
  comment?: string | null;
  bpm?: string | null;
  key?: string | null;
  lyrics?: string | null;
  /** Other fields by name; an empty value removes the field. */
  custom?: [string, string][] | null;
}
export interface ArtworkChoice {
  title: string;
  artist: string;
  preview: string;
  full: string;
}
export const SMART = ["most-played-month", "recently-added", "never-played", "forgotten", "top-rated", "hires", "most-played"] as const;
export type SmartId = (typeof SMART)[number];

export interface EqSettings {
  enabled: boolean;
  preamp: number;
  gains: number[];
  preset: string;
}
export interface PeqFilter {
  kind: string;
  freq: number;
  gain: number;
  q: number;
}
export interface CorrectionSettings {
  headphone_on: boolean;
  headphone: string;
  preamp: number;
  filters: PeqFilter[];
  convolution_on: boolean;
  ir_path: string;
  ir_mix: number;
  ir_gain: number;
}
export interface Headphone {
  name: string;
  source: string;
  path: string;
}
export interface Parametric {
  preamp: number;
  filters: PeqFilter[];
}
export interface CdDrive {
  device: string;
  name: string;
}
export interface DiscInfo {
  album: string;
  artist: string;
  year: number | null;
  disc: number | null;
  tracks: [string, string][];
  release_id: string;
}
export interface CdDisc {
  device: string;
  disc_id: string;
  info: DiscInfo;
  known: boolean;
  tracks: { number: number; seconds: number; id: number }[];
}
export interface RippedTrack {
  number: number;
  file: string;
  bad_sectors: number;
  accurate: number | null;
  crc_v1: number;
  crc_v2: number;
}
export interface EqPreset {
  id: string;
  gains: number[];
}
export const EQ_BANDS = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
/** The 18-band equalizer, about half an octave apart (same as eq.rs). */
export const EQ_BANDS_18 = [31, 63, 87, 125, 175, 250, 350, 500, 700, 1000, 1400, 2000, 2800, 4000, 5600, 8000, 11200, 16000];
export const eqBands = (n: number) => (n === 18 ? EQ_BANDS_18 : EQ_BANDS);
/** Band width from the distance to the neighbours (same as eq.rs `q_of`). */
export function eqQ(bands: number[], i: number) {
  const lo = i > 0 ? bands[i] / bands[i - 1] : bands[1] / bands[0];
  const hi = i + 1 < bands.length ? bands[i + 1] / bands[i] : lo;
  const k = Math.pow(2, Math.log2(lo * hi) / 2);
  return Math.sqrt(k) / (k - 1);
}
/** Moves gains from one set of bands to another, along a log-frequency line. */
export function resampleGains(gains: number[], from: number[], to: number[]) {
  return to.map((f) => {
    if (f <= from[0]) return gains[0];
    if (f >= from[from.length - 1]) return gains[gains.length - 1];
    const j = from.findIndex((x) => x >= f);
    if (from[j] === f) return gains[j];
    const t = Math.log2(f / from[j - 1]) / Math.log2(from[j] / from[j - 1]);
    return Math.round((gains[j - 1] + t * (gains[j] - gains[j - 1])) * 2) / 2;
  });
}

export type AlbumSort = "title" | "artist" | "year" | "recent";
export type TrackSort =
  | "title"
  | "artist"
  | "album"
  | "recent"
  | "plays"
  | "duration"
  | "rating"
  | "year"
  | "quality"
  | "bitrate"
  | "format";

export interface SongFilter {
  format?: string | null;
  hires?: boolean;
  min_rating?: number;
  favorites?: boolean;
}

export interface Ranked {
  name: string;
  plays: number;
  ms: number;
  cover_album_id: number | null;
}
export interface Listening {
  plays: number;
  ms: number;
  songs: number;
  artists: number;
  top_songs: [Track, number][];
  top_artists: Ranked[];
  top_albums: [Ranked, number][];
  top_genres: Ranked[];
  months: { month: string; plays: number; ms: number }[];
  years: number[];
}

export interface Activity {
  /** Days with plays (days since 1970-01-01 in local time), oldest first. */
  days: { day: number; plays: number; ms: number }[];
  current_streak: number;
  longest_streak: number;
  today: number;
}

export interface Skin {
  id: string;
  name: string;
  author: string | null;
  light: Record<string, string>;
  dark: Record<string, string>;
}

export type ConvertFormat = "mp3-v0" | "mp3-320" | "mp3-192" | "flac" | "wav" | "opus" | "ogg" | "external" | "copy";
export interface ConvertOptions {
  normalize: boolean;
  merge: boolean;
  command: string;
  ext: string;
}
export interface ConvertDone {
  converted: number;
  skipped: number;
  failed: [string, string][];
  folder: string;
}

export interface Move {
  id: number;
  from: string;
  to: string;
  status: "move" | "same" | "conflict" | "skip";
}

export { coverUrl } from "./covers.svelte";

/** Another YoRHa Software app that can run inside Yorify (plugins.rs). */
export type PluginInfo = { id: string; name: string; description: string; installed: string | null; entry: string | null; size: number };
export type PluginLatest = { version: string; size: number; url: string };
export type PluginFetched = { status: number; headers: Record<string, string>; body: string };
export type LiveInfo = { title: string; artist: string; album: string; art: string | null; playing: boolean };

export const api = {
  pluginsList: () => invoke<PluginInfo[]>("plugins_list"),
  pluginLatest: (id: string) => invoke<PluginLatest>("plugin_latest", { id }),
  pluginInstall: (id: string) => invoke<{ version: string }>("plugin_install", { id }),
  pluginRemove: (id: string) => invoke<void>("plugin_remove", { id }),
  pluginFetch: (url: string, headers: Record<string, string>) => invoke<PluginFetched>("plugin_fetch", { url, headers }),
  pluginIcy: (url: string) => invoke<string | null>("plugin_icy", { url }),
  pluginLive: (info: LiveInfo | null) => invoke<void>("plugin_live", { info }),
  stats: () => invoke<Stats>("library_stats"),
  folders: () => invoke<string[]>("get_folders"),
  addFolder: (path: string) => invoke<void>("add_folder", { path }),
  removeFolder: (path: string) => invoke<void>("remove_folder", { path }),
  isScanning: () => invoke<boolean>("is_scanning"),
  scan: () => invoke<void>("start_scan"),

  home: () => invoke<{ recent: Album[]; played: Album[]; discover: Album[] }>("get_home"),
  albums: (sort: AlbumSort) => invoke<Album[]>("get_albums", { sort }),
  album: (id: number) => invoke<{ album: Album; tracks: Track[] } | null>("get_album", { id }),
  artists: () => invoke<Artist[]>("get_artists"),
  artist: (name: string) => invoke<{ albums: Album[]; top: Track[] }>("get_artist", { name }),
  trackCount: (filter: SongFilter = {}) => invoke<number>("get_track_count", { filter }),
  tracksPage: (sort: TrackSort, offset: number, limit: number, filter: SongFilter = {}) =>
    invoke<Track[]>("get_tracks_page", { sort, filter, offset, limit }),
  trackIds: (sort: TrackSort, filter: SongFilter = {}) => invoke<number[]>("get_track_ids", { sort, filter }),
  formats: () => invoke<[string, number][]>("get_formats"),
  setRating: (ids: number[], rating: number) => invoke<void>("set_rating", { ids, rating }),
  duplicates: () => invoke<Track[][]>("find_duplicates"),
  missing: () => invoke<Track[]>("find_missing"),
  removeTracks: (ids: number[]) => invoke<void>("remove_tracks", { ids }),
  revealTracks: (ids: number[]) => invoke<void>("reveal_tracks", { ids }),
  moveTracksPreview: (ids: number[], dest: string) =>
    invoke<{ id: number; from: string; to: string; status: "move" | "same" | "conflict" | "skip" }[]>("move_tracks_preview", { ids, dest }),
  moveTracks: (ids: number[], dest: string) =>
    invoke<{ moved: number; failed: [string, string][] }>("move_tracks", { ids, dest }),
  deleteTrackFiles: (ids: number[]) =>
    invoke<{ deleted: number; skipped: number; failed: [string, string][] }>("delete_track_files", { ids }),
  organizePreview: (ids: number[], pattern: string) => invoke<Move[]>("organize_preview", { ids, pattern }),
  organizeApply: (ids: number[], pattern: string) =>
    invoke<{ moved: number; failed: [string, string][] }>("organize_apply", { ids, pattern }),
  tracks: (ids: number[]) => invoke<Track[]>("get_tracks", { ids }),
  search: (q: string) => invoke<{ tracks: Track[]; albums: Album[]; artists: Artist[]; expression: boolean }>("search", { q }),
  favorites: () => invoke<Track[]>("get_favorites"),
  browseChildren: (levels: string[], path: string[]) =>
    invoke<{ value: string; count: number }[]>("browse_children", { levels, path }),
  browseTracks: (levels: string[], path: string[]) => invoke<Track[]>("browse_tracks", { levels, path }),
  setFavorite: (id: number, favorite: boolean) => invoke<void>("set_favorite", { id, favorite }),

  playlists: () => invoke<Playlist[]>("get_playlists"),
  createPlaylist: (name: string, trackIds: number[] = []) =>
    invoke<number>("create_playlist", { name, trackIds }),
  renamePlaylist: (id: number, name: string) => invoke<void>("rename_playlist", { id, name }),
  deletePlaylist: (id: number) => invoke<void>("delete_playlist", { id }),
  addToPlaylist: (id: number, trackIds: number[]) => invoke<void>("add_to_playlist", { id, trackIds }),
  removeFromPlaylist: (id: number, index: number) => invoke<void>("remove_from_playlist", { id, index }),
  playlistTracks: (id: number) => invoke<Track[]>("get_playlist_tracks", { id }),
  createSmartPlaylist: (name: string, rules: Rules) => invoke<number>("create_smart_playlist", { name, rules }),
  playlistRules: (id: number) => invoke<Rules | null>("get_playlist_rules", { id }),
  setPlaylistRules: (id: number, rules: Rules) => invoke<void>("set_playlist_rules", { id, rules }),
  previewRules: (rules: Rules) => invoke<Track[]>("preview_rules", { rules }),
  bookmarks: (trackId: number | null = null) => invoke<Bookmark[]>("get_bookmarks", { trackId }),
  addBookmark: (trackId: number, positionMs: number, note = "") => invoke<number>("add_bookmark", { trackId, positionMs, note }),
  deleteBookmark: (id: number) => invoke<void>("delete_bookmark", { id }),
  autoRate: () => invoke<number>("auto_rate"),

  play: (ids: number[], start = 0, shuffle = false) => invoke<void>("play", { ids, start, shuffle }),
  toggle: () => invoke<void>("toggle"),
  setSleep: (secs: number | null) => invoke<void>("set_sleep", { secs }),
  activity: (days: number, utcOffset: number) => invoke<Activity>("get_activity", { days, utcOffset }),
  listening: (from: number, to: number, utcOffset: number) =>
    invoke<Listening>("get_listening", { from, to, utcOffset }),
  yearExtra: (from: number, to: number, utcOffset: number) =>
    invoke<{ top_ids: number[]; new_artists: number; days: number; top_hour: number | null }>("get_year_extra", { from, to, utcOffset }),
  saveLyrics: (id: number, text: string) => invoke<"file" | "app">("save_lyrics", { id, text }),
  skins: () => invoke<{ folder: string; skins: Skin[]; problems: [string, string][] }>("list_skins"),
  openSkinsFolder: () => invoke<void>("open_skins_folder"),
  openLogFolder: () => invoke<void>("open_log_folder"),
  convert: (ids: number[], format: ConvertFormat, dest: string, pattern: string, options: ConvertOptions) =>
    invoke<void>("convert_songs", { ids, format, dest, pattern, options }),
  cancelConvert: () => invoke<void>("cancel_convert"),
  openFolder: (path: string) => invoke<void>("open_folder", { path }),
  setSpectrum: (on: boolean) => invoke<void>("set_spectrum", { on }),
  setVisualizer: (on: boolean) => invoke<void>("set_visualizer", { on }),
  setStopAfter: (on: boolean) => invoke<void>("set_stop_after", { on }),
  next: () => invoke<void>("next"),
  prev: () => invoke<void>("prev"),
  seek: (ms: number) => invoke<void>("seek", { ms: Math.max(0, Math.round(ms)) }),
  setVolume: (volume: number) => invoke<void>("set_volume", { volume }),
  setShuffle: (on: boolean) => invoke<void>("set_shuffle", { on }),
  setRepeat: (mode: Repeat) => invoke<void>("set_repeat", { mode }),
  jumpTo: (index: number) => invoke<void>("jump_to", { index }),
  enqueue: (ids: number[], next: boolean) => invoke<void>("enqueue", { ids, next }),
  removeFromQueue: (index: number) => invoke<void>("remove_from_queue", { index }),
  clearUpcoming: () => invoke<void>("clear_upcoming"),
  playerState: () => invoke<PlayerState>("player_state"),
  queue: () => invoke<Track[]>("get_queue"),

  lyrics: (id: number) => invoke<Lyrics | null>("get_lyrics", { id }),
  eq: () => invoke<EqSettings>("get_eq"),
  setEq: (settings: EqSettings) => invoke<void>("set_eq", { settings }),
  correction: () => invoke<CorrectionSettings>("get_correction"),
  setCorrection: (settings: CorrectionSettings) => invoke<void>("set_correction", { settings }),
  correctionCurve: (preamp: number, filters: PeqFilter[], freqs: number[]) =>
    invoke<number[]>("correction_curve", { preamp, filters, freqs }),
  importParametric: (path: string) => invoke<Parametric>("import_parametric", { path }),
  autoeqList: () => invoke<Headphone[]>("autoeq_list"),
  autoeqProfile: (headphone: Headphone) => invoke<Parametric>("autoeq_profile", { headphone }),
  fx: () => invoke<FxSettings>("get_fx"),
  schedule: () => invoke<ScheduleTask[]>("get_schedule"),
  setSchedule: (tasks: ScheduleTask[]) => invoke<ScheduleTask[]>("set_schedule", { tasks }),
  setFx: (settings: FxSettings) => invoke<void>("set_fx", { settings }),
  eqPresets: () => invoke<EqPreset[]>("eq_presets"),
  moveInQueue: (from: number, to: number) => invoke<void>("move_in_queue", { from, to }),
  moveInPlaylist: (id: number, from: number, to: number) => invoke<void>("move_in_playlist", { id, from, to }),

  audio: () => invoke<AudioSettings>("get_audio"),
  setAudio: (settings: AudioSettings) => invoke<void>("set_audio", { settings }),
  devices: () => invoke<Devices>("list_devices"),
  analyzeLoudness: () => invoke<void>("analyze_loudness"),
  cancelLoudness: () => invoke<void>("cancel_loudness"),
  loudnessPending: () => invoke<number>("loudness_pending"),

  groups: () => invoke<{ genres: Group[]; decades: Group[] }>("get_groups"),
  groupAlbums: (kind: "genre" | "decade", key: string) => invoke<Album[]>("get_group_albums", { kind, key }),
  folder: (dir: string) => invoke<{ folders: Group[]; tracks: Track[] }>("get_folder", { dir }),
  folderPlaylists: () => invoke<FolderPlaylist[]>("get_folder_playlists"),
  setPlaylistFolder: (path: string, on: boolean) => invoke<void>("set_playlist_folder", { path, on }),
  folderTracks: (dir: string) => invoke<Track[]>("get_folder_tracks", { dir }),
  updateReady: () => invoke<string | null>("update_ready"),
  installUpdateNow: () => invoke<void>("install_update_now"),
  smart: (id: string) => invoke<Track[]>("get_smart_playlist", { id }),
  addPaths: (paths: string[]) => invoke<{ track_ids: number[]; folders: number }>("add_paths", { paths }),

  tagFields: (ids: number[]) => invoke<TagFields[]>("get_tag_fields", { ids }),
  editTagsEach: (edits: [number, TagEdit][]) => invoke<{ saved: number; failed: [string, string][] }>("edit_tags_each", { edits }),
  canUndoTags: () => invoke<boolean>("can_undo_tags"),
  writeStats: (ids: number[], what: { replaygain: boolean; rating: boolean }) =>
    invoke<{ saved: number; failed: [string, string][] }>("write_stats", { ids, what }),
  ffmpegFound: () => invoke<boolean>("ffmpeg_found"),
  waveform: (id: number) => invoke<number[] | null>("waveform", { id }),
  checkFiles: (ids: number[] | null) => invoke<void>("check_files", { ids }),
  cancelCheck: () => invoke<void>("cancel_check"),
  fileProblems: () => invoke<FileProblem[]>("file_problems"),
  undoTags: () => invoke<{ saved: number; failed: [string, string][] }>("undo_tags"),
  findTags: (title: string, artist: string, album: string) => invoke<TagChoice[]>("find_tags", { title, artist, album }),
  findReleases: (album: string, artist: string) => invoke<ReleaseChoice[]>("find_releases", { album, artist }),
  releaseTracks: (id: string) => invoke<ReleaseDetail>("release_tracks", { id }),
  releaseCover: (id: string) => invoke<string>("release_cover", { id }),
  chapters: (id: number) => invoke<Chapter[]>("get_chapters", { id }),
  setChapters: (id: number, chapters: Chapter[]) => invoke<void>("set_chapters", { id, chapters }),
  editTags: (ids: number[], edit: TagEdit, coverPath: string | null) =>
    invoke<{ saved: number; failed: [string, string][] }>("edit_tags", { ids, edit, coverPath }),
  findArtwork: (albumId: number) => invoke<ArtworkChoice[]>("find_artwork", { albumId }),
  setArtwork: (albumId: number, url: string | null, path: string | null, saveToFiles: boolean) =>
    invoke<void>("set_artwork", { albumId, url, path, saveToFiles }),
  findLyricsOnline: (id: number) => invoke<Lyrics | null>("find_lyrics_online", { id }),
  exportPlaylist: (id: number, path: string) => invoke<void>("export_playlist", { id, path }),
  importPlaylist: (path: string) => invoke<{ id: number; found: number; missing: number }>("import_playlist", { path }),

  lastfm: () => invoke<{ available: boolean; user: string | null }>("lastfm_info"),
  lastfmBegin: () => invoke<string>("lastfm_begin_auth"),
  lastfmComplete: () => invoke<string>("lastfm_complete_auth"),
  lastfmLogout: () => invoke<void>("lastfm_logout"),

  analysisStatus: () => invoke<AnalysisStatus>("analysis_status"),
  startAnalysis: (all = false) => invoke<void>("start_analysis", { all }),
  cancelAnalysis: () => invoke<void>("cancel_analysis"),
  songRadio: (id: number) => invoke<number[]>("song_radio", { id }),
  artistRadio: (artist: string) => invoke<number[]>("artist_radio", { artist }),
  mixes: () => invoke<Mix[]>("get_mixes"),
  artistOnline: (artist: string, refresh = false) => invoke<ArtistOnline>("artist_online", { artist, refresh }),
  newReleases: () => invoke<NewRelease[]>("new_releases"),
  checkNewReleases: (force = false) => invoke<NewRelease[]>("check_new_releases", { force }),
  dismissNewRelease: (id: string) => invoke<void>("dismiss_new_release", { id }),
  importListening: (paths: string[]) => invoke<ImportSummary>("import_listening", { paths }),
  artworkInFiles: (ids: number[], action: "embed" | "remove" | "save") =>
    invoke<{ saved: number; failed: [string, string][] }>("artwork_in_files", { ids, action }),
  appSettings: () => invoke<AppSettings>("get_app_settings"),
  defaultAppSettings: () => invoke<AppSettings>("default_app_settings"),
  setAppSettings: (settings: AppSettings) => invoke<void>("set_app_settings", { settings }),
  platform: () => invoke<string>("platform"),
  updateTray: (text: string, playing: boolean, labels: Record<string, string>) =>
    invoke<void>("update_tray", { text, playing, labels }),
  toggleMini: () => invoke<void>("toggle_mini_player"),
  /** The mini player's shape: "full" or "bar". */
  setMiniMode: (mode: "full" | "bar") => invoke<void>("set_mini_mode", { mode }),
  getMiniMode: () => invoke<string>("get_mini_mode"),
  /** Closes the mini player and brings the main window back. */
  expandMini: () => invoke<void>("expand_mini"),
  profiles: () => invoke<Profiles>("get_profiles"),
  createProfile: (name: string) => invoke<Profile>("create_profile", { name }),
  renameProfile: (id: string, name: string) => invoke<void>("rename_profile", { id, name }),
  deleteProfile: (id: string) => invoke<void>("delete_profile", { id }),
  /** Yorify starts again in the other profile. */
  switchProfile: (id: string) => invoke<void>("switch_profile", { id }),
  discordAvailable: () => invoke<boolean>("discord_available"),
  castDevices: () => invoke<CastDevice[]>("cast_devices"),
  castStart: (device: CastDevice) => invoke<void>("cast_start", { device }),
  castStop: () => invoke<void>("cast_stop"),
  autostartEnabled: () => invoke<boolean>("autostart_enabled"),
  setAutostart: (on: boolean) => invoke<void>("set_autostart", { on }),
  acoustidBuiltIn: () => invoke<boolean>("acoustid_built_in"),
  cdDrives: () => invoke<CdDrive[]>("cd_drives"),
  cdOpen: (device: string) => invoke<CdDisc>("cd_open", { device }),
  cdRename: (device: string, info: DiscInfo) => invoke<CdDisc["tracks"]>("cd_rename", { device, info }),
  cdRip: (device: string, info: DiscInfo, folder: string) => invoke<RippedTrack[]>("cd_rip", { device, info, folder }),
  cdRipCancel: () => invoke<void>("cd_rip_cancel"),
  identifyTrack: (id: number) => invoke<TagChoice[]>("identify_track", { id }),
  rememberInterface: (state: Record<string, string>) => invoke<void>("remember_interface", { state }),
  backupFileName: () => invoke<string>("backup_file_name"),
  createBackup: (path: string, iface: Record<string, string>) => invoke<BackupSummary>("create_backup", { path, interface: iface }),
  restoreBackup: (path: string, settings: boolean) =>
    invoke<{ summary: BackupSummary; interface: Record<string, string> }>("restore_backup", { path, settings }),
  showMain: () => invoke<void>("show_main_window"),
};
