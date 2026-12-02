//! Editing tags and cover art in the music files themselves.
//!
//! For every field: `None` keeps what each file has (so several songs can be
//! edited at once), an empty string removes the field, anything else sets it.
//! After writing, the songs are read again so the library shows the change.

use crate::db::Db;
use crate::scanner;
use lofty::config::WriteOptions;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey, Tag};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;

#[derive(Deserialize, Debug, Default, Clone)]
pub struct TagEdit {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub year: Option<String>,
    pub track: Option<String>,
    pub disc: Option<String>,
}

/// What the tag editor shows for one song.
#[derive(Serialize, Debug)]
pub struct TagFields {
    pub id: i64,
    pub path: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub year: Option<i64>,
    pub track: Option<i64>,
    pub disc: Option<i64>,
    /// DSD files can't be edited (their tags are read-only in Yorify).
    pub editable: bool,
}

pub fn fields(db: &Db, ids: &[i64]) -> rusqlite::Result<Vec<TagFields>> {
    let c = db.conn.lock();
    let mut st = c.prepare_cached(
        "SELECT id, path, title, artist, album, album_artist, genre, year, track_no, disc_no FROM tracks WHERE id = ?",
    )?;
    let mut out = vec![];
    for id in ids {
        if let Ok(f) = st.query_row([id], |r| {
            let path: String = r.get(1)?;
            let ext = Path::new(&path)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            Ok(TagFields {
                id: r.get(0)?,
                editable: !matches!(ext.as_str(), "dsf" | "dff") && !crate::cue::is_virtual(&path),
                path,
                title: r.get(2)?,
                artist: r.get(3)?,
                album: r.get(4)?,
                album_artist: r.get(5)?,
                genre: r.get(6)?,
                year: r.get(7)?,
                track: r.get(8)?,
                disc: r.get(9)?,
            })
        }) {
            out.push(f);
        }
    }
    Ok(out)
}

fn apply_text(tag: &mut Tag, key: ItemKey, value: &Option<String>) {
    match value.as_deref().map(str::trim) {
        None => {}
        Some("") => tag.remove_key(&key),
        Some(v) => {
            tag.insert_text(key, v.to_string());
        }
    }
}

fn apply_number(
    tag: &mut Tag,
    value: &Option<String>,
    set: fn(&mut Tag, u32),
    remove: fn(&mut Tag),
) -> Result<(), String> {
    match value.as_deref().map(str::trim) {
        None => {}
        Some("") => remove(tag),
        Some(v) => set(
            tag,
            v.parse::<u32>()
                .map_err(|_| format!("“{v}” is not a number"))?,
        ),
    }
    Ok(())
}

fn write_file(path: &Path, edit: &TagEdit, cover: Option<&[u8]>) -> Result<(), String> {
    let mut file = Probe::open(path)
        .and_then(|p| p.read())
        .map_err(|e| e.to_string())?;
    if file.primary_tag().is_none() {
        let kind = file.primary_tag_type();
        file.insert_tag(Tag::new(kind));
    }
    let tag = file.primary_tag_mut().ok_or("this file can't hold tags")?;
    apply_text(tag, ItemKey::TrackTitle, &edit.title);
    apply_text(tag, ItemKey::TrackArtist, &edit.artist);
    apply_text(tag, ItemKey::AlbumTitle, &edit.album);
    apply_text(tag, ItemKey::AlbumArtist, &edit.album_artist);
    apply_text(tag, ItemKey::Genre, &edit.genre);
    apply_number(tag, &edit.year, |t, v| t.set_year(v), |t| t.remove_year())?;
    apply_number(
        tag,
        &edit.track,
        |t, v| t.set_track(v),
        |t| t.remove_track(),
    )?;
    apply_number(tag, &edit.disc, |t, v| t.set_disk(v), |t| t.remove_disk())?;
    if let Some(bytes) = cover {
        let mime = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
            MimeType::Png
        } else {
            MimeType::Jpeg
        };
        tag.remove_picture_type(PictureType::CoverFront);
        tag.push_picture(Picture::new_unchecked(
            PictureType::CoverFront,
            Some(mime),
            None,
            bytes.to_vec(),
        ));
    }
    file.save_to_path(path, WriteOptions::default())
        .map_err(|e| e.to_string())
}

#[derive(Serialize, Debug, Default)]
pub struct EditResult {
    pub saved: usize,
    /// (file name, reason) for files that couldn't be changed.
    pub failed: Vec<(String, String)>,
}

/// Writes the edit (and an optional front cover) to every song, then refreshes the library.
pub fn edit(
    db: &Db,
    covers_dir: &Path,
    ids: &[i64],
    edit: &TagEdit,
    cover: Option<&[u8]>,
) -> rusqlite::Result<EditResult> {
    let mut result = EditResult::default();
    let mut paths = vec![];
    let mut albums: HashSet<i64> = HashSet::new();
    for f in fields(db, ids)? {
        let name = Path::new(&f.path)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if !f.editable {
            result
                .failed
                .push((name, "DSD files can't be edited".into()));
            continue;
        }
        if let Some((album, _, _)) = db.album_pos(f.id) {
            albums.insert(album);
        }
        match std::panic::catch_unwind(|| write_file(Path::new(&f.path), edit, cover)) {
            Ok(Ok(())) => {
                result.saved += 1;
                paths.push(f.path);
            }
            Ok(Err(e)) => result.failed.push((name, e)),
            Err(_) => result
                .failed
                .push((name, "the file couldn't be read".into())),
        }
    }
    refresh(db, covers_dir, &paths, albums)?;
    Ok(result)
}

/// Reads changed files again, rebuilds albums and re-extracts their artwork.
pub fn refresh(
    db: &Db,
    covers_dir: &Path,
    paths: &[String],
    mut albums: HashSet<i64>,
) -> rusqlite::Result<()> {
    let metas: Vec<_> = paths
        .iter()
        .filter_map(|p| {
            let md = std::fs::metadata(p).ok()?;
            let mtime = md
                .modified()
                .ok()?
                .duration_since(std::time::UNIX_EPOCH)
                .ok()?
                .as_secs() as i64;
            Some(scanner::read_meta(Path::new(p), mtime, md.len() as i64))
        })
        .collect();
    albums.extend(metas.iter().map(|m| m.album_id));
    let external: HashSet<String> = {
        let c = db.conn.lock();
        let mut st = c.prepare("SELECT path FROM tracks WHERE external = 1")?;
        let rows = st.query_map([], |r| r.get::<_, String>(0))?;
        rows.collect::<Result<_, _>>()?
    };
    let (ext, lib): (Vec<_>, Vec<_>) = metas.into_iter().partition(|m| external.contains(&m.path));
    scanner::upsert_tracks(db, &lib, crate::db::now_secs(), false)?;
    scanner::upsert_tracks(db, &ext, crate::db::now_secs(), true)?;
    scanner::rebuild_albums(db)?;
    {
        let c = db.conn.lock();
        for a in &albums {
            c.execute(
                "UPDATE albums SET cover_checked = 0 WHERE id = ?",
                params![a],
            )?;
            let _ = std::fs::remove_file(scanner::cover_path(covers_dir, *a));
        }
    }
    scanner::extract_covers(db, covers_dir, &|_| {})
}
