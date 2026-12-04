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
    pub composer: Option<String>,
    pub comment: Option<String>,
    pub bpm: Option<String>,
    pub key: Option<String>,
    pub lyrics: Option<String>,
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
    /// Read from the file itself (the library doesn't keep them).
    pub composer: Option<String>,
    pub comment: Option<String>,
    pub bpm: Option<String>,
    pub key: Option<String>,
    pub lyrics: Option<String>,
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
            let editable = !matches!(ext.as_str(), "dsf" | "dff") && !crate::cue::is_virtual(&path);
            let extra = if editable { read_extra(Path::new(&path)) } else { Default::default() };
            Ok(TagFields {
                id: r.get(0)?,
                editable,
                composer: extra[0].clone(),
                comment: extra[1].clone(),
                bpm: extra[2].clone(),
                key: extra[3].clone(),
                lyrics: extra[4].clone(),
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

const EXTRA: [ItemKey; 5] = [
    ItemKey::Composer,
    ItemKey::Comment,
    ItemKey::Bpm,
    ItemKey::InitialKey,
    ItemKey::Lyrics,
];

/// Composer, comment, BPM, key and lyrics, straight from the file.
fn read_extra(path: &Path) -> [Option<String>; 5] {
    let Ok(Ok(file)) = std::panic::catch_unwind(|| Probe::open(path).and_then(|p| p.read())) else {
        return Default::default();
    };
    let Some(tag) = file.primary_tag().or_else(|| file.first_tag()) else {
        return Default::default();
    };
    EXTRA.map(|k| {
        let v = tag.get_string(&k).or_else(|| {
            (k == ItemKey::Bpm)
                .then(|| tag.get_string(&ItemKey::IntegerBpm))
                .flatten()
        });
        v.map(str::to_string).filter(|v| !v.trim().is_empty())
    })
}

/// The last change, so it can be undone: each file's earlier values of the
/// fields that changed, and its earlier front cover.
struct Undo {
    entries: Vec<(i64, TagEdit, Option<Option<Vec<u8>>>)>,
}
static UNDO: parking_lot::Mutex<Option<Undo>> = parking_lot::Mutex::new(None);

pub fn can_undo() -> bool {
    UNDO.lock().is_some()
}

/// What the file holds now for every field `edit` changes.
fn snapshot(path: &Path, edit: &TagEdit, cover: bool) -> (TagEdit, Option<Option<Vec<u8>>>) {
    let Ok(Ok(file)) = std::panic::catch_unwind(|| Probe::open(path).and_then(|p| p.read())) else {
        return (TagEdit::default(), None);
    };
    let tag = file.primary_tag();
    let text = |want: &Option<String>, k: ItemKey| -> Option<String> {
        want.as_ref()?;
        Some(tag.and_then(|t| t.get_string(&k)).unwrap_or("").to_string())
    };
    let num = |want: &Option<String>, v: Option<u32>| -> Option<String> {
        want.as_ref()?;
        Some(v.map(|n| n.to_string()).unwrap_or_default())
    };
    let old = TagEdit {
        title: text(&edit.title, ItemKey::TrackTitle),
        artist: text(&edit.artist, ItemKey::TrackArtist),
        album: text(&edit.album, ItemKey::AlbumTitle),
        album_artist: text(&edit.album_artist, ItemKey::AlbumArtist),
        genre: text(&edit.genre, ItemKey::Genre),
        year: num(&edit.year, tag.and_then(|t| t.year())),
        track: num(&edit.track, tag.and_then(|t| t.track())),
        disc: num(&edit.disc, tag.and_then(|t| t.disk())),
        composer: text(&edit.composer, ItemKey::Composer),
        comment: text(&edit.comment, ItemKey::Comment),
        bpm: text(&edit.bpm, ItemKey::Bpm),
        key: text(&edit.key, ItemKey::InitialKey),
        lyrics: text(&edit.lyrics, ItemKey::Lyrics),
    };
    let old_cover = cover.then(|| {
        tag.and_then(|t| t.get_picture_type(PictureType::CoverFront))
            .map(|p| p.data().to_vec())
    });
    (old, old_cover)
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
    for (k, v) in EXTRA.into_iter().zip([
        &edit.composer,
        &edit.comment,
        &edit.bpm,
        &edit.key,
        &edit.lyrics,
    ]) {
        if k == ItemKey::Bpm && v.is_some() {
            tag.remove_key(&ItemKey::IntegerBpm);
        }
        apply_text(tag, k, v);
    }
    if cover == Some(&[]) {
        tag.remove_picture_type(PictureType::CoverFront);
    } else if let Some(bytes) = cover {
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
    let edits: Vec<_> = ids.iter().map(|id| (*id, edit.clone(), cover.map(<[u8]>::to_vec))).collect();
    edit_each(db, covers_dir, &edits, true)
}

/// Undoes the last edit, if there is one.
pub fn undo(db: &Db, covers_dir: &Path) -> rusqlite::Result<EditResult> {
    let Some(u) = UNDO.lock().take() else {
        return Ok(EditResult::default());
    };
    let edits: Vec<_> = u
        .entries
        .into_iter()
        // An empty picture removes the cover the edit added.
        .map(|(id, e, c)| (id, e, c.map(|c| c.unwrap_or_default())))
        .collect();
    edit_each(db, covers_dir, &edits, false)
}

/// A different edit for each song (as when filling tags from file names).
pub fn edit_each(
    db: &Db,
    covers_dir: &Path,
    edits: &[(i64, TagEdit, Option<Vec<u8>>)],
    remember: bool,
) -> rusqlite::Result<EditResult> {
    let mut result = EditResult::default();
    let mut paths = vec![];
    let mut albums: HashSet<i64> = HashSet::new();
    let mut undo = vec![];
    let ids: Vec<i64> = edits.iter().map(|e| e.0).collect();
    for f in fields(db, &ids)? {
        let Some((_, edit, cover)) = edits.iter().find(|e| e.0 == f.id) else {
            continue;
        };
        let cover = cover.as_deref();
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
        let before = remember.then(|| snapshot(Path::new(&f.path), edit, cover.is_some()));
        match std::panic::catch_unwind(|| write_file(Path::new(&f.path), edit, cover)) {
            Ok(Ok(())) => {
                if let Some((e, c)) = before {
                    undo.push((f.id, e, c));
                }
                result.saved += 1;
                paths.push(f.path);
            }
            Ok(Err(e)) => result.failed.push((name, e)),
            Err(_) => result
                .failed
                .push((name, "the file couldn't be read".into())),
        }
    }
    if remember && !undo.is_empty() {
        *UNDO.lock() = Some(Undo { entries: undo });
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
