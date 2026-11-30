//! Tauri commands: the API the UI calls.

use crate::db::{Album, Artist, Playlist, Stats, Track};
use crate::player::{Cmd, PlayerState, Repeat};
use crate::scanner::{self, ScanProgress};
use crate::AppState;
use serde::Serialize;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, State};

type R<T> = Result<T, String>;

fn e<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

// ---------------- library ----------------

#[tauri::command]
pub fn library_stats(s: State<AppState>) -> R<Stats> {
    s.db.stats().map_err(e)
}

#[tauri::command]
pub fn get_folders(s: State<AppState>) -> R<Vec<String>> {
    s.db.folders().map_err(e)
}

#[tauri::command]
pub fn add_folder(s: State<AppState>, app: AppHandle, path: String) -> R<()> {
    s.db.add_folder(&path).map_err(e)?;
    start_scan(s, app)
}

#[tauri::command]
pub fn remove_folder(s: State<AppState>, app: AppHandle, path: String) -> R<()> {
    s.db.remove_folder(&path).map_err(e)?;
    start_scan(s, app)
}

#[tauri::command]
pub fn is_scanning(s: State<AppState>) -> bool {
    s.scanning.load(Ordering::SeqCst)
}

/// Starts a background scan. Progress arrives as `scan-progress` events and the
/// result as a `scan-done` event.
#[tauri::command]
pub fn start_scan(s: State<AppState>, app: AppHandle) -> R<()> {
    if s.scanning.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let db = s.db.clone();
    let covers = s.covers_dir.clone();
    let flag = s.scanning.clone();
    std::thread::spawn(move || {
        let roots = db.folders().unwrap_or_default();
        let app2 = app.clone();
        let progress = move |p: ScanProgress| {
            let _ = app2.emit("scan-progress", p);
        };
        let result = scanner::scan(&db, &roots, &covers, &progress);
        flag.store(false, Ordering::SeqCst);
        match result {
            Ok(summary) => {
                log::info!("scan finished: {summary:?}");
                let _ = app.emit("scan-done", summary);
            }
            Err(err) => {
                let _ = app.emit("scan-error", err.to_string());
            }
        }
    });
    Ok(())
}

#[derive(Serialize)]
pub struct Home {
    recent: Vec<Album>,
    played: Vec<Album>,
    discover: Vec<Album>,
}

#[tauri::command]
pub fn get_home(s: State<AppState>) -> R<Home> {
    Ok(Home {
        recent: s.db.recent_albums(18).map_err(e)?,
        played: s.db.recently_played_albums(12).map_err(e)?,
        discover: s.db.random_albums(12).map_err(e)?,
    })
}

#[tauri::command]
pub fn get_albums(s: State<AppState>, sort: String) -> R<Vec<Album>> {
    s.db.albums(&sort).map_err(e)
}

#[derive(Serialize)]
pub struct AlbumDetail {
    album: Album,
    tracks: Vec<Track>,
}

#[tauri::command]
pub fn get_album(s: State<AppState>, id: i64) -> R<Option<AlbumDetail>> {
    Ok(s.db
        .album(id)
        .map_err(e)?
        .map(|(album, tracks)| AlbumDetail { album, tracks }))
}

#[tauri::command]
pub fn get_artists(s: State<AppState>) -> R<Vec<Artist>> {
    s.db.artists().map_err(e)
}

#[derive(Serialize)]
pub struct ArtistDetail {
    albums: Vec<Album>,
    top: Vec<Track>,
}

#[tauri::command]
pub fn get_artist(s: State<AppState>, name: String) -> R<ArtistDetail> {
    let (albums, top) = s.db.artist(&name).map_err(e)?;
    Ok(ArtistDetail { albums, top })
}

#[tauri::command]
pub fn get_track_count(s: State<AppState>) -> R<i64> {
    s.db.track_count().map_err(e)
}

#[tauri::command]
pub fn get_tracks_page(s: State<AppState>, sort: String, offset: i64, limit: i64) -> R<Vec<Track>> {
    s.db.tracks_page(&sort, offset, limit).map_err(e)
}

#[tauri::command]
pub fn get_track_ids(s: State<AppState>, sort: String) -> R<Vec<i64>> {
    s.db.track_ids(&sort).map_err(e)
}

#[tauri::command]
pub fn get_tracks(s: State<AppState>, ids: Vec<i64>) -> R<Vec<Track>> {
    s.db.tracks_by_ids(&ids).map_err(e)
}

#[derive(Serialize)]
pub struct SearchResult {
    tracks: Vec<Track>,
    albums: Vec<Album>,
    artists: Vec<Artist>,
}

#[tauri::command]
pub fn search(s: State<AppState>, q: String) -> R<SearchResult> {
    let (tracks, albums, artists) = s.db.search(&q).map_err(e)?;
    Ok(SearchResult {
        tracks,
        albums,
        artists,
    })
}

#[tauri::command]
pub fn get_favorites(s: State<AppState>) -> R<Vec<Track>> {
    s.db.favorites().map_err(e)
}

