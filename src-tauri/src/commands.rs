//! Tauri commands: the API the UI calls.

use crate::db::{Album, Artist, Playlist, SongFilter, Stats, Track};
use crate::player::{Cmd, PlayerState, Repeat};
use crate::scanner::{self, ScanProgress};
use crate::AppState;
use serde::Serialize;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager, State};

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
    crate::watcher::rewatch(&app);
    spawn_scan(&app);
    Ok(())
}

#[tauri::command]
pub fn remove_folder(s: State<AppState>, app: AppHandle, path: String) -> R<()> {
    s.db.remove_folder(&path).map_err(e)?;
    crate::watcher::rewatch(&app);
    spawn_scan(&app);
    Ok(())
}

#[tauri::command]
pub fn is_scanning(s: State<AppState>) -> bool {
    s.scanning.load(Ordering::SeqCst)
}

/// Starts a background scan. Progress arrives as `scan-progress` events and the
/// result as a `scan-done` event.
#[tauri::command]
pub fn start_scan(app: AppHandle) -> R<()> {
    spawn_scan(&app);
    Ok(())
}

/// Starts a scan, or asks for one more after the scan that is running (a folder
/// changed while it was being read).
pub fn spawn_scan(app: &AppHandle) {
    let s = app.state::<AppState>();
    if s.scanning.swap(true, Ordering::SeqCst) {
        s.scan_again.store(true, Ordering::SeqCst);
        return;
    }
    let db = s.db.clone();
    let covers = s.covers_dir.clone();
    let flag = s.scanning.clone();
    let again = s.scan_again.clone();
    let app = app.clone();
    std::thread::spawn(move || loop {
        again.store(false, Ordering::SeqCst);
        let roots = db.folders().unwrap_or_default();
        let app2 = app.clone();
        let progress = move |p: ScanProgress| {
            let _ = app2.emit("scan-progress", p);
        };
        let result = scanner::scan(&db, &roots, &covers, &progress);
        match result {
            Ok(summary) => {
                log::info!("scan finished: {summary:?}");
                // Songs from a restored backup that this scan found.
                let lyrics = app.state::<AppState>().data_dir.join("lyrics");
                let found = crate::backup::apply_pending(&db, &lyrics);
                if found > 0 {
                    let _ = app.emit("backup-matched", found);
                }
                let _ = app.emit("scan-done", summary);
                if app_settings(&db).analyze_songs {
                    start_analysis_now(&app, false);
                }
                if crate::watcher::COVERS_DIRTY.swap(false, Ordering::SeqCst) {
                    let _ = app.emit("covers-changed", ());
                }
            }
            Err(err) => {
                let _ = app.emit("scan-error", err.to_string());
            }
        }
        if !again.load(Ordering::SeqCst) {
            flag.store(false, Ordering::SeqCst);
            // A request that arrived just now still gets its scan.
            if !again.load(Ordering::SeqCst) || flag.swap(true, Ordering::SeqCst) {
                break;
            }
        }
    });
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
pub fn get_track_count(s: State<AppState>, filter: Option<SongFilter>) -> R<i64> {
    s.db.track_count(&filter.unwrap_or_default()).map_err(e)
}

#[tauri::command]
pub fn get_tracks_page(
    s: State<AppState>,
    sort: String,
    filter: Option<SongFilter>,
    offset: i64,
    limit: i64,
) -> R<Vec<Track>> {
    s.db.tracks_page(&sort, &filter.unwrap_or_default(), offset, limit)
        .map_err(e)
}

#[tauri::command]
pub fn get_track_ids(s: State<AppState>, sort: String, filter: Option<SongFilter>) -> R<Vec<i64>> {
    s.db.track_ids(&sort, &filter.unwrap_or_default())
        .map_err(e)
}

#[tauri::command]
pub fn get_formats(s: State<AppState>) -> R<Vec<(String, i64)>> {
    s.db.formats().map_err(e)
}

#[tauri::command]
pub fn set_rating(s: State<AppState>, ids: Vec<i64>, rating: i64) -> R<()> {
    s.db.set_rating(&ids, rating).map_err(e)
}

#[tauri::command]
pub async fn find_duplicates(s: State<'_, AppState>) -> R<Vec<Vec<Track>>> {
    s.db.duplicates().map_err(e)
}

#[tauri::command]
pub async fn find_missing(s: State<'_, AppState>) -> R<Vec<Track>> {
    s.db.missing().map_err(e)
}

/// Takes songs out of the library. Their files are not touched.
#[tauri::command]
pub async fn remove_tracks(s: State<'_, AppState>, ids: Vec<i64>) -> R<()> {
    s.db.remove_tracks(&ids).map_err(e)?;
    crate::scanner::rebuild_albums(&s.db).map_err(e)
}

#[tauri::command]
pub async fn organize_preview(
    s: State<'_, AppState>,
    ids: Vec<i64>,
    pattern: String,
) -> R<Vec<crate::organize::Move>> {
    crate::organize::plan(&s.db, &ids, &pattern).map_err(e)
}

#[tauri::command]
pub async fn organize_apply(
    s: State<'_, AppState>,
    ids: Vec<i64>,
    pattern: String,
) -> R<crate::organize::Applied> {
    let r = crate::organize::apply(&s.db, &s.covers_dir, &ids, &pattern).map_err(e)?;
    Ok(r)
}

/// Shows song files selected in Explorer, Finder or the file manager.
#[tauri::command]
pub fn reveal_tracks(s: State<AppState>, ids: Vec<i64>) -> R<()> {
    let paths: Vec<std::path::PathBuf> = s
        .db
        .tracks_by_ids(&ids)
        .map_err(e)?
        .into_iter()
        .map(|t| std::path::PathBuf::from(crate::cue::real_path(&t.path)))
        .filter(|p| p.exists())
        .take(50)
        .collect();
    if paths.is_empty() {
        return Err("The file is not there any more.".into());
    }
    tauri_plugin_opener::reveal_items_in_dir(&paths).map_err(e)
}

#[tauri::command]
pub async fn move_tracks_preview(
    s: State<'_, AppState>,
    ids: Vec<i64>,
    dest: String,
) -> R<Vec<crate::organize::Move>> {
    crate::organize::plan_to_folder(&s.db, &ids, std::path::Path::new(&dest)).map_err(e)
}

#[tauri::command]
pub async fn move_tracks(
    s: State<'_, AppState>,
    ids: Vec<i64>,
    dest: String,
) -> R<crate::organize::Applied> {
    crate::organize::move_to_folder(&s.db, &s.covers_dir, &ids, std::path::Path::new(&dest)).map_err(e)
}

/// Moves song files to the Recycle Bin or Trash and takes them out of the library.
#[tauri::command]
pub async fn delete_track_files(
    s: State<'_, AppState>,
    ids: Vec<i64>,
) -> R<crate::organize::Deleted> {
    crate::organize::delete_files(&s.db, &ids).map_err(e)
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
    /// The query was an expression ("genre is jazz and year > 1990").
    expression: bool,
}

#[tauri::command]
pub fn search(s: State<AppState>, q: String) -> R<SearchResult> {
    if let Some((filter, args)) = crate::query::parse(&q, crate::db::now_secs()) {
        let (tracks, albums) = s.db.query_tracks(&filter, args).map_err(e)?;
        return Ok(SearchResult {
            tracks,
            albums,
            artists: vec![],
            expression: true,
        });
    }
    let (tracks, albums, artists) = s.db.search(&q).map_err(e)?;
    Ok(SearchResult {
        tracks,
        albums,
        artists,
        expression: false,
    })
}

#[derive(Serialize)]
pub struct BrowseNode {
    value: String,
    count: i64,
}

#[tauri::command]
pub fn browse_children(s: State<AppState>, levels: Vec<String>, path: Vec<String>) -> R<Vec<BrowseNode>> {
    Ok(s.db
        .browse_children(&levels, &path)
        .map_err(e)?
        .into_iter()
        .map(|(value, count)| BrowseNode { value, count })
        .collect())
}

#[tauri::command]
pub fn browse_tracks(s: State<AppState>, levels: Vec<String>, path: Vec<String>) -> R<Vec<Track>> {
    s.db.browse_tracks(&levels, &path).map_err(e)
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

#[tauri::command]
pub fn create_smart_playlist(s: State<AppState>, name: String, rules: crate::rules::Rules) -> R<i64> {
    s.db.create_smart_playlist(&name, &rules).map_err(e)
}

#[tauri::command]
pub fn get_playlist_rules(s: State<AppState>, id: i64) -> R<Option<crate::rules::Rules>> {
    s.db.playlist_rules(id).map_err(e)
}

#[tauri::command]
pub fn set_playlist_rules(s: State<AppState>, id: i64, rules: crate::rules::Rules) -> R<()> {
    s.db.set_playlist_rules(id, &rules).map_err(e)
}

/// Songs the rules would pick, to preview while editing them.
#[tauri::command]
pub fn preview_rules(s: State<AppState>, rules: crate::rules::Rules) -> R<Vec<Track>> {
    s.db.rule_tracks(&rules).map_err(e)
}

#[tauri::command]
pub fn get_bookmarks(s: State<AppState>, track_id: Option<i64>) -> R<Vec<crate::db::Bookmark>> {
    s.db.bookmarks(track_id).map_err(e)
}

#[tauri::command]
pub fn add_bookmark(s: State<AppState>, track_id: i64, position_ms: i64, note: String) -> R<i64> {
    s.db.add_bookmark(track_id, position_ms, &note).map_err(e)
}

#[tauri::command]
pub fn delete_bookmark(s: State<AppState>, id: i64) -> R<()> {
    s.db.delete_bookmark(id).map_err(e)
}

#[tauri::command]
pub fn auto_rate(s: State<AppState>) -> R<usize> {
    s.db.auto_rate().map_err(e)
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

/// Listening statistics between two moments (Unix seconds).
#[tauri::command]
pub async fn get_listening(
    s: State<'_, AppState>,
    from: i64,
    to: i64,
    utc_offset: i64,
) -> R<crate::listening::Listening> {
    crate::listening::listening(&s.db, from, to, utc_offset).map_err(e)
}

/// Extra numbers for the year in music.
#[tauri::command]
pub async fn get_year_extra(s: State<'_, AppState>, from: i64, to: i64, utc_offset: i64) -> R<crate::listening::YearExtra> {
    crate::listening::year_extra(&s.db, from, to, utc_offset).map_err(e)
}

/// Writes a share card (a PNG made by the interface, base64) to the chosen file.
#[tauri::command]
pub async fn save_image(path: String, data: String) -> R<()> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(e)?;
    std::fs::write(path, bytes).map_err(e)
}

/// Puts a PNG (base64) on the clipboard, for web views that can't copy pictures.
#[tauri::command]
pub async fn copy_image(data: String) -> R<()> {
    use base64::Engine;
    static BOARD: std::sync::OnceLock<parking_lot::Mutex<Option<arboard::Clipboard>>> = std::sync::OnceLock::new();
    let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(e)?;
    let img = image::load_from_memory(&bytes).map_err(e)?.to_rgba8();
    let (w, h) = img.dimensions();
    // The clipboard is kept open: on Linux the picture goes away when it closes.
    let board = BOARD.get_or_init(|| parking_lot::Mutex::new(None));
    let mut board = board.lock();
    if board.is_none() {
        *board = Some(arboard::Clipboard::new().map_err(e)?);
    }
    board
        .as_mut()
        .unwrap()
        .set_image(arboard::ImageData { width: w as usize, height: h as usize, bytes: img.into_raw().into() })
        .map_err(e)
}

/// Plays per day over the last `days` days, and listening streaks.
#[tauri::command]
pub async fn get_activity(s: State<'_, AppState>, days: i64, utc_offset: i64) -> R<crate::listening::Activity> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    crate::listening::activity(&s.db, days, now, utc_offset).map_err(e)
}

/// Turns the spectrum on while Now Playing shows it.
#[tauri::command]
pub fn set_spectrum(s: State<AppState>, on: bool) {
    s.player.analyzer.set_on(on);
}

/// The full-screen visualizer is open: send "visual" events.
#[tauri::command]
pub fn set_visualizer(s: State<AppState>, on: bool) {
    s.player.analyzer.set_detail(on);
}

/// Sleep timer in seconds; `None` turns it off.
#[tauri::command]
pub fn set_sleep(s: State<AppState>, secs: Option<u64>) {
    s.player.send(Cmd::Sleep(secs));
}

#[tauri::command]
pub fn set_stop_after(s: State<AppState>, on: bool) {
    s.player.send(Cmd::StopAfter(on));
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
    let Some(path) = s.db.track_path(id).map_err(e)? else {
        return Ok(None);
    };
    let saved = s.data_dir.join("lyrics").join(format!("{id}.lrc"));
    // Reading tags is file I/O: keep it off the main thread.
    tauri::async_runtime::spawn_blocking(move || {
        crate::lyrics::load(std::path::Path::new(&path), Some(&saved))
    })
    .await
    .map_err(e)
}

/// Saves lyrics made or edited in Yorify: as a .lrc next to the song, or in Yorify's own
/// folder when that isn't possible (songs from a CUE sheet, read-only folders).
/// Returns where they went: "file" or "app".
#[tauri::command]
pub async fn save_lyrics(s: State<'_, AppState>, id: i64, text: String) -> R<String> {
    if text.trim().is_empty() {
        return Err("There are no lyrics to save.".into());
    }
    let path = s.db.track_path(id).map_err(e)?.ok_or("Song not found")?;
    let app_copy = s.data_dir.join("lyrics").join(format!("{id}.lrc"));
    if !crate::cue::is_virtual(&path) {
        let song = std::path::Path::new(&path);
        let sidecar = crate::lyrics::sidecar(song).unwrap_or_else(|| song.with_extension("lrc"));
        if std::fs::write(&sidecar, &text).is_ok() {
            // The file next to the song now wins; drop an older copy of Yorify's own.
            let _ = std::fs::remove_file(&app_copy);
            return Ok("file".into());
        }
    }
    std::fs::create_dir_all(app_copy.parent().unwrap()).map_err(e)?;
    std::fs::write(&app_copy, &text).map_err(e)?;
    Ok("app".into())
}

// ---------------- skins ----------------

#[tauri::command]
pub async fn list_skins(s: State<'_, AppState>) -> R<crate::skins::Skins> {
    Ok(crate::skins::list(&s.root_dir.join("skins")))
}

#[tauri::command]
pub fn open_skins_folder(s: State<AppState>, app: AppHandle) -> R<()> {
    use tauri_plugin_opener::OpenerExt;
    let dir = s.root_dir.join("skins");
    std::fs::create_dir_all(&dir).map_err(e)?;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(e)
}

/// Opens the folder with Yorify's log file (yorify.log), to send with a bug report.
#[tauri::command]
pub fn open_log_folder(app: AppHandle) -> R<()> {
    use tauri_plugin_opener::OpenerExt;
    let dir = app.path().app_log_dir().map_err(e)?;
    std::fs::create_dir_all(&dir).map_err(e)?;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(e)
}

// ---------------- scheduler ----------------

#[tauri::command]
pub fn get_schedule(s: State<AppState>) -> Vec<crate::scheduler::Task> {
    s.scheduler.tasks.lock().clone()
}

#[tauri::command]
pub fn set_schedule(s: State<AppState>, tasks: Vec<crate::scheduler::Task>) -> R<Vec<crate::scheduler::Task>> {
    s.scheduler.set(&s.db, tasks).map_err(e)?;
    Ok(s.scheduler.tasks.lock().clone())
}

// ---------------- effects ----------------

#[tauri::command]
pub fn get_fx(s: State<AppState>) -> crate::fx::FxSettings {
    s.player.fx.settings()
}

#[tauri::command]
pub fn set_fx(s: State<AppState>, settings: crate::fx::FxSettings) -> R<()> {
    s.player.fx.set(settings);
    s.player.send(Cmd::FxChanged);
    let json = serde_json::to_string(&s.player.fx.settings()).map_err(e)?;
    s.db.set_setting("fx", &json).map_err(e)
}

// ---------------- equalizer ----------------

#[tauri::command]
pub fn get_correction(s: State<AppState>) -> crate::correction::CorrectionSettings {
    s.player.correction.settings()
}

/// Applies and saves headphone correction and convolution (loads the IR file).
#[tauri::command]
pub async fn set_correction(s: State<'_, AppState>, settings: crate::correction::CorrectionSettings) -> R<()> {
    let c = s.player.correction.clone();
    tauri::async_runtime::spawn_blocking(move || c.set(settings)).await.map_err(e)??;
    let json = serde_json::to_string(&s.player.correction.settings()).map_err(e)?;
    s.db.set_setting("correction", &json).map_err(e)
}

#[derive(Serialize)]
pub struct Parametric {
    pub preamp: f32,
    pub filters: Vec<crate::correction::Filter>,
}

/// The correction curve in dB, for drawing.
#[tauri::command]
pub fn correction_curve(preamp: f32, filters: Vec<crate::correction::Filter>, freqs: Vec<f32>) -> Vec<f32> {
    crate::correction::curve(preamp, &filters, &freqs)
}

/// Reads a parametric EQ file (EqualizerAPO format, as AutoEQ makes them).
#[tauri::command]
pub fn import_parametric(path: String) -> R<Parametric> {
    let text = std::fs::read_to_string(&path).map_err(e)?;
    let (preamp, filters) = crate::correction::parse_parametric(&text)?;
    Ok(Parametric { preamp, filters })
}

/// Every pair of headphones AutoEQ has a profile for.
#[tauri::command]
pub async fn autoeq_list(app: AppHandle) -> R<Vec<crate::correction::Headphone>> {
    let cache = app.path().app_cache_dir().map_err(e)?;
    crate::correction::index(&cache).await
}

#[tauri::command]
pub async fn autoeq_profile(headphone: crate::correction::Headphone) -> R<Parametric> {
    let (preamp, filters) = crate::correction::profile(&headphone).await?;
    Ok(Parametric { preamp, filters })
}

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
    crate::eq::PRESETS
        .iter()
        .map(|(id, gains)| EqPreset { id, gains: *gains })
        .collect()
}

#[tauri::command]
pub fn move_in_queue(s: State<AppState>, from: usize, to: usize) {
    s.player.send(Cmd::Move { from, to });
}

// ---------------- audio output ----------------

#[tauri::command]
pub fn get_audio(s: State<AppState>) -> crate::player::AudioSettings {
    s.audio.lock().clone()
}

#[tauri::command]
pub fn set_audio(s: State<AppState>, settings: crate::player::AudioSettings) -> R<()> {
    let mut a = settings;
    a.rg_preamp = a.rg_preamp.clamp(-12.0, 12.0);
    a.crossfade = a.crossfade.clamp(0.0, 12.0);
    a.speed = if a.speed.is_finite() {
        a.speed.clamp(0.5, 2.0)
    } else {
        1.0
    };
    a.gap_ms = a.gap_ms.min(5000);
    a.output_rate = a.output_rate.filter(|r| [44_100, 48_000, 88_200, 96_000, 176_400, 192_000].contains(r));
    a.balance = if a.balance.is_finite() {
        a.balance.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    *s.audio.lock() = a.clone();
    s.db.set_setting("audio", &serde_json::to_string(&a).map_err(e)?)
        .map_err(e)?;
    s.player.send(Cmd::SetAudio(a));
    Ok(())
}

#[derive(Serialize)]
pub struct Devices {
    devices: Vec<String>,
    default: Option<String>,
    /// Exclusive mode exists only on Windows.
    exclusive_supported: bool,
}

#[tauri::command]
pub async fn list_devices() -> Devices {
    // Enumerating devices can block for a moment; keep it off the main thread.
    tauri::async_runtime::spawn_blocking(|| Devices {
        devices: crate::output::list_devices(),
        default: crate::output::default_device_name(),
        exclusive_supported: cfg!(target_os = "windows"),
    })
    .await
    .unwrap_or(Devices {
        devices: vec![],
        default: None,
        exclusive_supported: false,
    })
}

// ---------------- loudness ----------------

#[tauri::command]
pub fn loudness_pending(s: State<AppState>) -> i64 {
    crate::loudness::pending(&s.db)
}

/// Measures songs without ReplayGain in the background (`loudness-progress`, `loudness-done`).
#[tauri::command]
pub fn analyze_loudness(s: State<AppState>, app: AppHandle) {
    if s.loudness_running.swap(true, Ordering::SeqCst) {
        return;
    }
    s.loudness_cancel.store(false, Ordering::SeqCst);
    let db = s.db.clone();
    let running = s.loudness_running.clone();
    let cancel = s.loudness_cancel.clone();
    std::thread::spawn(move || {
        let app2 = app.clone();
        let progress = move |p: crate::loudness::Progress| {
            let _ = app2.emit("loudness-progress", p);
        };
        let n = crate::loudness::analyze(&db, &cancel, &progress).unwrap_or(0);
        running.store(false, Ordering::SeqCst);
        let _ = app.emit("loudness-done", n);
    });
}

#[tauri::command]
pub fn cancel_loudness(s: State<AppState>) {
    s.loudness_cancel.store(true, Ordering::SeqCst);
}

// ---------------- song analysis (tempo, key, energy) ----------------

#[tauri::command]
pub fn analysis_status(s: State<AppState>) -> crate::analysis::Status {
    crate::analysis::status(&s.db)
}

/// Analyzes songs in the background (`analysis-progress`, `analysis-done`);
/// `all` analyzes every song again.
#[tauri::command]
pub fn start_analysis(app: AppHandle, all: bool) {
    start_analysis_now(&app, all);
}

pub fn start_analysis_now(app: &AppHandle, all: bool) {
    use crate::analysis::{CANCEL, RUNNING};
    if RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    CANCEL.store(false, Ordering::SeqCst);
    let db = app.state::<AppState>().db.clone();
    let app = app.clone();
    std::thread::Builder::new()
        .name("analysis".into())
        .spawn(move || {
            let app2 = app.clone();
            let progress = move |p: crate::analysis::Progress| {
                let _ = app2.emit("analysis-progress", p);
            };
            let n = crate::analysis::run(&db, all, &CANCEL, &progress).unwrap_or(0);
            RUNNING.store(false, Ordering::SeqCst);
            let _ = app.emit("analysis-done", n);
        })
        .ok();
}

#[tauri::command]
pub fn cancel_analysis() {
    crate::analysis::CANCEL.store(true, Ordering::SeqCst);
}

// ---------------- radio and mixes ----------------

/// A radio from one song: the song, then similar ones.
#[tauri::command]
pub async fn song_radio(s: State<'_, AppState>, id: i64) -> R<Vec<i64>> {
    let db = s.db.clone();
    tauri::async_runtime::spawn_blocking(move || crate::radio::song_radio(&db, id))
        .await
        .map_err(e)?
        .map_err(e)
}

#[tauri::command]
pub async fn artist_radio(s: State<'_, AppState>, artist: String) -> R<Vec<i64>> {
    let db = s.db.clone();
    tauri::async_runtime::spawn_blocking(move || crate::radio::artist_radio(&db, &artist))
        .await
        .map_err(e)?
        .map_err(e)
}

/// Today's mixes for Home.
#[tauri::command]
pub async fn get_mixes(s: State<'_, AppState>) -> R<Vec<crate::radio::Mix>> {
    let db = s.db.clone();
    tauri::async_runtime::spawn_blocking(move || crate::radio::mixes(&db))
        .await
        .map_err(e)?
        .map_err(e)
}

// ---------------- converting ----------------

/// Converts songs in the background; reports with "convert-progress" and "convert-done".
#[tauri::command]
pub fn convert_songs(
    s: State<AppState>,
    app: AppHandle,
    ids: Vec<i64>,
    format: crate::convert::Format,
    dest: String,
    pattern: String,
    options: Option<crate::convert::Options>,
) -> R<()> {
    let options = options.unwrap_or_default();
    if options_bad(&options, format) {
        return Err("Write the encoder command with {in} and {out}.".into());
    }
    if s.converting.swap(true, Ordering::SeqCst) {
        return Err("A conversion is already running.".into());
    }
    s.convert_cancel.store(false, Ordering::SeqCst);
    let db = s.db.clone();
    let covers = s.covers_dir.clone();
    let running = s.converting.clone();
    let cancel = s.convert_cancel.clone();
    std::thread::spawn(move || {
        let app2 = app.clone();
        let progress = move |p: crate::convert::Progress| {
            let _ = app2.emit("convert-progress", p);
        };
        let r = crate::convert::convert(
            &db,
            &covers,
            &ids,
            format,
            std::path::Path::new(&dest),
            &pattern,
            &options,
            &cancel,
            &progress,
        );
        running.store(false, Ordering::SeqCst);
        let _ = app.emit("convert-done", r.map_err(|e| e.to_string()));
    });
    Ok(())
}

fn options_bad(o: &crate::convert::Options, f: crate::convert::Format) -> bool {
    f == crate::convert::Format::External && (!o.command.contains("{in}") || !o.command.contains("{out}"))
}

#[tauri::command]
pub fn cancel_convert(s: State<AppState>) {
    s.convert_cancel.store(true, Ordering::SeqCst);
}

#[tauri::command]
pub fn open_folder(app: AppHandle, path: String) -> R<()> {
    use tauri_plugin_opener::OpenerExt;
    app.opener().open_path(path, None::<&str>).map_err(e)
}

// ---------------- browsing ----------------

#[derive(Serialize)]
pub struct Groups {
    genres: Vec<crate::db::Group>,
    decades: Vec<crate::db::Group>,
}

#[tauri::command]
pub fn get_groups(s: State<AppState>) -> R<Groups> {
    Ok(Groups {
        genres: s.db.genres().map_err(e)?,
        decades: s.db.decades().map_err(e)?,
    })
}

#[tauri::command]
pub fn get_group_albums(s: State<AppState>, kind: String, key: String) -> R<Vec<Album>> {
    s.db.albums_where(&kind, &key).map_err(e)
}

#[derive(Serialize)]
pub struct FolderView {
    folders: Vec<crate::db::Group>,
    tracks: Vec<Track>,
}

/// One level of a library folder; `dir` empty lists the library folders themselves.
#[tauri::command]
pub fn get_folder(s: State<AppState>, dir: String) -> R<FolderView> {
    if dir.is_empty() {
        let folders =
            s.db.folders()
                .map_err(e)?
                .into_iter()
                .map(|f| crate::db::Group {
                    key: f,
                    album_count: 0,
                    track_count: 0,
                    cover_album_id: None,
                    covers: vec![],
                    art: None,
                })
                .collect();
        return Ok(FolderView {
            folders,
            tracks: vec![],
        });
    }
    let (mut folders, tracks) = s.db.folder(&dir).map_err(e)?;
    for g in &mut folders {
        g.art = scanner::folder_art(&s.covers_dir, std::path::Path::new(&join_dir(&dir, &g.key)));
    }
    Ok(FolderView { folders, tracks })
}

/// A folder shown as a playlist: a sub-folder of one of the playlist folders.
#[derive(Serialize)]
pub struct FolderPlaylist {
    pub path: String,
    pub name: String,
    /// The playlist folder it comes from.
    pub parent: String,
    pub track_count: i64,
    pub cover_album_id: Option<i64>,
    /// Up to four albums with artwork, for a 2×2 picture.
    pub covers: Vec<i64>,
    /// The folder's own cover picture, if it has one.
    pub art: Option<String>,
}

fn join_dir(dir: &str, name: &str) -> String {
    let sep = if dir.contains('\\') && !dir.contains('/') { '\\' } else { '/' };
    if dir.ends_with(sep) {
        format!("{dir}{name}")
    } else {
        format!("{dir}{sep}{name}")
    }
}

/// The sub-folders of every playlist folder, by name.
#[tauri::command]
pub fn get_folder_playlists(s: State<AppState>) -> R<Vec<FolderPlaylist>> {
    let mut out = vec![];
    for parent in app_settings(&s.db).playlist_folders {
        let (subs, _) = s.db.folder(&parent).map_err(e)?;
        out.extend(subs.into_iter().map(|g| FolderPlaylist {
            art: scanner::folder_art(&s.covers_dir, std::path::Path::new(&join_dir(&parent, &g.key))),
            path: join_dir(&parent, &g.key),
            name: g.key,
            parent: parent.clone(),
            track_count: g.track_count,
            cover_album_id: g.cover_album_id,
            covers: g.covers,
        }));
    }
    out.sort_by_cached_key(|p| p.name.to_lowercase());
    Ok(out)
}

/// Shows (or stops showing) the sub-folders of `path` as playlists.
#[tauri::command]
pub fn set_playlist_folder(s: State<AppState>, app: AppHandle, path: String, on: bool) -> R<()> {
    let mut settings = app_settings(&s.db);
    settings.playlist_folders.retain(|p| p != &path);
    if on {
        settings.playlist_folders.push(path);
        settings.playlist_folders.sort();
    }
    s.db.set_setting("app", &serde_json::to_string(&settings).map_err(e)?)
        .map_err(e)?;
    let _ = app.emit("library-changed", ());
    Ok(())
}

/// Every song in a folder and its sub-folders.
#[tauri::command]
pub fn get_folder_tracks(s: State<AppState>, dir: String) -> R<Vec<Track>> {
    s.db.folder_tracks(&dir).map_err(e)
}

#[tauri::command]
pub fn get_smart_playlist(s: State<AppState>, id: String) -> R<Vec<Track>> {
    s.db.smart_playlist(&id).map_err(e)
}

// ---------------- drag and drop ----------------

#[derive(Serialize)]
pub struct Dropped {
    /// Songs ready to play, in the order they were dropped.
    track_ids: Vec<i64>,
    /// Folders added to the library.
    folders: usize,
}

/// Files and folders dropped on the window: folders join the library; songs are
/// added (if they aren't in it yet) and returned so they can play right away.
#[tauri::command]
pub async fn add_paths(s: State<'_, AppState>, app: AppHandle, paths: Vec<String>) -> R<Dropped> {
    let db = s.db.clone();
    let covers = s.covers_dir.clone();
    let (ids, folders) = tauri::async_runtime::spawn_blocking(move || -> R<(Vec<i64>, usize)> {
        let mut files = vec![];
        let mut folders = 0;
        for p in &paths {
            let path = std::path::Path::new(p);
            if path.is_dir() {
                db.add_folder(p).map_err(e)?;
                folders += 1;
            } else if scanner::is_audio(path) {
                files.push(p.clone());
            }
        }
        let known = db.track_ids_by_paths(&files).map_err(e)?;
        let new: Vec<String> = files
            .iter()
            .zip(&known)
            .filter(|(_, k)| k.is_none())
            .map(|(f, _)| f.clone())
            .collect();
        if !new.is_empty() {
            crate::tags::refresh(&db, &covers, &new, Default::default()).map_err(e)?;
            // Songs outside the library folders are kept as "external" (not removed by scans).
            let roots = db.folders().map_err(e)?;
            let c = db.conn.lock();
            let mut st = c
                .prepare("UPDATE tracks SET external = 1 WHERE path = ?")
                .map_err(e)?;
            for p in &new {
                if !roots.iter().any(|r| std::path::Path::new(p).starts_with(r)) {
                    st.execute([p]).map_err(e)?;
                }
            }
        }
        let ids = db
            .track_ids_by_paths(&files)
            .map_err(e)?
            .into_iter()
            .flatten()
            .collect();
        Ok((ids, folders))
    })
    .await
    .map_err(e)??;
    if folders > 0 {
        crate::watcher::rewatch(&app);
        spawn_scan(&app);
    }
    let _ = app.emit("library-changed", ());
    Ok(Dropped {
        track_ids: ids,
        folders,
    })
}

// ---------------- tag and cover editor ----------------

#[tauri::command]
pub fn get_tag_fields(s: State<AppState>, ids: Vec<i64>) -> R<Vec<crate::tags::TagFields>> {
    crate::tags::fields(&s.db, &ids).map_err(e)
}

/// Writes tags (and optionally a front cover read from `cover_path`) to the songs' files.
#[tauri::command]
pub async fn edit_tags(
    s: State<'_, AppState>,
    app: AppHandle,
    ids: Vec<i64>,
    edit: crate::tags::TagEdit,
    cover_path: Option<String>,
) -> R<crate::tags::EditResult> {
    let db = s.db.clone();
    let covers = s.covers_dir.clone();
    let r = tauri::async_runtime::spawn_blocking(move || {
        let cover = match cover_path {
            Some(p) => Some(std::fs::read(&p).map_err(e)?),
            None => None,
        };
        crate::tags::edit(&db, &covers, &ids, &edit, cover.as_deref()).map_err(e)
    })
    .await
    .map_err(e)??;
    let _ = app.emit("library-changed", ());
    Ok(r)
}

/// Imports likes, listening history and playlists from Spotify or Apple Music files.
#[tauri::command]
pub async fn import_listening(s: State<'_, AppState>, app: AppHandle, paths: Vec<String>) -> R<crate::importer::Summary> {
    let db = s.db.clone();
    let r = tauri::async_runtime::spawn_blocking(move || {
        let (items, skipped) = crate::importer::read_files(&paths);
        let mut sum = crate::importer::apply(&db, &items).map_err(e)?;
        sum.skipped = skipped;
        Ok::<_, String>(sum)
    })
    .await
    .map_err(e)??;
    let _ = app.emit("library-changed", ());
    Ok(r)
}

/// The online part of an artist's page, and the discography marked with what the library has.
#[derive(Serialize)]
pub struct ArtistOnline {
    pub info: crate::artistinfo::ArtistInfo,
    pub discography: Vec<crate::artistinfo::DiscEntry>,
}

#[tauri::command]
pub async fn artist_online(s: State<'_, AppState>, artist: String, refresh: bool) -> R<ArtistOnline> {
    let dir = s.data_dir.join("artists");
    let info = crate::artistinfo::info(&dir, &artist, refresh).await?;
    let discography = crate::artistinfo::discography(&s.db, &artist, &info.releases);
    Ok(ArtistOnline { info, discography })
}

#[tauri::command]
pub fn new_releases(s: State<AppState>) -> Vec<crate::artistinfo::NewRelease> {
    crate::artistinfo::new_releases(&s.db)
}

/// Looks for new releases now (`force`) or when a day has passed; emits `new-releases` with what is new.
#[tauri::command]
pub async fn check_new_releases(s: State<'_, AppState>, app: AppHandle, force: bool) -> R<Vec<crate::artistinfo::NewRelease>> {
    let found = crate::artistinfo::check_new(&s.db, &s.data_dir.join("artists"), force).await?;
    if !found.is_empty() {
        let _ = app.emit("new-releases", &found);
    }
    Ok(found)
}

/// Dismisses a new release from Home.
#[tauri::command]
pub fn dismiss_new_release(s: State<AppState>, id: String) -> R<()> {
    let mut all = crate::artistinfo::new_releases(&s.db);
    all.retain(|r| r.release.id != id);
    s.db.set_setting("new_releases", &serde_json::to_string(&all).map_err(e)?).map_err(e)
}

/// Embeds, removes or saves the artwork of many songs at once.
#[tauri::command]
pub async fn artwork_in_files(
    s: State<'_, AppState>,
    app: AppHandle,
    ids: Vec<i64>,
    action: crate::tags::ArtworkAction,
) -> R<crate::tags::EditResult> {
    let db = s.db.clone();
    let covers = s.covers_dir.clone();
    let r = tauri::async_runtime::spawn_blocking(move || crate::tags::artwork(&db, &covers, &ids, action).map_err(e))
        .await
        .map_err(e)??;
    let _ = app.emit("library-changed", ());
    Ok(r)
}

/// A different edit for each song, as when filling tags from file names.
#[tauri::command]
pub async fn edit_tags_each(
    s: State<'_, AppState>,
    app: AppHandle,
    edits: Vec<(i64, crate::tags::TagEdit)>,
) -> R<crate::tags::EditResult> {
    let db = s.db.clone();
    let covers = s.covers_dir.clone();
    let edits: Vec<_> = edits.into_iter().map(|(id, e)| (id, e, None)).collect();
    let r = tauri::async_runtime::spawn_blocking(move || {
        crate::tags::edit_each(&db, &covers, &edits, true).map_err(e)
    })
    .await
    .map_err(e)??;
    let _ = app.emit("library-changed", ());
    Ok(r)
}

#[tauri::command]
pub fn can_undo_tags() -> bool {
    crate::tags::can_undo()
}

#[tauri::command]
pub async fn undo_tags(s: State<'_, AppState>, app: AppHandle) -> R<crate::tags::EditResult> {
    let db = s.db.clone();
    let covers = s.covers_dir.clone();
    let r = tauri::async_runtime::spawn_blocking(move || crate::tags::undo(&db, &covers).map_err(e))
        .await
        .map_err(e)??;
    let _ = app.emit("library-changed", ());
    Ok(r)
}

#[tauri::command]
pub async fn find_releases(album: String, artist: String) -> R<Vec<crate::online::ReleaseChoice>> {
    crate::online::find_releases(&album, &artist).await
}

#[tauri::command]
pub async fn release_tracks(id: String) -> R<crate::online::ReleaseDetail> {
    crate::online::release(&id).await
}

/// Saves a release's front cover to a temporary file, for the tag editor to write.
#[tauri::command]
pub async fn release_cover(id: String) -> R<String> {
    let bytes = crate::online::release_cover(&id).await?;
    let ext = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) { "png" } else { "jpg" };
    let path = std::env::temp_dir().join(format!("yorify-release-{}.{ext}", id.replace(|c: char| !c.is_ascii_alphanumeric(), "")));
    std::fs::write(&path, bytes).map_err(e)?;
    Ok(path.to_string_lossy().to_string())
}

// ------------------------------------------------------------ audio CDs

#[tauri::command]
pub fn cd_drives() -> Vec<crate::cd::Drive> {
    crate::cd::drives()
}

#[derive(Serialize, Clone)]
pub struct CdTrackInfo {
    pub number: u8,
    pub seconds: f64,
    pub id: i64,
}

#[derive(Serialize, Clone)]
pub struct CdDisc {
    pub device: String,
    pub disc_id: String,
    pub info: crate::cd::DiscInfo,
    /// Whether MusicBrainz knew the disc.
    pub known: bool,
    pub tracks: Vec<CdTrackInfo>,
}

/// Puts the disc's songs in the library (as external songs) with the given names.
fn cd_songs(db: &crate::db::Db, device: &str, toc: &crate::cd::Toc, info: &crate::cd::DiscInfo) -> R<Vec<CdTrackInfo>> {
    let audio = toc.audio();
    let mut metas = vec![];
    for (i, t) in audio.tracks.iter().enumerate() {
        let path = crate::cd::play_path(device, t.number);
        let (title, artist) = info.tracks.get(i).cloned().unwrap_or_else(|| (format!("Track {}", t.number), info.artist.clone()));
        let album_artist = Some(info.artist.clone());
        metas.push(crate::scanner::TrackMeta {
            album_id: crate::scanner::album_key(std::path::Path::new(&path), &info.album, album_artist.as_deref()),
            path,
            mtime: 0,
            size: 0,
            title,
            artist,
            album: info.album.clone(),
            album_artist,
            genre: None,
            year: info.year,
            track_no: Some(t.number as i64),
            disc_no: info.disc,
            duration_ms: (audio.seconds(t.number) * 1000.0) as i64,
            sample_rate: Some(44_100),
            bit_depth: Some(16),
            bitrate: Some(1411),
            channels: Some(2),
            codec: Some("CD".into()),
            rg: [None; 4],
            cue: None,
            stats: (0, 0),
            cuesheet: None,
        });
    }
    crate::scanner::upsert_tracks(db, &metas, crate::db::now_secs(), true).map_err(e)?;
    crate::scanner::rebuild_albums(db).map_err(e)?;
    let paths: Vec<String> = metas.iter().map(|m| m.path.clone()).collect();
    let ids = db.track_ids_by_paths(&paths).map_err(e)?;
    Ok(audio
        .tracks
        .iter()
        .zip(ids)
        .map(|(t, id)| CdTrackInfo { number: t.number, seconds: audio.seconds(t.number), id: id.unwrap_or(0) })
        .collect())
}

/// Reads the disc in a drive, names it from MusicBrainz and puts its songs in the library.
#[tauri::command]
pub async fn cd_open(s: State<'_, AppState>, app: AppHandle, device: String) -> R<CdDisc> {
    let dev = device.clone();
    let toc = tauri::async_runtime::spawn_blocking(move || crate::cd::read_toc(&dev)).await.map_err(e)??;
    if toc.audio().tracks.is_empty() {
        return Err("This disc has no music on it.".into());
    }
    let found = crate::cd::lookup(&toc).await.ok().flatten();
    let known = found.is_some();
    let info = found.unwrap_or_else(|| crate::cd::DiscInfo { album: "Audio CD".into(), artist: "Unknown artist".into(), ..Default::default() });
    let db = s.db.clone();
    let (dev, toc2, info2) = (device.clone(), toc.clone(), info.clone());
    let tracks = tauri::async_runtime::spawn_blocking(move || cd_songs(&db, &dev, &toc2, &info2)).await.map_err(e)??;
    let _ = app.emit("library-changed", ());
    Ok(CdDisc { device, disc_id: crate::cd::disc_id(&toc), info, known, tracks })
}

/// Renames the disc's songs (the user's own names for an unknown disc).
#[tauri::command]
pub async fn cd_rename(s: State<'_, AppState>, app: AppHandle, device: String, info: crate::cd::DiscInfo) -> R<Vec<CdTrackInfo>> {
    let db = s.db.clone();
    let out = tauri::async_runtime::spawn_blocking(move || {
        let toc = crate::cd::read_toc(&device)?;
        cd_songs(&db, &device, &toc, &info)
    })
    .await
    .map_err(e)??;
    let _ = app.emit("library-changed", ());
    Ok(out)
}

#[derive(Serialize, Clone)]
pub struct RipProgress {
    pub track: u8,
    pub done: usize,
    pub total: usize,
    pub fraction: f32,
}

static RIP_CANCEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[tauri::command]
pub fn cd_rip_cancel() {
    RIP_CANCEL.store(true, Ordering::Relaxed);
}

/// Rips the disc to FLAC in folder/Artist/Album, checks each track with AccurateRip,
/// and returns what happened to each track.
#[tauri::command]
pub async fn cd_rip(s: State<'_, AppState>, app: AppHandle, device: String, info: crate::cd::DiscInfo, folder: String) -> R<Vec<crate::cd::RippedTrack>> {
    use crate::cd;
    RIP_CANCEL.store(false, Ordering::Relaxed);
    let offset = app_settings(&s.db).cd_offset;
    let dev = device.clone();
    let toc = tauri::async_runtime::spawn_blocking(move || cd::read_toc(&dev)).await.map_err(e)??;
    // The AccurateRip database for this disc (missing when offline or unknown).
    let ar = cd::fetch_accuraterip(&toc).await.unwrap_or_default();
    let app2 = app.clone();
    let out = tauri::async_runtime::spawn_blocking(move || -> R<Vec<cd::RippedTrack>> {
        let audio = toc.audio();
        let total = audio.tracks.len();
        let dir = std::path::Path::new(&folder).join(cd::safe_name(&info.artist)).join(cd::safe_name(&info.album));
        std::fs::create_dir_all(&dir).map_err(e)?;
        let id = cd::disc_id(&toc);
        let mut done = vec![];
        for (i, t) in audio.tracks.iter().enumerate() {
            let mut progress = |f: f32| {
                let _ = app2.emit("cd-rip", RipProgress { track: t.number, done: i, total, fraction: f });
            };
            let (samples, bad) = cd::read_track(&device, &audio, t.number, offset, &mut progress, &|| RIP_CANCEL.load(Ordering::Relaxed))?;
            let (v1, v2) = cd::accuraterip_crc(&samples, i == 0, i + 1 == total);
            let title = info.tracks.get(i).map(|x| x.0.clone()).unwrap_or_else(|| format!("Track {}", t.number));
            let file = dir.join(format!("{:02} {}.flac", t.number, cd::safe_name(&title)));
            cd::write_flac(&samples, &file, &info, t.number, total, &id)?;
            done.push(cd::RippedTrack {
                number: t.number,
                file: file.to_string_lossy().into(),
                bad_sectors: bad,
                accurate: ar.get(i).and_then(|db| cd::verify(db, v1, v2)),
                crc_v1: v1,
                crc_v2: v2,
            });
        }
        let _ = app2.emit("cd-rip", RipProgress { track: 0, done: total, total, fraction: 1.0 });
        Ok(done)
    })
    .await
    .map_err(e)??;
    // The new files join the library if the folder is one of its folders.
    spawn_scan(&app);
    Ok(out)
}

/// Whether this build has an AcoustID key of its own.
#[tauri::command]
pub fn acoustid_built_in() -> bool {
    crate::acoustid::key("").is_some()
}

/// Identifies a song by its sound (AcoustID); the matches as tag choices.
#[tauri::command]
pub async fn identify_track(s: State<'_, AppState>, id: i64) -> R<Vec<crate::online::TagChoice>> {
    let key = crate::acoustid::key(&app_settings(&s.db).acoustid_key)
        .ok_or("Identifying songs by sound needs an AcoustID key. Add one in Settings.")?;
    let src = s.db.track_source(id).map_err(e)?.ok_or("Song not found")?;
    let (fp, secs) = tauri::async_runtime::spawn_blocking(move || crate::acoustid::fingerprint(&src)).await.map_err(e)??;
    let found = crate::acoustid::lookup(&key, &fp, secs).await?;
    Ok(found.into_iter().map(|(_, c)| c).collect())
}

#[tauri::command]
pub async fn find_tags(title: String, artist: String, album: String) -> R<Vec<crate::online::TagChoice>> {
    crate::online::find_tags(&title, &artist, &album).await
}

#[tauri::command]
pub async fn get_chapters(s: State<'_, AppState>, id: i64) -> R<Vec<crate::chapters::Chapter>> {
    let db = s.db.clone();
    tauri::async_runtime::spawn_blocking(move || crate::chapters::get(&db, id).map_err(e))
        .await
        .map_err(e)?
}

#[tauri::command]
pub fn set_chapters(s: State<AppState>, id: i64, chapters: Vec<crate::chapters::Chapter>) -> R<()> {
    crate::chapters::set(&s.db, id, &chapters).map_err(e)
}

#[tauri::command]
pub async fn find_artwork(
    s: State<'_, AppState>,
    album_id: i64,
) -> R<Vec<crate::online::ArtworkChoice>> {
    let Some((album, _)) = s.db.album(album_id).map_err(e)? else {
        return Ok(vec![]);
    };
    crate::online::find_artwork(&album.title, &album.artist)
        .await
        .inspect_err(|err| eprintln!("artwork search: {err}"))
}

/// Uses an image as an album's artwork: from the online choices (`url`) or a file (`path`).
/// With `save_to_files`, it is also written into each song of the album.
#[tauri::command]
pub async fn set_artwork(
    s: State<'_, AppState>,
    app: AppHandle,
    album_id: i64,
    url: Option<String>,
    path: Option<String>,
    save_to_files: bool,
) -> R<()> {
    let bytes = match (url, path) {
        (Some(u), _) => crate::online::download_image(&u).await?,
        (None, Some(p)) => std::fs::read(&p).map_err(e)?,
        _ => return Err("no image".into()),
    };
    let db = s.db.clone();
    let covers = s.covers_dir.clone();
    tauri::async_runtime::spawn_blocking(move || -> R<()> {
        if save_to_files {
            let ids: Vec<i64> = db
                .album(album_id)
                .map_err(e)?
                .map(|(_, t)| t.iter().map(|t| t.id).collect())
                .unwrap_or_default();
            crate::tags::edit(&db, &covers, &ids, &Default::default(), Some(&bytes)).map_err(e)?;
        }
        scanner::set_album_cover(&db, &covers, album_id, &bytes)
    })
    .await
    .map_err(e)??;
    let _ = app.emit("library-changed", ());
    Ok(())
}

/// Looks up lyrics online (LRCLIB) and keeps them in Yorify's data folder.
#[tauri::command]
pub async fn find_lyrics_online(
    s: State<'_, AppState>,
    id: i64,
) -> R<Option<crate::lyrics::Lyrics>> {
    let Some(t) = s.db.tracks_by_ids(&[id]).map_err(e)?.into_iter().next() else {
        return Ok(None);
    };
    let Some(text) =
        crate::online::find_lyrics(&t.title, &t.artist, &t.album, t.duration_ms as f64 / 1000.0)
            .await?
    else {
        return Ok(None);
    };
    let dir = s.data_dir.join("lyrics");
    std::fs::create_dir_all(&dir).map_err(e)?;
    std::fs::write(dir.join(format!("{id}.lrc")), &text).map_err(e)?;
    Ok(crate::lyrics::parse(&text, "online"))
}

// ---------------- M3U ----------------

#[tauri::command]
pub fn export_playlist(s: State<AppState>, id: i64, path: String) -> R<()> {
    let tracks = s.db.playlist_tracks(id).map_err(e)?;
    let rows: Vec<_> = tracks
        .into_iter()
        .map(|t| crate::m3u::Entry {
            path: t.path,
            artist: t.artist,
            title: t.title,
            album: t.album,
            duration_ms: t.duration_ms,
        })
        .collect();
    crate::m3u::write(std::path::Path::new(&path), &rows).map_err(e)
}

#[derive(Serialize)]
pub struct Imported {
    id: i64,
    found: usize,
    missing: usize,
}

/// Creates a playlist from an M3U file; songs outside the library are added to it.
#[tauri::command]
pub async fn import_playlist(s: State<'_, AppState>, app: AppHandle, path: String) -> R<Imported> {
    let p = std::path::PathBuf::from(&path);
    let files: Vec<String> = crate::m3u::read(&p)
        .map_err(e)?
        .into_iter()
        .map(|f| f.to_string_lossy().to_string())
        .collect();
    let existing: Vec<String> = files
        .iter()
        .filter(|f| std::path::Path::new(f).is_file())
        .cloned()
        .collect();
    let missing = files.len() - existing.len();
    let dropped = add_paths(s.clone(), app.clone(), existing).await?;
    let name = p
        .file_stem()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "Playlist".into());
    let id = s.db.create_playlist(&name).map_err(e)?;
    s.db.add_to_playlist(id, &dropped.track_ids).map_err(e)?;
    Ok(Imported {
        id,
        found: dropped.track_ids.len(),
        missing,
    })
}

