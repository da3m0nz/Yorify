//! Backing up what you've added to your library: ratings, favorites, play counts
//! and history, bookmarks, chapters, lyrics saved in Yorify, playlists, music
//! folders and settings. The music files themselves aren't copied.
//!
//! A backup is a ZIP file holding `backup.json` and `lyrics/<n>.lrc`. Songs are
//! found again by their path, or, when the files have moved (another computer,
//! another drive), by artist, title, album and length. Songs that aren't in the
//! library yet are kept and matched after the next scan.

use crate::db::Db;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;

const FORMAT: u32 = 1;
/// Settings that belong to this computer, not to the library.
const LOCAL_SETTINGS: &[&str] = &["miniPosition", "restorePending", "lastAutoBackup"];
const PENDING: &str = "restorePending";

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct Song {
    pub path: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: i64,
    #[serde(default)]
    pub rating: i64,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub play_count: i64,
    #[serde(default)]
    pub last_played: Option<i64>,
    #[serde(default)]
    pub bookmark_ms: Option<i64>,
    #[serde(default)]
    pub added_at: Option<i64>,
    #[serde(default)]
    pub plays: Vec<i64>,
    #[serde(default)]
    pub bookmarks: Vec<Bookmark>,
    #[serde(default)]
    pub chapters: Vec<Chapter>,
    /// Name of the lyrics file in the backup, for lyrics saved in Yorify.
    #[serde(default)]
    pub lyrics: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Bookmark {
    pub position_ms: i64,
    pub note: String,
    pub created_at: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Chapter {
    pub start_ms: i64,
    pub title: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Playlist {
    pub name: String,
    pub created_at: i64,
    #[serde(default)]
    pub rules: Option<String>,
    /// Positions in `songs`.
    #[serde(default)]
    pub songs: Vec<usize>,
}

#[derive(Serialize, Deserialize, Default, Debug)]
pub struct Backup {
    pub format: u32,
    pub app_version: String,
    pub created_at: i64,
    pub folders: Vec<String>,
    pub settings: HashMap<String, String>,
    /// The interface's own choices (theme, layout…), as the window stores them.
    #[serde(default)]
    pub interface: HashMap<String, String>,
    pub songs: Vec<Song>,
    pub playlists: Vec<Playlist>,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub songs: usize,
    pub playlists: usize,
    /// Songs from the backup found in the library.
    pub matched: usize,
    /// Songs not in the library (yet): matched after the next scan.
    pub waiting: usize,
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn e<T: std::fmt::Display>(err: T) -> String {
    err.to_string()
}

/// Gathers the backup. `lyrics_dir` holds lyrics saved in Yorify (`<track id>.lrc`).
pub fn collect(db: &Db, lyrics_dir: &Path, interface: HashMap<String, String>) -> Result<(Backup, Vec<(String, Vec<u8>)>), String> {
    let conn = db.conn.lock();
    let folders: Vec<String> = conn
        .prepare("SELECT path FROM folders ORDER BY path")
        .and_then(|mut s| s.query_map([], |r| r.get(0))?.collect())
        .map_err(e)?;
    let settings: HashMap<String, String> = conn
        .prepare("SELECT key, value FROM settings")
        .and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>())
        .map_err(e)?;
    let settings = settings.into_iter().filter(|(k, _)| !LOCAL_SETTINGS.contains(&k.as_str())).collect();

    // Only songs that carry something of yours.
    let mut stmt = conn
        .prepare(
            "SELECT id, path, title, artist, album, duration_ms, rating, favorite, play_count,
                    last_played, bookmark_ms, added_at FROM tracks t
             WHERE rating > 0 OR favorite = 1 OR play_count > 0 OR bookmark_ms IS NOT NULL
                OR EXISTS (SELECT 1 FROM plays p WHERE p.track_id = t.id)
                OR EXISTS (SELECT 1 FROM bookmarks b WHERE b.track_id = t.id)
                OR EXISTS (SELECT 1 FROM chapters c WHERE c.track_id = t.id)
                OR EXISTS (SELECT 1 FROM playlist_tracks pt WHERE pt.track_id = t.id)
             ORDER BY id",
        )
        .map_err(e)?;
    let mut ids: Vec<i64> = Vec::new();
    let mut songs: Vec<Song> = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                Song {
                    path: r.get(1)?,
                    title: r.get(2)?,
                    artist: r.get(3)?,
                    album: r.get(4)?,
                    duration_ms: r.get(5)?,
                    rating: r.get(6)?,
                    favorite: r.get::<_, i64>(7)? != 0,
                    play_count: r.get(8)?,
                    last_played: r.get(9)?,
                    bookmark_ms: r.get(10)?,
                    added_at: r.get(11)?,
                    ..Default::default()
                },
            ))
        })
        .map_err(e)?
        .filter_map(|r| r.ok())
        .map(|(id, s)| {
            ids.push(id);
            s
        })
        .collect();
    drop(stmt);

    // Lyrics saved in Yorify, also for songs that carry nothing else.
    let mut files = Vec::new();
    if let Ok(dir) = std::fs::read_dir(lyrics_dir) {
        for entry in dir.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let Some(id) = name.strip_suffix(".lrc").and_then(|n| n.parse::<i64>().ok()) else { continue };
            let i = match ids.iter().position(|&x| x == id) {
                Some(i) => i,
                None => {
                    let song = conn
                        .query_row(
                            "SELECT path, title, artist, album, duration_ms FROM tracks WHERE id = ?1",
                            [id],
                            |r| {
                                Ok(Song {
                                    path: r.get(0)?,
                                    title: r.get(1)?,
                                    artist: r.get(2)?,
                                    album: r.get(3)?,
                                    duration_ms: r.get(4)?,
                                    ..Default::default()
                                })
                            },
                        )
                        .optional()
                        .map_err(e)?;
                    let Some(song) = song else { continue };
                    ids.push(id);
                    songs.push(song);
                    songs.len() - 1
                }
            };
            if let Ok(bytes) = std::fs::read(entry.path()) {
                let file = format!("lyrics/{i}.lrc");
                songs[i].lyrics = Some(file.clone());
                files.push((file, bytes));
            }
        }
    }

    for (i, id) in ids.iter().enumerate() {
        songs[i].plays = conn
            .prepare("SELECT at FROM plays WHERE track_id = ?1 ORDER BY at")
            .and_then(|mut s| s.query_map([id], |r| r.get(0))?.collect())
            .map_err(e)?;
        songs[i].bookmarks = conn
            .prepare("SELECT position_ms, note, created_at FROM bookmarks WHERE track_id = ?1 ORDER BY position_ms")
            .and_then(|mut s| {
                s.query_map([id], |r| Ok(Bookmark { position_ms: r.get(0)?, note: r.get(1)?, created_at: r.get(2)? }))?
                    .collect()
            })
            .map_err(e)?;
        songs[i].chapters = conn
            .prepare("SELECT start_ms, title FROM chapters WHERE track_id = ?1 ORDER BY start_ms")
            .and_then(|mut s| s.query_map([id], |r| Ok(Chapter { start_ms: r.get(0)?, title: r.get(1)? }))?.collect())
            .map_err(e)?;
    }

    let index: HashMap<i64, usize> = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    let mut playlists: Vec<Playlist> = conn
        .prepare("SELECT id, name, created_at, rules FROM playlists ORDER BY id")
        .and_then(|mut s| {
            s.query_map([], |r| {
                Ok((r.get::<_, i64>(0)?, Playlist { name: r.get(1)?, created_at: r.get(2)?, rules: r.get(3)?, songs: vec![] }))
            })?
            .collect::<Result<Vec<_>, _>>()
        })
        .map_err(e)?
        .into_iter()
        .map(|(id, mut p)| {
            p.songs = conn
                .prepare("SELECT track_id FROM playlist_tracks WHERE playlist_id = ?1 ORDER BY pos")
                .and_then(|mut s| s.query_map([id], |r| r.get::<_, i64>(0))?.collect::<Result<Vec<_>, _>>())
                .unwrap_or_default()
                .into_iter()
                .filter_map(|t| index.get(&t).copied())
                .collect();
            p
        })
        .collect();
    playlists.retain(|p| !p.name.is_empty());

    Ok((
        Backup {
            format: FORMAT,
            app_version: env!("CARGO_PKG_VERSION").into(),
            created_at: now(),
            folders,
            settings,
            interface,
            songs,
            playlists,
        },
        files,
    ))
}