#[tauri::command]
pub fn set_favorite(s: State<AppState>, id: i64, favorite: bool) -> R<()> {
    s.db.set_favorite(id, favorite).map_err(e)
}

// ---------------- playlists ----------------

#[tauri::command]
pub fn get_playlists(s: State<AppState>) -> R<Vec<Playlist>> {
    s.db.playlists().map_err(e)
}

#[tauri::command]
pub fn create_playlist(s: State<AppState>, name: String, track_ids: Vec<i64>) -> R<i64> {
    let id = s.db.create_playlist(&name).map_err(e)?;
    if !track_ids.is_empty() {
        s.db.add_to_playlist(id, &track_ids).map_err(e)?;
    }
    Ok(id)
}

#[tauri::command]
pub fn rename_playlist(s: State<AppState>, id: i64, name: String) -> R<()> {
    s.db.rename_playlist(id, &name).map_err(e)
}

#[tauri::command]
pub fn delete_playlist(s: State<AppState>, id: i64) -> R<()> {
    s.db.delete_playlist(id).map_err(e)
}

#[tauri::command]
pub fn add_to_playlist(s: State<AppState>, id: i64, track_ids: Vec<i64>) -> R<()> {
    s.db.add_to_playlist(id, &track_ids).map_err(e)
}

#[tauri::command]
pub fn remove_from_playlist(s: State<AppState>, id: i64, index: i64) -> R<()> {
    s.db.remove_from_playlist(id, index).map_err(e)
}

#[tauri::command]
pub fn get_playlist_tracks(s: State<AppState>, id: i64) -> R<Vec<Track>> {
    s.db.playlist_tracks(id).map_err(e)
}

// ---------------- player ----------------

#[tauri::command]
pub fn play(s: State<AppState>, ids: Vec<i64>, start: usize, shuffle: bool) {
    s.player.send(Cmd::PlayQueue {
        ids,
        start,
        shuffle,
    });
}

#[tauri::command]
pub fn toggle(s: State<AppState>) {
    s.player.send(Cmd::Toggle);
}

#[tauri::command]
pub fn next(s: State<AppState>) {
    s.player.send(Cmd::Next);
}

#[tauri::command]
pub fn prev(s: State<AppState>) {
    s.player.send(Cmd::Prev);
}

#[tauri::command]
pub fn seek(s: State<AppState>, ms: u64) {
    s.player.send(Cmd::Seek(ms));
}

#[tauri::command]
pub fn set_volume(s: State<AppState>, volume: f32) {
    s.player.send(Cmd::Volume(volume));
}

#[tauri::command]
pub fn set_shuffle(s: State<AppState>, on: bool) {
    s.player.send(Cmd::Shuffle(on));
}

#[tauri::command]
pub fn set_repeat(s: State<AppState>, mode: Repeat) {
    s.player.send(Cmd::Repeat(mode));
}

#[tauri::command]
pub fn jump_to(s: State<AppState>, index: usize) {
    s.player.send(Cmd::JumpTo(index));
}

#[tauri::command]
pub fn enqueue(s: State<AppState>, ids: Vec<i64>, next: bool) {
    s.player.send(Cmd::Enqueue { ids, next });
}

#[tauri::command]
pub fn remove_from_queue(s: State<AppState>, index: usize) {
    s.player.send(Cmd::Remove(index));
}

#[tauri::command]
pub fn clear_upcoming(s: State<AppState>) {
    s.player.send(Cmd::ClearUpcoming);
}

#[tauri::command]
pub fn player_state(s: State<AppState>) -> PlayerState {
    s.player.shared.lock().state.clone()
}

#[tauri::command]
pub fn get_queue(s: State<AppState>) -> R<Vec<Track>> {
    let ids = s.player.shared.lock().queue.clone();
    s.db.tracks_by_ids(&ids).map_err(e)
}

// ---------------- lyrics ----------------

#[tauri::command]
pub async fn get_lyrics(s: State<'_, AppState>, id: i64) -> R<Option<crate::lyrics::Lyrics>> {
    let Some(path) = s.db.track_path(id).map_err(e)? else { return Ok(None) };
    // Reading tags is file I/O: keep it off the main thread.
    tauri::async_runtime::spawn_blocking(move || crate::lyrics::load(std::path::Path::new(&path)))
        .await
        .map_err(e)
}

// ---------------- equalizer ----------------

#[tauri::command]
pub fn get_eq(s: State<AppState>) -> crate::eq::EqSettings {
    s.eq.settings()
}

#[tauri::command]
pub fn set_eq(s: State<AppState>, settings: crate::eq::EqSettings) -> R<()> {
    s.eq.set(settings);
    let json = serde_json::to_string(&s.eq.settings()).map_err(e)?;
    s.db.set_setting("eq", &json).map_err(e)
}

#[derive(Serialize)]
pub struct EqPreset {
    id: &'static str,
    gains: [f32; 10],
}

#[tauri::command]
pub fn eq_presets() -> Vec<EqPreset> {
    crate::eq::PRESETS.iter().map(|(id, gains)| EqPreset { id, gains: *gains }).collect()
}