// ---------------- Last.fm ----------------

#[tauri::command]
pub fn lastfm_info(s: State<AppState>) -> crate::lastfm::LastfmInfo {
    s.lastfm.info()
}

#[tauri::command]
pub async fn lastfm_begin_auth(s: State<'_, AppState>) -> R<String> {
    s.lastfm.begin_auth().await
}

#[tauri::command]
pub async fn lastfm_complete_auth(s: State<'_, AppState>) -> R<String> {
    s.lastfm.complete_auth().await
}

#[tauri::command]
pub fn lastfm_logout(s: State<AppState>) {
    s.lastfm.logout()
}

// ---------------- app settings ----------------

#[derive(Serialize, serde::Deserialize, Clone, Debug)]
#[serde(default)]
pub struct AppSettings {
    /// Closing the window keeps Yorify playing in the menu bar / tray.
    pub close_to_tray: bool,
    pub global_shortcuts: bool,
    /// Action → key combination ("Ctrl+Alt+KeyP", key names as in KeyboardEvent.code).
    /// System-wide keys work while Yorify is in the background.
    pub global_keys: std::collections::BTreeMap<String, String>,
    /// Keys inside the Yorify window.
    pub app_keys: std::collections::BTreeMap<String, String>,
    /// Decode HDCD songs (found by a file check) through ffmpeg.
    pub hdcd: bool,
    /// Opening the mini player hides the main window; closing it shows it again.
    pub mini_hides_main: bool,
    /// A folder for a weekly backup of the library (None: off).
    pub auto_backup_dir: Option<String>,
    /// Show the song that is playing on your Discord profile.
    pub discord: bool,
    /// The user's own AcoustID application key (for identifying songs by sound).
    pub acoustid_key: String,
    /// The CD drive's read offset in samples, for AccurateRip (see accuraterip.com).
    pub cd_offset: i32,
    /// Download new versions in the background and install them when Yorify quits.
    pub auto_update: bool,
    /// Folders whose sub-folders are shown as playlists in the sidebar.
    pub playlist_folders: Vec<String>,
    /// The user's first name, for the greeting on Home and on share cards.
    pub user_name: String,
    /// A small window in the corner of the screen shows each new song while Yorify is in the background.
    pub popup: bool,
    /// Opened at login: start hidden in the menu bar / tray.
    pub start_in_tray: bool,
    /// The first-run setup was finished or skipped.
    pub onboarded: bool,
    /// Effect settings saved by name (Effects → Save preset).
    pub fx_presets: Vec<FxPreset>,
    /// How long the song popup stays up, in seconds (1–10).
    pub popup_seconds: u32,
    /// Size of the song popup (0.8–1.6).
    pub popup_scale: f64,
    /// How see-through the song popup is (0.3–1, 1 is solid).
    pub popup_opacity: f64,
    /// Where you dragged the song popup (logical x, y); None is the corner.
    pub popup_pos: Option<(f64, f64)>,
    /// Analyze every song's tempo, key and energy in the background (for the radio, mixes and transitions).
    pub analyze_songs: bool,
    /// When the queue ends, keep playing similar songs from the library.
    pub autoplay: bool,
    /// Look up new albums from the artists played most, once a day.
    pub new_releases: bool,
    /// Show a photo, a short biography and the full discography on artist pages.
    pub artist_online: bool,
    /// The bar that slides out from an edge of the screen: "off", "bottom", "left" or "right".
    pub edge_bar: String,
}

