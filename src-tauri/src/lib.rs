mod commands;
pub mod db;
pub mod decoder;
pub mod eq;
pub mod lyrics;
mod media;
pub mod player;
pub mod scanner;

use db::Db;
use player::Player;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, OnceLock};
use tauri::http::{header, Response, StatusCode};
use tauri::{Emitter, Manager};

pub struct AppState {
    pub db: Arc<Db>,
    pub player: Player,
    pub covers_dir: PathBuf,
    pub scanning: Arc<AtomicBool>,
    pub eq: Arc<eq::Equalizer>,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        // Album artwork is served from the thumbnail cache as cover://localhost/<album id>.
        .register_asynchronous_uri_scheme_protocol("cover", |ctx, req, responder| {
            let dir = ctx.app_handle().state::<AppState>().covers_dir.clone();
            let id = req.uri().path().trim_start_matches('/').to_string();
            std::thread::spawn(move || {
                let resp = id
                    .parse::<i64>()
                    .ok()
                    .and_then(|id| std::fs::read(scanner::cover_path(&dir, id)).ok())
                    .map(|bytes| {
                        Response::builder()
                            .header(header::CONTENT_TYPE, "image/jpeg")
                            .header(header::CACHE_CONTROL, "max-age=31536000, immutable")
                            .body(bytes)
                            .unwrap()
                    })
                    .unwrap_or_else(|| {
                        Response::builder()
                            .status(StatusCode::NOT_FOUND)
                            .body(Vec::new())
                            .unwrap()
                    });
                responder.respond(resp);
            });
        })
        .setup(|app| {
            let data = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data)?;
            let db = Arc::new(Db::open(&data.join("library.db"))?);
            let volume = db
                .get_setting("volume")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.8);
            let eq_settings = db
                .get_setting("eq")
                .and_then(|v| serde_json::from_str::<eq::EqSettings>(&v).ok())
                .unwrap_or_default();
            let equalizer = eq::Equalizer::new(eq_settings);
            let covers_dir = data.join("covers");

            // The media session needs the player's command channel, and the player
            // reports to the media session: connect them through a OnceLock.
            let session: Arc<OnceLock<Arc<media::MediaSession>>> = Arc::new(OnceLock::new());
            let handle = app.handle().clone();
            let session2 = session.clone();
            let player = Player::spawn(db.clone(), equalizer.clone(), volume, move |state| {
                let _ = handle.emit("player", state);
                if let Some(m) = session2.get() {
                    m.update(state);
                }
            });
            let _ = session.set(media::MediaSession::start(
                app.handle(),
                db.clone(),
                covers_dir.clone(),
                player.sender(),
            ));
            app.manage(AppState {
                db,
                player,
                covers_dir,
                scanning: Arc::new(AtomicBool::new(false)),
                eq: equalizer,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::library_stats,
            commands::get_folders,
            commands::add_folder,
            commands::remove_folder,
            commands::is_scanning,
            commands::start_scan,
            commands::get_home,
            commands::get_albums,
            commands::get_album,
            commands::get_artists,
            commands::get_artist,
            commands::get_track_count,
            commands::get_tracks_page,
            commands::get_track_ids,
            commands::get_tracks,
            commands::search,
            commands::get_favorites,
            commands::set_favorite,
            commands::get_playlists,
            commands::create_playlist,
            commands::rename_playlist,
            commands::delete_playlist,
            commands::add_to_playlist,
            commands::remove_from_playlist,
            commands::get_playlist_tracks,
            commands::play,
            commands::toggle,
            commands::next,
            commands::prev,
            commands::seek,
            commands::set_volume,
            commands::set_shuffle,
            commands::set_repeat,
            commands::jump_to,
            commands::enqueue,
            commands::remove_from_queue,
            commands::clear_upcoming,
            commands::player_state,
            commands::get_queue,
            commands::get_lyrics,
            commands::get_eq,
            commands::set_eq,
            commands::eq_presets,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Yorify");
}
