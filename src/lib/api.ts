import { invoke, convertFileSrc } from "@tauri-apps/api/core";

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
  queue_version: number;
  error: string | null;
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
  source: "file" | "tags";
}

export interface EqSettings {
  enabled: boolean;
  preamp: number;
  gains: number[];
  preset: string;
}
export interface EqPreset {
  id: string;
  gains: number[];
}
export const EQ_BANDS = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];

export type AlbumSort = "title" | "artist" | "year" | "recent";
export type TrackSort = "title" | "artist" | "album" | "recent" | "plays" | "duration";

export const coverUrl = (albumId: number) => convertFileSrc(String(albumId), "cover");

export const api = {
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
  trackCount: () => invoke<number>("get_track_count"),
  tracksPage: (sort: TrackSort, offset: number, limit: number) =>
    invoke<Track[]>("get_tracks_page", { sort, offset, limit }),
  trackIds: (sort: TrackSort) => invoke<number[]>("get_track_ids", { sort }),
  tracks: (ids: number[]) => invoke<Track[]>("get_tracks", { ids }),
  search: (q: string) => invoke<{ tracks: Track[]; albums: Album[]; artists: Artist[] }>("search", { q }),
  favorites: () => invoke<Track[]>("get_favorites"),
  setFavorite: (id: number, favorite: boolean) => invoke<void>("set_favorite", { id, favorite }),

  playlists: () => invoke<Playlist[]>("get_playlists"),
  createPlaylist: (name: string, trackIds: number[] = []) =>
    invoke<number>("create_playlist", { name, trackIds }),
  renamePlaylist: (id: number, name: string) => invoke<void>("rename_playlist", { id, name }),
  deletePlaylist: (id: number) => invoke<void>("delete_playlist", { id }),
  addToPlaylist: (id: number, trackIds: number[]) => invoke<void>("add_to_playlist", { id, trackIds }),
  removeFromPlaylist: (id: number, index: number) => invoke<void>("remove_from_playlist", { id, index }),
  playlistTracks: (id: number) => invoke<Track[]>("get_playlist_tracks", { id }),

  play: (ids: number[], start = 0, shuffle = false) => invoke<void>("play", { ids, start, shuffle }),
  toggle: () => invoke<void>("toggle"),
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
  eqPresets: () => invoke<EqPreset[]>("eq_presets"),
};