#[derive(Serialize, serde::Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct FxPreset {
    pub name: String,
    pub fx: crate::fx::FxSettings,
}

fn keys(pairs: &[(&str, &str)]) -> std::collections::BTreeMap<String, String> {
    pairs.iter().map(|(a, k)| (a.to_string(), k.to_string())).collect()
}

impl Default for AppSettings {
    fn default() -> Self {
        let (m, cmd) = if cfg!(target_os = "macos") { ("Super+Alt", "Super") } else { ("Ctrl+Alt", "Ctrl") };
        AppSettings {
            close_to_tray: true,
            global_shortcuts: true,
            hdcd: true,
            mini_hides_main: true,
            auto_backup_dir: None,
            discord: false,
            acoustid_key: String::new(),
            cd_offset: 0,
            auto_update: true,
            playlist_folders: vec![],
            user_name: String::new(),
            popup: true,
            start_in_tray: true,
            onboarded: false,
            fx_presets: vec![],
            popup_seconds: 5,
            popup_scale: 1.0,
            popup_opacity: 1.0,
            popup_pos: None,
            edge_bar: "off".into(),
            analyze_songs: true,
            autoplay: true,
            new_releases: true,
            artist_online: true,
            global_keys: keys(&[
                ("playPause", &format!("{m}+KeyP")),
                ("next", &format!("{m}+ArrowRight")),
                ("prev", &format!("{m}+ArrowLeft")),
                ("showApp", &format!("{m}+KeyY")),
                ("mini", &format!("{m}+KeyM")),
            ]),
            app_keys: keys(&[
                ("playPause", "Space"),
                ("next", &format!("{cmd}+ArrowRight")),
                ("prev", &format!("{cmd}+ArrowLeft")),
                ("volumeUp", &format!("{cmd}+ArrowUp")),
                ("volumeDown", &format!("{cmd}+ArrowDown")),
                ("seekForward", "Shift+ArrowRight"),
                ("seekBack", "Shift+ArrowLeft"),
                ("search", &format!("{cmd}+KeyF")),
                ("palette", &format!("{cmd}+KeyK")),
            ]),
        }
    }
}

