pub mod acoustid;
pub mod backup;
pub mod cd;
mod commands;
pub mod convert;
pub mod chapters;
pub mod check;
pub mod container;
pub mod cue;
pub mod db;
pub mod decoder;
pub mod discord;
pub mod correction;
pub mod eq;
pub mod ffmpeg;
pub mod fx;
pub mod lastfm;
pub mod listening;
pub mod loudness;
pub mod lyrics;
pub mod m3u;
mod media;
pub mod online;
pub mod organize;
pub mod output;
pub mod player;
pub mod profiles;
pub mod query;
pub mod rules;
pub mod sacd;
pub mod scanner;
pub mod scheduler;
pub mod skins;
pub mod spectrum;
pub mod stereo;
pub mod tags;
mod taskbar;
pub mod tempo;
mod tray;
mod updates;
mod startup;
mod analysis;
mod radio;
mod importer;
mod artistinfo;
mod edge;
mod popup;
mod cast;
pub mod plugins;
mod cli;
mod wake;
mod watcher;
pub mod waveform;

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
    /// The profile's folder: its library, artwork and lyrics.
    pub data_dir: PathBuf,
    /// The app's own folder: skins and the list of profiles.
    pub root_dir: PathBuf,
    pub discord: Arc<discord::Presence>,
    pub scanning: Arc<AtomicBool>,
    pub scan_again: Arc<AtomicBool>,
    pub watcher: watcher::LibraryWatcher,
    pub loudness_running: Arc<AtomicBool>,
    pub loudness_cancel: Arc<AtomicBool>,
    pub checking: Arc<AtomicBool>,
    pub check_cancel: Arc<AtomicBool>,
    pub converting: Arc<AtomicBool>,
    pub convert_cancel: Arc<AtomicBool>,
    pub eq: Arc<eq::Equalizer>,
    pub audio: parking_lot::Mutex<player::AudioSettings>,
    pub lastfm: Arc<lastfm::Lastfm>,
    pub scheduler: Arc<scheduler::Scheduler>,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Write errors in the code to the log as well as to the console.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        log::error!("{} panicked: {info}", thread.name().unwrap_or("a thread"));
        default_hook(info);
    }));
    tauri::Builder::default()
        // A second launch brings the running Yorify forward instead of opening another.
        // Its arguments (--next, --play-pause, paths…) are carried out there (cli.rs).
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            cli::run(app, args.get(1..).unwrap_or(&[]), true)
        }))
        // A log file (yorify.log in the app's log folder) to find out what went wrong.
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .clear_targets()
                .target(tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Stdout))
                .target(tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::LogDir {
                    file_name: Some("yorify".into()),
                }))
                .max_file_size(2_000_000)
                .rotation_strategy(tauri_plugin_log::RotationStrategy::KeepOne)
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(startup::plugin())
        .plugin(tray::shortcuts_plugin())
        // Album artwork is served from the thumbnail cache as cover://localhost/<album id>.
        .register_asynchronous_uri_scheme_protocol("cover", |ctx, req, responder| {
            let dir = ctx.app_handle().state::<AppState>().covers_dir.clone();
            let id = req.uri().path().trim_start_matches('/').to_string();
            std::thread::spawn(move || {
                // "f/<name>" is a folder's own picture (scanner::folder_art); a number is an album.
                let file = match id.strip_prefix("f/") {
                    Some(key) if !key.is_empty() && key.chars().all(|c| c.is_ascii_hexdigit()) => {
                        Some(dir.join("folders").join(format!("{key}.jpg")))
                    }
                    Some(_) => None,
                    None => id.parse::<i64>().ok().map(|id| scanner::cover_path(&dir, id)),
                };
                let resp = file
                    .and_then(|f| std::fs::read(f).ok())
                    .map(|bytes| {
                        Response::builder()
                            .header(header::CONTENT_TYPE, "image/jpeg")
                            // Share cards draw the artwork on a canvas, which needs this to save it.
                            .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                            // Artwork can be replaced (editor, online), so the browser revalidates.
                            .header(header::CACHE_CONTROL, "no-cache")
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
        // Plugins (other YoRHa Software apps) are served as plugin://localhost/<id>/<file>,
        // an origin of their own with no access to Yorify's commands (see plugins.rs).
        .register_asynchronous_uri_scheme_protocol("plugin", |ctx, req, responder| {
            let root = ctx.app_handle().path().app_data_dir().unwrap_or_default();
            let path = req.uri().path().to_string();
            std::thread::spawn(move || {
                let resp = match plugins::serve(&root, &path) {
                    Some((bytes, mime)) => {
                        let mut b = Response::builder()
                            .header(header::CONTENT_TYPE, mime)
                            .header(header::CACHE_CONTROL, "no-cache");
                        if mime.starts_with("text/html") {
                            b = b.header("Content-Security-Policy", plugins::PLUGIN_CSP);
                        }
                        b.body(bytes).unwrap()
                    }
                    None => Response::builder()
                        .status(StatusCode::NOT_FOUND)
                        .body(Vec::new())
                        .unwrap(),
                };
                responder.respond(resp);
            });
        })
        .setup(|app| {
            let root = app.path().app_data_dir()?;
            std::fs::create_dir_all(&root)?;
            let data = profiles::current_dir(&root);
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
            let audio: player::AudioSettings = db
                .get_setting("audio")
                .and_then(|v| serde_json::from_str(&v).ok())
                .unwrap_or_default();
            let resume: Option<player::Resume> = db
                .get_setting("resume")
                .and_then(|v| serde_json::from_str(&v).ok());
            let lastfm = lastfm::Lastfm::new(db.clone());

            // The media session needs the player's command channel, and the player
            // reports to the media session: connect them through a OnceLock.
            let session: Arc<OnceLock<Arc<media::MediaSession>>> = Arc::new(OnceLock::new());
            let handle = app.handle().clone();
            let session2 = session.clone();
            let scrobbler = lastfm.clone();
            let presence = discord::Presence::start(db.clone(), commands::app_settings(&db).discord);
            let presence2 = presence.clone();
            let player = Player::spawn(
                db.clone(),
                equalizer.clone(),
                volume,
                audio.clone(),
                resume,
                move |state| {
                    let _ = handle.emit("player", state);
                    popup::on_state(&handle, state);
                    if let Some(m) = session2.get() {
                        m.update(state);
                    }
                    scrobbler.on_state(state);
                    presence2.on_state(state);
                },
            );
            // Headphone correction and convolution as last saved.
            if let Some(c) = db
                .get_setting("correction")
                .and_then(|v| serde_json::from_str::<correction::CorrectionSettings>(&v).ok())
            {
                let corr = player.correction.clone();
                std::thread::spawn(move || {
                    if corr.set(c.clone()).is_err() {
                        log::warn!("impulse response not found: {}", c.ir_path);
                        let _ = corr.set(correction::CorrectionSettings { convolution_on: false, ..c });
                    }
                });
            }
            // Saved sound effects.
            if let Some(fx) = db.get_setting("fx").and_then(|v| serde_json::from_str::<fx::FxSettings>(&v).ok()) {
                player.fx.set(fx);
                player.send(player::Cmd::FxChanged);
            }
            // The spectrum in Now Playing.
            let spectrum_handle = app.handle().clone();
            player.analyzer.clone().run(move |bands, visual| {
                let _ = spectrum_handle.emit("spectrum", bands);
                if let Some(v) = visual {
                    let _ = spectrum_handle.emit("visual", v);
                }
            });
            let _ = session.set(media::MediaSession::start(
                app.handle(),
                db.clone(),
                covers_dir.clone(),
                player.sender(),
            ));
            app.manage(session.clone());
            let settings = commands::app_settings(&db);
            ffmpeg::set_hdcd(settings.hdcd);
            radio::set_autoplay(settings.autoplay);
            if settings.new_releases {
                // A minute after start, once a day: new albums from the artists played most.
                let h = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    tauri::async_runtime::spawn_blocking(|| std::thread::sleep(std::time::Duration::from_secs(60))).await.ok();
                    let s = h.state::<AppState>();
                    let _ = commands::check_new_releases(s, h.clone(), false).await;
                });
            }
            let converting = Arc::new(AtomicBool::new(false));
            let schedule = scheduler::Scheduler::load(&db);
            scheduler::start(
                app.handle().clone(),
                schedule.clone(),
                db.clone(),
                player.sender(),
                player.shared.clone(),
                converting.clone(),
            );
            app.manage(AppState {
                db,
                player,
                covers_dir,
                data_dir: data.clone(),
                root_dir: root.clone(),
                scanning: Arc::new(AtomicBool::new(false)),
                scan_again: Arc::new(AtomicBool::new(false)),
                watcher: watcher::LibraryWatcher::default(),
                loudness_running: Arc::new(AtomicBool::new(false)),
                loudness_cancel: Arc::new(AtomicBool::new(false)),
                checking: Arc::new(AtomicBool::new(false)),
                check_cancel: Arc::new(AtomicBool::new(false)),
                converting,
                convert_cancel: Arc::new(AtomicBool::new(false)),
                eq: equalizer,
                audio: parking_lot::Mutex::new(audio),
                lastfm,
                scheduler: schedule,
                discord: presence,
            });
            watcher::rewatch(app.handle());
            taskbar::install(app.handle());
            let has_tray = match tray::create(app.handle()) {
                Ok(()) => true,
                Err(e) => {
                    log::warn!("tray icon: {e}");
                    false
                }
            };
            startup::show_window(app.handle(), settings.start_in_tray, has_tray);
            edge::apply(app.handle());
            // Songs or folders given on the command line ("Open with Yorify").
            let args: Vec<String> = std::env::args().skip(1).collect();
            cli::run(app.handle(), &args, false);
            tray::register_shortcuts(app.handle(), settings.global_shortcuts, &settings.global_keys);
            commands::auto_backup(app.handle());
            updates::start(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() != "main" {
                    return;
                }
                let state = window.state::<AppState>();
                // Remember the queue and position.
                state.player.send(player::Cmd::Save);
                // Keep playing in the menu bar / tray instead of quitting.
                if commands::app_settings(&state.db).close_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            cli::take_cli_paths,
            commands::remember_interface,
            startup::autostart_enabled,
            commands::get_activity,
            commands::save_image,
            commands::cast_devices,
            commands::cast_start,
            commands::cast_stop,
            startup::set_autostart,
            popup::popup_hide,
            popup::popup_hold,
            popup::popup_save_pos,
            popup::popup_preview,
            popup::popup_reset,
            commands::analysis_status,
            commands::song_radio,
            commands::artist_radio,
            commands::get_mixes,
            commands::artwork_in_files,
            commands::import_listening,
            commands::get_year_extra,
            commands::artist_online,
            commands::new_releases,
            commands::check_new_releases,
            commands::dismiss_new_release,
            commands::start_analysis,
            commands::cancel_analysis,
            edge::edge_open,
            edge::edge_open_app,
            edge::edge_mode,
            commands::set_visualizer,
            commands::discord_available,
            commands::get_profiles,
            commands::create_profile,
            commands::rename_profile,
            commands::delete_profile,
            commands::switch_profile,
            commands::backup_file_name,
            commands::create_backup,
            commands::restore_backup,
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
            commands::cd_drives,
            commands::cd_open,
            commands::cd_rename,
            commands::cd_rip,
            commands::cd_rip_cancel,
            commands::acoustid_built_in,
            commands::identify_track,
            commands::get_correction,
            commands::set_correction,
            commands::correction_curve,
            commands::import_parametric,
            commands::autoeq_list,
            commands::autoeq_profile,
            commands::set_eq,
            commands::eq_presets,
            commands::move_in_queue,
            commands::get_audio,
            commands::set_audio,
            commands::list_devices,
            commands::analyze_loudness,
            commands::cancel_loudness,
            commands::loudness_pending,
            commands::get_groups,
            commands::get_group_albums,
            commands::get_folder,
            commands::get_smart_playlist,
            commands::get_folder_playlists,
            commands::set_playlist_folder,
            commands::get_folder_tracks,
            updates::update_ready,
            updates::install_update_now,
            commands::add_paths,
            commands::get_tag_fields,
            commands::edit_tags,
            commands::find_artwork,
            commands::set_artwork,
            commands::find_lyrics_online,
            commands::export_playlist,
            commands::import_playlist,
            commands::lastfm_info,
            commands::lastfm_begin_auth,
            commands::lastfm_complete_auth,
            commands::lastfm_logout,
            commands::get_app_settings,
            commands::default_app_settings,
            commands::set_app_settings,
            commands::platform,
            commands::move_in_playlist,
            commands::get_formats,
            commands::set_sleep,
            commands::get_listening,
            commands::get_fx,
            commands::get_schedule,
            commands::set_schedule,
            commands::edit_tags_each,
            commands::can_undo_tags,
            commands::undo_tags,
            commands::write_stats,
            commands::check_files,
            commands::waveform,
            commands::ffmpeg_found,
            commands::cancel_check,
            commands::file_problems,
            commands::find_tags,
            commands::find_releases,
            commands::release_tracks,
            commands::release_cover,
            commands::get_chapters,
            commands::set_chapters,
            commands::create_smart_playlist,
            commands::get_playlist_rules,
            commands::set_playlist_rules,
            commands::preview_rules,
            commands::get_bookmarks,
            commands::add_bookmark,
            commands::delete_bookmark,
            commands::auto_rate,
            commands::set_fx,
            commands::save_lyrics,
            commands::convert_songs,
            commands::cancel_convert,
            commands::open_folder,
            commands::list_skins,
            commands::open_skins_folder,
            commands::open_log_folder,
            commands::browse_children,
            commands::browse_tracks,
            commands::set_spectrum,
            commands::set_stop_after,
            commands::set_rating,
            commands::find_duplicates,
            commands::find_missing,
            commands::remove_tracks,
            commands::reveal_tracks,
            commands::move_tracks_preview,
            commands::move_tracks,
            commands::delete_track_files,
            commands::plugins_list,
            commands::plugin_latest,
            commands::plugin_install,
            commands::plugin_remove,
            commands::plugin_fetch,
            commands::plugin_icy,
            commands::plugin_live,
            commands::copy_image,
            commands::organize_preview,
            commands::organize_apply,
            tray::update_tray,
            tray::toggle_mini_player,
            tray::show_main_window,
            tray::set_mini_mode,
            tray::get_mini_mode,
            tray::expand_mini,
        ])
        .build(tauri::generate_context!())
        .expect("error while running Yorify")
        .run(|app, event| {
            // macOS: clicking the Dock icon brings the hidden window back.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                tray::show_main(app);
            }
            if let tauri::RunEvent::ExitRequested { .. } = event {
                app.state::<AppState>().player.send(player::Cmd::Save);
            }
            // A downloaded update is installed as Yorify quits.
            if let tauri::RunEvent::Exit = event {
                updates::install_on_exit();
            }
        });
}