/// Writes a backup file.
pub fn write(db: &Db, lyrics_dir: &Path, interface: HashMap<String, String>, out: &Path) -> Result<Summary, String> {
    let (backup, files) = collect(db, lyrics_dir, interface)?;
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir).map_err(e)?;
    }
    // Written beside the target first, so a failed backup never replaces a good one.
    let tmp = out.with_extension("partial");
    let result = (|| -> Result<(), String> {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&tmp).map_err(e)?);
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("backup.json", opts).map_err(e)?;
        zip.write_all(serde_json::to_string_pretty(&backup).map_err(e)?.as_bytes()).map_err(e)?;
        for (name, bytes) in &files {
            zip.start_file(name.as_str(), opts).map_err(e)?;
            zip.write_all(bytes).map_err(e)?;
        }
        zip.finish().map_err(e)?;
        Ok(())
    })();
    if let Err(err) = result {
        let _ = std::fs::remove_file(&tmp);
        return Err(err);
    }
    std::fs::rename(&tmp, out).map_err(e)?;
    Ok(Summary { songs: backup.songs.len(), playlists: backup.playlists.len(), ..Default::default() })
}

/// Reads a backup file.
pub fn read(path: &Path) -> Result<(Backup, HashMap<String, Vec<u8>>), String> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).map_err(e)?).map_err(|_| "This isn't a Yorify backup.".to_string())?;
    let mut json = String::new();
    zip.by_name("backup.json")
        .map_err(|_| "This isn't a Yorify backup.".to_string())?
        .read_to_string(&mut json)
        .map_err(e)?;
    let backup: Backup = serde_json::from_str(&json).map_err(|err| format!("The backup can't be read: {err}"))?;
    if backup.format > FORMAT {
        return Err("This backup is from a newer Yorify. Update Yorify to restore it.".into());
    }
    let mut files = HashMap::new();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(e)?;
        let name = f.name().map(|n| n.to_string()).unwrap_or_default();
        if name.starts_with("lyrics/") && name.ends_with(".lrc") && f.size() < 4 << 20 {
            let mut bytes = Vec::new();
            f.read_to_end(&mut bytes).map_err(e)?;
            files.insert(name, bytes);
        }
    }
    Ok((backup, files))
}