pub fn app_settings(db: &crate::db::Db) -> AppSettings {
    let mut s: AppSettings = db
        .get_setting("app")
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default();
    // Actions added in a newer version get their default key (a removed key is stored as "").
    let d = AppSettings::default();
    for (a, k) in d.app_keys {
        s.app_keys.entry(a).or_insert(k);
    }
    for (a, k) in d.global_keys {
        s.global_keys.entry(a).or_insert(k);
    }
    s
}

#[tauri::command]
pub fn default_app_settings() -> AppSettings {
    AppSettings::default()
}

#[tauri::command]
pub fn get_app_settings(s: State<AppState>) -> AppSettings {
    app_settings(&s.db)
}

#[tauri::command]
pub fn set_app_settings(s: State<AppState>, app: AppHandle, mut settings: AppSettings) -> R<()> {
    // Playlist folders change from the Folders page and the sidebar, never from Settings.
    // The popup's place changes only by dragging it.
    let stored = app_settings(&s.db);
    settings.playlist_folders = stored.playlist_folders;
    settings.popup_pos = stored.popup_pos;
    s.db.set_setting("app", &serde_json::to_string(&settings).map_err(e)?)
        .map_err(e)?;
    crate::ffmpeg::set_hdcd(settings.hdcd);
    crate::radio::set_autoplay(settings.autoplay);
    s.discord.set_enabled(settings.discord);
    crate::edge::apply(&app);
    let failed = crate::tray::register_shortcuts(&app, settings.global_shortcuts, &settings.global_keys);
    if !failed.is_empty() {
        return Err(format!("Another app already uses {}.", failed.join(", ")));
    }
    Ok(())
}

