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
    /// Other fields by name ("MOOD", "LABEL"…); an empty value removes the field.
    pub custom: Option<Vec<(String, String)>>,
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
    /// Fields Yorify has no box for, by name.
    pub custom: Vec<(String, String)>,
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
            // DSD tags, CUE songs and files only ffmpeg reads are left alone.
            let editable = !matches!(ext.as_str(), "dsf" | "dff")
                && !crate::cue::is_virtual(&path)
                && !crate::ffmpeg::handles(Path::new(&path));
            let (extra, custom) = if editable { read_extra(Path::new(&path)) } else { Default::default() };
            Ok(TagFields {
                id: r.get(0)?,
                editable,
                composer: extra[0].clone(),
                comment: extra[1].clone(),
                bpm: extra[2].clone(),
                key: extra[3].clone(),
                lyrics: extra[4].clone(),
                custom,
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

const MP4_FREEFORM: &str = "----:com.apple.iTunes:";

/// Fields that are Yorify's own business or the encoder's, not shown as custom fields.
fn technical(name: &str) -> bool {
    let n = name.to_ascii_uppercase();
    n.starts_with("R128") || n.starts_with("ITUN") || n.starts_with("REPLAYGAIN") || matches!(n.as_str(), "PLAY_COUNT" | "RATING" | "ENCODER" | "ENCODED BY" | "ENCODING" | "CUESHEET" | "WAVEFORMATEXTENSIBLE_CHANNEL_MASK")
}

/// The key a custom field has in a tag of this kind. Some names are standard
/// keys in some formats (MOOD in Vorbis comments, Mood in APE tags).
fn custom_key(kind: lofty::tag::TagType, name: &str) -> ItemKey {
    let name = name.trim().to_uppercase();
    let mut title = name.to_lowercase();
    if let Some(c) = title.get(..1) {
        title = c.to_uppercase() + &title[1..];
    }
    let tries: Vec<String> = match kind {
        lofty::tag::TagType::Mp4Ilst => vec![format!("{MP4_FREEFORM}{name}")],
        lofty::tag::TagType::Ape => vec![title, name.clone()],
        _ => vec![name.clone()],
    };
    for t in &tries {
        let k = ItemKey::from_key(kind, t);
        if !matches!(k, ItemKey::Unknown(_)) {
            return k;
        }
    }
    ItemKey::Unknown(tries[0].clone())
}

/// Fields the tag editor has its own box for, or Yorify writes itself.
const OWN: [ItemKey; 22] = [
    ItemKey::TrackTitle,
    ItemKey::TrackArtist,
    ItemKey::AlbumTitle,
    ItemKey::AlbumArtist,
    ItemKey::Genre,
    ItemKey::Year,
    ItemKey::RecordingDate,
    ItemKey::TrackNumber,
    ItemKey::TrackTotal,
    ItemKey::DiscNumber,
    ItemKey::DiscTotal,
    ItemKey::Composer,
    ItemKey::Comment,
    ItemKey::Bpm,
    ItemKey::IntegerBpm,
    ItemKey::InitialKey,
    ItemKey::Lyrics,
    ItemKey::ReplayGainTrackGain,
    ItemKey::ReplayGainTrackPeak,
    ItemKey::ReplayGainAlbumGain,
    ItemKey::ReplayGainAlbumPeak,
    ItemKey::Popularimeter,
];

/// Composer, comment, BPM, key and lyrics, and the custom fields, straight from the file.
fn read_extra(path: &Path) -> ([Option<String>; 5], Vec<(String, String)>) {
    let Ok(Ok(file)) = std::panic::catch_unwind(|| Probe::open(path).and_then(|p| p.read())) else {
        return Default::default();
    };
    let Some(tag) = file.primary_tag().or_else(|| file.first_tag()) else {
        return Default::default();
    };
    let mut custom = vec![];
    let kind = tag.tag_type();
    if kind == lofty::tag::TagType::Id3v2 {
        // lofty's generic tag leaves out TXXX fields with short names: read them directly.
        let txxx = with_id3(path, false, |t| {
            (&*t).into_iter()
                .filter_map(|f| match f {
                    lofty::id3::v2::Frame::UserText(u) => Some((u.description.to_uppercase(), u.content.to_string())),
                    _ => None,
                })
                .collect::<Vec<_>>()
        });
        for (name, v) in txxx.ok().flatten().unwrap_or_default() {
            if !technical(&name) && !v.trim().is_empty() && !custom.iter().any(|(n, _): &(String, String)| *n == name) {
                custom.push((name, v));
            }
        }
    }
    for item in tag.items() {
        let lofty::tag::ItemValue::Text(v) = item.value() else { continue };
        let key = item.key();
        // ID3v2 standard frames have ids (TMOO) for names; only its TXXX fields are shown.
        if OWN.contains(key) || (kind == lofty::tag::TagType::Id3v2 && !matches!(key, ItemKey::Unknown(_))) {
            continue;
        }
        let Some(raw) = key.map_key(kind, true) else { continue };
        let name = raw.strip_prefix(MP4_FREEFORM).unwrap_or(raw).to_uppercase();
        if !technical(&name) && !v.trim().is_empty() && !custom.iter().any(|(n, _): &(String, String)| *n == name) {
            custom.push((name, v.clone()));
        }
    }
    let known = EXTRA.map(|k| {
        let v = tag.get_string(&k).or_else(|| {
            (k == ItemKey::Bpm)
                .then(|| tag.get_string(&ItemKey::IntegerBpm))
                .flatten()
        });
        v.map(str::to_string).filter(|v| !v.trim().is_empty())
    });
    (known, custom)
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
        custom: edit.custom.as_ref().map(|c| {
            c.iter()
                .map(|(name, _)| {
                    let kind = tag.map(|t| t.tag_type()).unwrap_or(file.primary_tag_type());
                    let old = if kind == lofty::tag::TagType::Id3v2 {
                        let n = name.trim().to_uppercase();
                        with_id3(path, false, |t| t.get_user_text(&n).map(str::to_string)).ok().flatten().flatten()
                    } else {
                        tag.and_then(|t| t.get_string(&custom_key(kind, name))).map(str::to_string)
                    };
                    (name.clone(), old.unwrap_or_default())
                })
                .collect()
        }),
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
    // ID3v2 keeps custom fields in TXXX frames, which lofty's generic tag can't
    // always make (short names look like frame ids): they are written below.
    let id3 = tag.tag_type() == lofty::tag::TagType::Id3v2;
    for (name, value) in edit.custom.iter().flatten() {
        if name.trim().is_empty() || id3 {
            continue;
        }
        let k = custom_key(tag.tag_type(), name);
        tag.remove_key(&k);
        if !value.trim().is_empty() {
            tag.insert_unchecked(lofty::tag::TagItem::new(k, lofty::tag::ItemValue::Text(value.trim().to_string())));
        }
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
        .map_err(|e| e.to_string())?;
    if id3 {
        if let Some(custom) = edit.custom.as_ref().filter(|c| !c.is_empty()) {
            with_id3(path, true, |t| {
                for (name, value) in custom {
                    let name = name.trim().to_uppercase();
                    if name.is_empty() {
                        continue;
                    }
                    t.remove_user_text(&name);
                    if !value.trim().is_empty() {
                        t.insert_user_text(name, value.trim().to_string());
                    }
                }
            })?;
        }
    }
    Ok(())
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
                .push((name, "Yorify can't change this kind of file".into()));
            continue;
        }
        if let Some((album, _, _)) = db.album_pos(f.id) {
            albums.insert(album);
            // A new picture for the files replaces one chosen earlier.
            if cover.is_some_and(|c| !c.is_empty()) {
                scanner::forget_chosen_cover(covers_dir, album);
            }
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
    albums: HashSet<i64>,
) -> rusqlite::Result<()> {
    refresh_with(db, covers_dir, paths, albums, true)
}

/// `rebuild: false` only stores what the files hold now (new dates, same albums and artwork).
fn refresh_with(
    db: &Db,
    covers_dir: &Path,
    paths: &[String],
    mut albums: HashSet<i64>,
    rebuild: bool,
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
    let old_albums: Vec<(String, i64)> = metas
        .iter()
        .filter_map(|m| db.album_of_path(&m.path).map(|a| (m.path.clone(), a)))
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
    if !rebuild {
        return Ok(());
    }
    scanner::rebuild_albums(db)?;
    for (path, old) in &old_albums {
        if let Some(new) = db.album_of_path(path) {
            scanner::move_chosen_cover(covers_dir, *old, new);
        }
    }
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

// Ratings, play counts and ReplayGain in the files themselves.
//
// ID3v2 (MP3, AIFF, WAV) keeps both in a POPM frame (rating 1–255, the
// Windows Media Player mapping that most players read). Vorbis comments
// (FLAC, Ogg, Opus) and APE tags use RATING (1–5 stars, as foobar2000 does)
// and PLAY_COUNT. MP4 has no common place for them, so only ReplayGain is
// written there.

const POPM_EMAIL: &str = "Windows Media Player 9 Series";
const POPM_STARS: [u8; 6] = [0, 1, 64, 128, 196, 255];

fn stars_from_popm(v: u8) -> i64 {
    match v {
        0 => 0,
        1..=31 => 1,
        32..=95 => 2,
        96..=159 => 3,
        160..=223 => 4,
        _ => 5,
    }
}

/// Reads the rating (0–5 stars) and play count a file's tag holds.
pub fn read_stats(tag: &Tag) -> (i64, i64) {
    use lofty::tag::ItemValue;
    let mut rating = 0;
    let mut plays = 0;
    let rating_key = ItemKey::Unknown("RATING".into());
    for item in tag.get_items(&ItemKey::Popularimeter).chain(tag.get_items(&rating_key)) {
        match item.value() {
            ItemValue::Binary(b) => {
                // Email, a zero byte, the rating, then a big-endian play counter.
                if let Some(nul) = b.iter().position(|&c| c == 0) {
                    if let Some(&r) = b.get(nul + 1) {
                        if rating == 0 {
                            rating = stars_from_popm(r);
                        }
                        let counter = b[nul + 2..].iter().take(8).fold(0i64, |n, &c| (n << 8) | c as i64);
                        plays = plays.max(counter);
                    }
                }
            }
            ItemValue::Text(t) => {
                if let Ok(v) = t.trim().parse::<f64>() {
                    rating = if v <= 5.0 { v.round() as i64 } else { (v / 20.0).round() as i64 }.clamp(0, 5);
                }
            }
            _ => {}
        }
    }
    for k in ["PLAY_COUNT", "PLAYCOUNT", "PLAY_COUNTER"] {
        if let Some(v) = tag.get_string(&ItemKey::Unknown(k.into())).and_then(|v| v.trim().parse::<i64>().ok()) {
            plays = plays.max(v);
        }
    }
    (rating, plays)
}

/// Runs `f` on the ID3v2 tag of an MP3, AIFF or WAV file (other files: None).
fn with_id3<T>(
    path: &Path,
    save: bool,
    f: impl FnOnce(&mut lofty::id3::v2::Id3v2Tag) -> T,
) -> Result<Option<T>, String> {
    use lofty::config::ParseOptions;
    use lofty::file::FileType;
    use lofty::id3::v2::Id3v2Tag;
    use lofty::iff::{aiff::AiffFile, wav::WavFile};
    use lofty::mpeg::MpegFile;
    let opts = ParseOptions::new().read_properties(false);
    let kind = Probe::open(path).map_err(|e| e.to_string())?.guess_file_type().map_err(|e| e.to_string())?.file_type();
    let mut fh = std::fs::File::open(path).map_err(|e| e.to_string())?;
    macro_rules! run {
        ($t:ty) => {{
            let mut file = <$t>::read_from(&mut fh, opts).map_err(|e| e.to_string())?;
            drop(fh);
            if file.id3v2().is_none() {
                if !save {
                    return Ok(None);
                }
                file.set_id3v2(Id3v2Tag::new());
            }
            let out = f(file.id3v2_mut().unwrap());
            if save {
                file.save_to_path(path, WriteOptions::default()).map_err(|e| e.to_string())?;
            }
            Ok(Some(out))
        }};
    }
    match kind {
        Some(FileType::Mpeg) => run!(MpegFile),
        Some(FileType::Aiff) => run!(AiffFile),
        Some(FileType::Wav) => run!(WavFile),
        _ => Ok(None),
    }
}

/// Rating and play count from an ID3v2 file's POPM frames.
pub fn read_popm(path: &Path) -> Option<(i64, i64)> {
    use lofty::id3::v2::Frame;
    with_id3(path, false, |tag| {
        let mut rating = 0;
        let mut plays = 0;
        for frame in &*tag {
            if let Frame::Popularimeter(p) = frame {
                if rating == 0 || p.email == POPM_EMAIL {
                    rating = stars_from_popm(p.rating);
                }
                plays = plays.max(p.counter.min(i64::MAX as u64) as i64);
            }
        }
        (rating, plays)
    })
    .ok()
    .flatten()
}

fn write_popm(path: &Path, rating: i64, plays: i64) -> Result<(), String> {
    use lofty::id3::v2::{Frame, PopularimeterFrame};
    with_id3(path, true, |tag| {
        tag.retain(|f| !matches!(f, Frame::Popularimeter(p) if p.email == POPM_EMAIL));
        tag.insert(Frame::Popularimeter(PopularimeterFrame::new(
            POPM_EMAIL.into(),
            POPM_STARS[rating.clamp(0, 5) as usize],
            plays.max(0) as u64,
        )));
    })
    .map(|_| ())
}

#[derive(Deserialize, Debug, Clone, Copy)]
pub struct StatsWrite {
    pub replaygain: bool,
    pub rating: bool,
}

/// Writes what the library knows (ReplayGain, rating and play count) into the files.
pub fn write_stats(
    db: &Db,
    covers_dir: &Path,
    ids: &[i64],
    what: StatsWrite,
) -> rusqlite::Result<EditResult> {
    use lofty::tag::{ItemValue, TagItem, TagType};
    type Row = (String, i64, i64, Option<f64>, Option<f64>, Option<f64>, Option<f64>, bool);
    let rows: Vec<(i64, Row)> = {
        let c = db.conn.lock();
        let mut st = c.prepare(
            "SELECT path, rating, play_count, rg_track_gain, rg_track_peak, rg_album_gain, rg_album_peak,
                    cue_start IS NOT NULL FROM tracks WHERE id = ?",
        )?;
        ids.iter()
            .filter_map(|id| {
                st.query_row([id], |r| {
                    Ok((*id, (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)))
                })
                .ok()
            })
            .collect()
    };
    let mut result = EditResult::default();
    let mut paths = vec![];
    for (_, (path, rating, plays, tg, tp, ag, ap, cue)) in rows {
        let p = Path::new(&path);
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if cue {
            result.failed.push((name, "songs from a CUE sheet share one file".into()));
            continue;
        }
        if scanner::is_dsd(p) || crate::ffmpeg::handles(p) {
            result.failed.push((name, "Yorify can't change this kind of file".into()));
            continue;
        }
        let write = || -> Result<(), String> {
            let mut file = Probe::open(p).and_then(|f| f.read()).map_err(|e| e.to_string())?;
            if file.primary_tag().is_none() {
                let kind = file.primary_tag_type();
                file.insert_tag(Tag::new(kind));
            }
            let tag = file.primary_tag_mut().ok_or("this file can't hold tags")?;
            if what.replaygain {
                let db = |v: Option<f64>| v.map(|g| format!("{g:+.2} dB"));
                let peak = |v: Option<f64>| v.map(|g| format!("{g:.6}"));
                for (k, v) in [
                    (ItemKey::ReplayGainTrackGain, db(tg)),
                    (ItemKey::ReplayGainTrackPeak, peak(tp)),
                    (ItemKey::ReplayGainAlbumGain, db(ag)),
                    (ItemKey::ReplayGainAlbumPeak, peak(ap)),
                ] {
                    if let Some(v) = v {
                        tag.insert_text(k, v);
                    }
                }
            }
            if what.rating {
                match tag.tag_type() {
                    // POPM frames don't pass through lofty's generic tag; see write_popm.
                    TagType::Id3v2 => {}
                    TagType::VorbisComments | TagType::Ape => {
                        // Vorbis comments know RATING; APE tags only take it as a plain key.
                        let r = if tag.tag_type() == TagType::Ape {
                            ItemKey::Unknown("RATING".into())
                        } else {
                            ItemKey::Popularimeter
                        };
                        tag.remove_key(&r);
                        if rating > 0 {
                            tag.insert_unchecked(TagItem::new(r, ItemValue::Text(rating.to_string())));
                        }
                        let k = ItemKey::Unknown("PLAY_COUNT".into());
                        tag.remove_key(&k);
                        if plays > 0 {
                            // Not a standard key, so lofty only takes it unchecked.
                            tag.insert_unchecked(TagItem::new(k, ItemValue::Text(plays.to_string())));
                        }
                    }
                    _ => {}
                }
            }
            let id3 = tag.tag_type() == TagType::Id3v2;
            file.save_to_path(p, WriteOptions::default()).map_err(|e| e.to_string())?;
            if what.rating && id3 {
                write_popm(p, rating, plays)?;
            }
            Ok(())
        };
        match std::panic::catch_unwind(write) {
            Ok(Ok(())) => {
                result.saved += 1;
                paths.push(path);
            }
            Ok(Err(e)) => result.failed.push((name, e)),
            Err(_) => result.failed.push((name, "the file couldn't be read".into())),
        }
    }
    refresh_with(db, covers_dir, &paths, HashSet::new(), false)?;
    Ok(result)
}

// ---------------- artwork in files ----------------

/// What to do with the artwork of many songs at once.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ArtworkAction {
    /// Put the album's artwork inside each file.
    Embed,
    /// Take the artwork out of each file.
    Remove,
    /// Save the album's artwork as cover.jpg in each song's folder.
    Save,
}

/// Artwork bigger than this is made smaller before it goes into files.
const EMBED_MAX_PX: u32 = 1200;
const EMBED_MAX_BYTES: usize = 1 << 20;

/// The album's best picture for a song: the folder's cover file, else the
/// artwork Yorify keeps for the album.
fn album_artwork(db: &Db, covers_dir: &Path, id: i64, path: &Path) -> Option<Vec<u8>> {
    if let Some(p) = crate::scanner::folder_image(path) {
        if let Ok(b) = std::fs::read(p) {
            return Some(b);
        }
    }
    let (album, _, _) = db.album_pos(id)?;
    std::fs::read(crate::scanner::cover_path(covers_dir, album)).ok()
}

/// A JPEG or PNG no larger than needed inside a music file.
pub fn fit_artwork(bytes: Vec<u8>) -> Option<Vec<u8>> {
    let plain = bytes.starts_with(&[0xFF, 0xD8]) || bytes.starts_with(&[0x89, b'P', b'N', b'G']);
    let img = image::load_from_memory(&bytes).ok()?;
    if plain && bytes.len() <= EMBED_MAX_BYTES && img.width().max(img.height()) <= EMBED_MAX_PX * 2 {
        return Some(bytes);
    }
    let img = if img.width().max(img.height()) > EMBED_MAX_PX {
        img.resize(EMBED_MAX_PX, EMBED_MAX_PX, image::imageops::FilterType::Lanczos3)
    } else {
        img
    };
    let rgb = img.to_rgb8();
    let mut out = Vec::new();
    jpeg_encoder::Encoder::new(&mut out, 90)
        .encode(rgb.as_raw(), rgb.width() as u16, rgb.height() as u16, jpeg_encoder::ColorType::Rgb)
        .ok()?;
    Some(out)
}

/// Embeds, removes or saves the artwork of `ids`.
pub fn artwork(db: &Db, covers_dir: &Path, ids: &[i64], action: ArtworkAction) -> rusqlite::Result<EditResult> {
    let songs = fields(db, ids)?;
    match action {
        ArtworkAction::Remove => {
            let edits: Vec<_> = songs.iter().map(|f| (f.id, TagEdit::default(), Some(vec![]))).collect();
            edit_each(db, covers_dir, &edits, true)
        }
        ArtworkAction::Embed => {
            let mut result = EditResult::default();
            // One picture per folder, read and resized once.
            let mut by_dir: std::collections::HashMap<std::path::PathBuf, Option<Vec<u8>>> = Default::default();
            let mut edits = vec![];
            for f in &songs {
                let path = Path::new(&f.path);
                let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
                let art = by_dir
                    .entry(dir)
                    .or_insert_with(|| album_artwork(db, covers_dir, f.id, path).and_then(fit_artwork))
                    .clone();
                match art {
                    Some(a) => edits.push((f.id, TagEdit::default(), Some(a))),
                    None => result.failed.push((file_name(path), "this album has no artwork".into())),
                }
            }
            let r = edit_each(db, covers_dir, &edits, true)?;
            result.saved = r.saved;
            result.failed.extend(r.failed);
            Ok(result)
        }
        ArtworkAction::Save => {
            let mut result = EditResult::default();
            let mut done: HashSet<std::path::PathBuf> = HashSet::new();
            for f in &songs {
                let path = Path::new(&f.path);
                let Some(dir) = path.parent() else { continue };
                if !done.insert(dir.to_path_buf()) {
                    continue;
                }
                // A folder that already has its own cover keeps it.
                if crate::scanner::dir_image(dir, false).is_some() {
                    continue;
                }
                let Some((album, _, _)) = db.album_pos(f.id) else { continue };
                let src = crate::scanner::cover_path(covers_dir, album);
                // The file's own picture is sharper than the cached one.
                let bytes = embedded_cover(path).or_else(|| std::fs::read(&src).ok());
                let Some(bytes) = bytes else {
                    result.failed.push((file_name(path), "this album has no artwork".into()));
                    continue;
                };
                let png = bytes.starts_with(&[0x89, b'P', b'N', b'G']);
                let out = dir.join(if png { "cover.png" } else { "cover.jpg" });
                match std::fs::write(&out, &bytes) {
                    Ok(()) => result.saved += 1,
                    Err(e) => result.failed.push((dir.display().to_string(), e.to_string())),
                }
            }
            Ok(result)
        }
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

/// The front cover inside a file, if it has one.
fn embedded_cover(path: &Path) -> Option<Vec<u8>> {
    let file = std::panic::catch_unwind(|| Probe::open(path).and_then(|p| p.read())).ok()?.ok()?;
    let tag = file.primary_tag()?;
    tag.get_picture_type(PictureType::CoverFront)
        .or_else(|| tag.pictures().first())
        .map(|p| p.data().to_vec())
}

#[cfg(test)]
mod artwork_tests {
    use super::*;

    #[test]
    fn big_artwork_is_made_smaller() {
        let img = image::RgbImage::from_fn(3000, 2000, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, 90]));
        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let out = fit_artwork(png).unwrap();
        assert!(out.starts_with(&[0xFF, 0xD8]));
        let back = image::load_from_memory(&out).unwrap();
        assert_eq!((back.width(), back.height()), (1200, 800));
        // Small JPEGs go in as they are.
        let small = out.clone();
        assert_eq!(fit_artwork(small).unwrap(), out);
    }
}