/// Letters and digits only, lower case: "AC/DC" and "ac-dc" match.
fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

/// Finds a song in the library: by path, else by tags and length (within 2 s).
fn find(conn: &rusqlite::Connection, s: &Song) -> Option<i64> {
    if let Ok(Some(id)) = conn.query_row("SELECT id FROM tracks WHERE path = ?1", [&s.path], |r| r.get(0)).optional() {
        return Some(id);
    }
    let mut stmt = conn
        .prepare_cached(
            "SELECT id, artist, album, duration_ms FROM tracks
             WHERE title = ?1 COLLATE NOCASE AND ABS(duration_ms - ?2) <= 2000",
        )
        .ok()?;
    let rows: Vec<(i64, String, String, i64)> = stmt
        .query_map(params![s.title, s.duration_ms], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .ok()?
        .filter_map(|r| r.ok())
        .collect();
    let artist = norm(&s.artist);
    let album = norm(&s.album);
    let same_artist: Vec<_> = rows.iter().filter(|r| norm(&r.1) == artist).collect();
    // The same album first; else the only song by that artist with that title.
    same_artist
        .iter()
        .filter(|r| norm(&r.2) == album)
        .min_by_key(|r| (r.3 - s.duration_ms).abs())
        .or(if same_artist.len() == 1 { same_artist.first() } else { None })
        .map(|r| r.0)
}

/// Puts one song's data on a track. Never lowers what the library already has.
fn apply_song(conn: &rusqlite::Connection, id: i64, s: &Song, lyrics: Option<&[u8]>, lyrics_dir: &Path) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE tracks SET
            rating = CASE WHEN ?2 > 0 THEN ?2 ELSE rating END,
            favorite = MAX(favorite, ?3),
            play_count = MAX(play_count, ?4),
            last_played = CASE WHEN last_played IS NULL OR ?5 > last_played THEN ?5 ELSE last_played END,
            bookmark_ms = COALESCE(?6, bookmark_ms),
            added_at = CASE WHEN ?7 IS NOT NULL AND ?7 < added_at THEN ?7 ELSE added_at END
         WHERE id = ?1",
        params![id, s.rating, s.favorite as i64, s.play_count, s.last_played, s.bookmark_ms, s.added_at],
    )?;
    for at in &s.plays {
        conn.execute(
            "INSERT INTO plays (track_id, at) SELECT ?1, ?2
             WHERE NOT EXISTS (SELECT 1 FROM plays WHERE track_id = ?1 AND at = ?2)",
            params![id, at],
        )?;
    }
    for b in &s.bookmarks {
        conn.execute(
            "INSERT INTO bookmarks (track_id, position_ms, note, created_at) SELECT ?1, ?2, ?3, ?4
             WHERE NOT EXISTS (SELECT 1 FROM bookmarks WHERE track_id = ?1 AND position_ms = ?2)",
            params![id, b.position_ms, b.note, b.created_at],
        )?;
    }
    if !s.chapters.is_empty() {
        conn.execute("DELETE FROM chapters WHERE track_id = ?1", [id])?;
        for c in &s.chapters {
            conn.execute("INSERT INTO chapters (track_id, start_ms, title) VALUES (?1, ?2, ?3)", params![id, c.start_ms, c.title])?;
        }
    }
    if let Some(bytes) = lyrics {
        let _ = std::fs::create_dir_all(lyrics_dir);
        let _ = std::fs::write(lyrics_dir.join(format!("{id}.lrc")), bytes);
    }
    Ok(())
}