/// The platform, so the interface shows only what applies (exclusive mode is Windows only).
#[tauri::command]
pub fn platform() -> &'static str {
    std::env::consts::OS
}

#[tauri::command]
pub fn move_in_playlist(s: State<AppState>, id: i64, from: usize, to: usize) -> R<()> {
    s.db.move_in_playlist(id, from, to).map_err(e)
}

/// Writes ReplayGain, ratings and play counts from the library into the files.
#[tauri::command]
pub async fn write_stats(
    s: State<'_, AppState>,
    app: AppHandle,
    ids: Vec<i64>,
    what: crate::tags::StatsWrite,
) -> R<crate::tags::EditResult> {
    let db = s.db.clone();
    let covers = s.covers_dir.clone();
    let r = tauri::async_runtime::spawn_blocking(move || crate::tags::write_stats(&db, &covers, &ids, what).map_err(e))
        .await
        .map_err(e)??;
    let _ = app.emit("library-changed", ());
    Ok(r)
}

// ---------------- checking files ----------------

/// Decodes songs in the background to find damaged ones and measure dynamic range.
/// Reports with "check-progress" and "check-done" (a Summary).
#[tauri::command]
pub fn check_files(s: State<AppState>, app: AppHandle, ids: Option<Vec<i64>>) -> R<()> {
    if s.checking.swap(true, Ordering::SeqCst) {
        return Err("A check is already running.".into());
    }
    s.check_cancel.store(false, Ordering::SeqCst);
    let db = s.db.clone();
    let running = s.checking.clone();
    let cancel = s.check_cancel.clone();
    std::thread::spawn(move || {
        let app2 = app.clone();
        let progress = move |p: crate::check::Progress| {
            let _ = app2.emit("check-progress", p);
        };
        let r = crate::check::check(&db, ids, &cancel, &progress).unwrap_or_default();
        running.store(false, Ordering::SeqCst);
        let _ = app.emit("check-done", r);
        let _ = app.emit("library-changed", ());
    });
    Ok(())
}

#[tauri::command]
pub fn cancel_check(s: State<AppState>) {
    s.check_cancel.store(true, Ordering::SeqCst);
}

#[tauri::command]
pub fn file_problems(s: State<AppState>) -> R<Vec<crate::check::Problem>> {
    crate::check::problems(&s.db).map_err(e)
}

/// The seek bar's waveform for a song (see waveform.rs).
#[tauri::command]
pub async fn waveform(s: State<'_, AppState>, id: i64) -> R<Option<Vec<u8>>> {
    let Some(src) = s.db.track_source(id).map_err(e)? else {
        return Ok(None);
    };
    let dir = s.covers_dir.parent().map(|p| p.join("waves")).unwrap_or_else(|| s.covers_dir.join("waves"));
    tauri::async_runtime::spawn_blocking(move || {
        std::panic::catch_unwind(|| crate::waveform::waveform(&src, &dir)).ok().flatten()
    })
    .await
    .map_err(e)
}

/// Whether ffmpeg is installed (for the formats Yorify can't decode itself).
#[tauri::command]
pub fn ffmpeg_found() -> bool {
    crate::ffmpeg::tools().is_some()
}

// ---- Backups ----

/// The interface's own choices (theme, layout…), kept for automatic backups.
#[tauri::command]
pub fn remember_interface(s: State<AppState>, state: std::collections::HashMap<String, String>) -> R<()> {
    s.db.set_setting("interfaceState", &serde_json::to_string(&state).map_err(e)?).map_err(e)
}