/// Songs waiting for a scan, with their lyrics inline.
#[derive(Serialize, Deserialize, Default)]
struct Pending {
    songs: Vec<(Song, Option<String>)>,
}

/// Restores a backup into the library: data on the songs found, playlists
/// (replacing the songs of one with the same name), folders and settings.
/// Settings and folders are restored only when `settings` is true.
pub fn restore(db: &Db, lyrics_dir: &Path, path: &Path, settings: bool) -> Result<(Summary, HashMap<String, String>), String> {
    let (backup, files) = read(path)?;
    let mut ids: Vec<Option<i64>> = Vec::with_capacity(backup.songs.len());
    let mut pending = Pending::default();
    {
        let mut conn = db.conn.lock();
        let tx = conn.transaction().map_err(e)?;
        if settings {
            for f in &backup.folders {
                tx.execute("INSERT OR IGNORE INTO folders (path) VALUES (?1)", [f]).map_err(e)?;
            }
            for (k, v) in &backup.settings {
                if !LOCAL_SETTINGS.contains(&k.as_str()) {
                    tx.execute("INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)", params![k, v]).map_err(e)?;
                }
            }
        }
        for s in &backup.songs {
            let lyrics = s.lyrics.as_ref().and_then(|f| files.get(f));
            let id = find(&tx, s);
            match id {
                Some(id) => apply_song(&tx, id, s, lyrics.map(|v| v.as_slice()), lyrics_dir).map_err(e)?,
                None => pending.songs.push((s.clone(), lyrics.map(|b| String::from_utf8_lossy(b).into_owned()))),
            }
            ids.push(id);
        }
        for p in &backup.playlists {
            let existing: Option<i64> =
                tx.query_row("SELECT id FROM playlists WHERE name = ?1", [&p.name], |r| r.get(0)).optional().map_err(e)?;
            let pid = match existing {
                Some(id) => {
                    tx.execute("UPDATE playlists SET rules = ?2 WHERE id = ?1", params![id, p.rules]).map_err(e)?;
                    id
                }
                None => {
                    tx.execute("INSERT INTO playlists (name, created_at, rules) VALUES (?1, ?2, ?3)", params![p.name, p.created_at, p.rules])
                        .map_err(e)?;
                    tx.last_insert_rowid()
                }
            };
            if p.rules.is_none() {
                tx.execute("DELETE FROM playlist_tracks WHERE playlist_id = ?1", [pid]).map_err(e)?;
                let mut pos = 0;
                for &i in &p.songs {
                    if let Some(Some(tid)) = ids.get(i) {
                        tx.execute("INSERT INTO playlist_tracks (playlist_id, track_id, pos) VALUES (?1, ?2, ?3)", params![pid, tid, pos])
                            .map_err(e)?;
                        pos += 1;
                    }
                }
            }
        }
        // Playlists with songs still missing are completed after the next scan.
        let missing_lists: Vec<&Playlist> =
            backup.playlists.iter().filter(|p| p.rules.is_none() && p.songs.iter().any(|&i| ids.get(i) == Some(&None))).collect();
        let payload = if pending.songs.is_empty() {
            None
        } else {
            Some(serde_json::json!({
                "songs": pending.songs,
                "playlists": missing_lists.iter().map(|p| serde_json::json!({
                    "name": p.name,
                    "songs": p.songs.iter().map(|&i| backup.songs.get(i).cloned()).collect::<Vec<_>>(),
                })).collect::<Vec<_>>(),
            }))
        };
        match payload {
            Some(v) => tx
                .execute("INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)", params![PENDING, v.to_string()])
                .map_err(e)?,
            None => tx.execute("DELETE FROM settings WHERE key = ?1", [PENDING]).map_err(e)?,
        };
        tx.commit().map_err(e)?;
    }
    let matched = ids.iter().filter(|i| i.is_some()).count();
    Ok((
        Summary {
            songs: backup.songs.len(),
            playlists: backup.playlists.len(),
            matched,
            waiting: backup.songs.len() - matched,
        },
        backup.interface,
    ))
}