/// A name for a new backup file, in local time.
#[tauri::command]
pub fn backup_file_name() -> String {
    crate::backup::file_name()
}

#[tauri::command]
pub async fn create_backup(
    s: State<'_, AppState>,
    path: String,
    interface: std::collections::HashMap<String, String>,
) -> R<crate::backup::Summary> {
    let db = s.db.clone();
    let lyrics = s.data_dir.join("lyrics");
    tauri::async_runtime::spawn_blocking(move || crate::backup::write(&db, &lyrics, interface, std::path::Path::new(&path)))
        .await
        .map_err(e)?
}

#[derive(Serialize)]
pub struct Restored {
    pub summary: crate::backup::Summary,
    /// The interface's choices from the backup, for the window to put back.
    pub interface: std::collections::HashMap<String, String>,
}

#[tauri::command]
pub async fn restore_backup(s: State<'_, AppState>, app: AppHandle, path: String, settings: bool) -> R<Restored> {
    let db = s.db.clone();
    let lyrics = s.data_dir.join("lyrics");
    let (summary, interface) = tauri::async_runtime::spawn_blocking(move || {
        crate::backup::restore(&db, &lyrics, std::path::Path::new(&path), settings)
    })
    .await
    .map_err(e)??;
    if settings {
        // New folders and settings take effect now.
        let a = app_settings(&s.db);
        crate::ffmpeg::set_hdcd(a.hdcd);
        crate::tray::register_shortcuts(&app, a.global_shortcuts, &a.global_keys);
        crate::watcher::rewatch(&app);
    }
    if summary.waiting > 0 || settings {
        spawn_scan(&app);
    }
    Ok(Restored { summary, interface })
}