/// After a scan: songs from a restored backup that have appeared since.
/// Returns how many were found.
pub fn apply_pending(db: &Db, lyrics_dir: &Path) -> usize {
    let Some(raw) = db.get_setting(PENDING) else { return 0 };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else { return 0 };
    let songs: Vec<(Song, Option<String>)> = serde_json::from_value(v["songs"].clone()).unwrap_or_default();
    let lists: Vec<(String, Vec<Option<Song>>)> = v["playlists"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|p| {
                    (
                        p["name"].as_str().unwrap_or_default().to_string(),
                        serde_json::from_value(p["songs"].clone()).unwrap_or_default(),
                    )
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let mut conn = db.conn.lock();
    let Ok(tx) = conn.transaction() else { return 0 };
    let mut found = 0;
    let mut still: Vec<(Song, Option<String>)> = Vec::new();
    for (s, lyrics) in songs {
        match find(&tx, &s) {
            Some(id) => {
                if apply_song(&tx, id, &s, lyrics.as_deref().map(str::as_bytes), lyrics_dir).is_ok() {
                    found += 1;
                }
            }
            None => still.push((s, lyrics)),
        }
    }
    if found > 0 {
        // Rebuild those playlists in their saved order, with every song now found.
        for (name, list) in &lists {
            let Ok(Some(pid)) = tx.query_row("SELECT id FROM playlists WHERE name = ?1", [name], |r| r.get::<_, i64>(0)).optional() else {
                continue;
            };
            let ids: Vec<i64> = list.iter().flatten().filter_map(|s| find(&tx, s)).collect();
            let _ = tx.execute("DELETE FROM playlist_tracks WHERE playlist_id = ?1", [pid]);
            for (pos, tid) in ids.iter().enumerate() {
                let _ = tx.execute(
                    "INSERT INTO playlist_tracks (playlist_id, track_id, pos) VALUES (?1, ?2, ?3)",
                    params![pid, tid, pos as i64],
                );
            }
        }
    }
    let _ = if still.is_empty() {
        tx.execute("DELETE FROM settings WHERE key = ?1", [PENDING])
    } else {
        let v = serde_json::json!({ "songs": still, "playlists": v["playlists"] });
        tx.execute("INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)", params![PENDING, v.to_string()])
    };
    let _ = tx.commit();
    found
}

/// Automatic backups: one a week into `dir`, keeping the newest `keep`.
pub fn auto_backup(db: &Db, lyrics_dir: &Path, dir: &Path, keep: usize) -> Result<Option<std::path::PathBuf>, String> {
    let last: i64 = db.get_setting("lastAutoBackup").and_then(|v| v.parse().ok()).unwrap_or(0);
    if now() - last < 7 * 24 * 3600 {
        return Ok(None);
    }
    let interface: HashMap<String, String> =
        db.get_setting("interfaceState").and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default();
    let out = dir.join(file_name());
    write(db, lyrics_dir, interface, &out)?;
    db.set_setting("lastAutoBackup", &now().to_string()).map_err(e)?;
    // Oldest first, by name (the names hold the date).
    let mut old: Vec<_> = std::fs::read_dir(dir)
        .map_err(e)?
        .flatten()
        .map(|f| f.path())
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("Yorify backup ")) && p.extension().is_some_and(|x| x == "zip"))
        .collect();
    old.sort();
    while old.len() > keep {
        let _ = std::fs::remove_file(old.remove(0));
    }
    Ok(Some(out))
}

/// "Yorify backup 2026-12-07 1430.zip", in local time.
pub fn file_name() -> String {
    chrono::Local::now().format("Yorify backup %Y-%m-%d %H%M.zip").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_loosely() {
        assert_eq!(norm("AC/DC"), norm("ac-dc"));
        assert_eq!(norm("بیداد"), "بیداد");
    }
}