/// The weekly backup, when it's on and due. Runs in the background at start.
pub fn auto_backup(app: &AppHandle) {
    let s = app.state::<AppState>();
    let Some(dir) = app_settings(&s.db).auto_backup_dir else { return };
    let db = s.db.clone();
    let lyrics = s.data_dir.join("lyrics");
    std::thread::spawn(move || match crate::backup::auto_backup(&db, &lyrics, std::path::Path::new(&dir), 8) {
        Ok(Some(p)) => log::info!("backup written: {}", p.display()),
        Ok(None) => {}
        Err(err) => log::warn!("automatic backup failed: {err}"),
    });
}

// ---- Profiles ----

#[tauri::command]
pub fn get_profiles(s: State<AppState>) -> crate::profiles::Profiles {
    crate::profiles::load(&s.root_dir)
}

#[tauri::command]
pub fn create_profile(s: State<AppState>, name: String) -> R<crate::profiles::Profile> {
    crate::profiles::create(&s.root_dir, &name)
}

#[tauri::command]
pub fn rename_profile(s: State<AppState>, id: String, name: String) -> R<()> {
    crate::profiles::rename(&s.root_dir, &id, &name)
}

#[tauri::command]
pub fn delete_profile(s: State<AppState>, id: String) -> R<()> {
    crate::profiles::delete(&s.root_dir, &id)
}

/// Switches to another profile: Yorify saves the queue and starts again.
#[tauri::command]
pub fn switch_profile(s: State<AppState>, app: AppHandle, id: String) -> R<()> {
    crate::profiles::set_current(&s.root_dir, &id)?;
    s.player.send(crate::player::Cmd::Save);
    // Give the player a moment to write the queue.
    std::thread::sleep(std::time::Duration::from_millis(300));
    app.restart();
}

/// Whether this build can show songs on Discord (it needs an application id).
#[tauri::command]
pub fn discord_available() -> bool {
    crate::discord::available()
}

// ---------------- casting ----------------

/// Chromecast and other Google Cast devices on the network.
#[tauri::command]
pub async fn cast_devices() -> Vec<crate::cast::CastDevice> {
    tauri::async_runtime::spawn_blocking(|| crate::cast::discover(std::time::Duration::from_millis(3500)))
        .await
        .unwrap_or_default()
}

/// Plays on a Cast device from now on, carrying on from the same place.
#[tauri::command]
pub async fn cast_start(s: State<'_, AppState>, device: crate::cast::CastDevice) -> R<()> {
    let db = s.db.clone();
    let cache = s.data_dir.join("cast");
    let covers = s.covers_dir.clone();
    let volume = s.player.shared.lock().state.volume;
    let ctl = tauri::async_runtime::spawn_blocking(move || crate::cast::start(device, db, cache, covers, volume))
        .await
        .map_err(e)??;
    s.player.send(crate::player::Cmd::SetRemote(Some(ctl)));
    Ok(())
}

/// Plays on this computer again.
#[tauri::command]
pub fn cast_stop(s: State<AppState>) {
    s.player.send(crate::player::Cmd::SetRemote(None));
}

// ---- Plugins (other YoRHa Software apps inside Yorify; see plugins.rs) ----

#[tauri::command]
pub fn plugins_list(state: State<AppState>) -> Vec<crate::plugins::PluginInfo> {
    crate::plugins::list(&state.root_dir)
}

#[tauri::command]
pub async fn plugin_latest(id: String) -> Result<crate::plugins::Latest, String> {
    crate::plugins::latest(&id).await
}

#[tauri::command]
pub async fn plugin_install(app: AppHandle, id: String) -> Result<crate::plugins::Manifest, String> {
    let root = app.state::<AppState>().root_dir.clone();
    let version = app.package_info().version.to_string();
    crate::plugins::install(&root, &id, &version).await
}

#[tauri::command]
pub fn plugin_remove(state: State<AppState>, id: String) -> Result<(), String> {
    crate::plugins::remove(&state.root_dir, &id)
}

/// A plugin's GET request, for servers that don't allow requests from a web page.
#[tauri::command]
pub async fn plugin_fetch(
    url: String,
    headers: Option<std::collections::HashMap<String, String>>,
) -> Result<crate::plugins::Fetched, String> {
    crate::plugins::fetch(&url, headers.unwrap_or_default()).await
}

#[tauri::command]
pub async fn plugin_icy(url: String) -> Result<Option<String>, String> {
    crate::plugins::icy_title(&url).await
}

/// A plugin is (or stops being) the one playing: Now Playing and the media keys follow it.
#[tauri::command]
pub fn plugin_live(app: AppHandle, info: Option<crate::media::LiveInfo>) {
    if let Some(m) = app
        .try_state::<std::sync::Arc<std::sync::OnceLock<std::sync::Arc<crate::media::MediaSession>>>>()
        .and_then(|s| s.get().cloned())
    {
        m.set_live(info);
    }
}
