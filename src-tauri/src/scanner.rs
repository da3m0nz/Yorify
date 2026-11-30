//! Library scanner: walks folders, reads tags in parallel, upserts into SQLite,
//! groups albums and extracts album artwork into a thumbnail cache.
//!
//! Rescans are incremental: files whose size and mtime are unchanged are skipped,
//! so a second scan of a 300 GB library takes seconds.

use crate::db::{now_secs, Db};
use lofty::config::ParseOptions;
use lofty::file::{AudioFile, FileType, TaggedFile, TaggedFileExt};
use lofty::picture::PictureType;
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey};
use rayon::prelude::*;
use rusqlite::params;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use walkdir::WalkDir;

/// Extensions the playback engine can decode.
pub const AUDIO_EXTS: &[&str] = &[
    "flac", "mp3", "m4a", "mp4", "aac", "alac", "wav", "aif", "aiff", "ogg", "oga",
];

const COVER_SIZE: u32 = 512;
const BATCH: usize = 400;

#[derive(Serialize, Clone, Debug)]
pub struct ScanProgress {
    pub phase: &'static str,
    pub done: usize,
    pub total: usize,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct ScanSummary {
    pub found: usize,
    pub updated: usize,
    pub removed: usize,
    pub errors: usize,
    pub millis: u128,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrackMeta {
    pub path: String,
    pub mtime: i64,
    pub size: i64,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub year: Option<i64>,
    pub track_no: Option<i64>,
    pub disc_no: Option<i64>,
    pub duration_ms: i64,
    pub sample_rate: Option<i64>,
    pub bit_depth: Option<i64>,
    pub bitrate: Option<i64>,
    pub channels: Option<i64>,
    pub codec: Option<String>,
    pub album_id: i64,
}

/// Stable 64-bit FNV-1a hash (must not change between versions: it names cached covers).
fn fnv1a(s: &str) -> i64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    // 53 bits: album ids must survive a round-trip through JavaScript numbers.
    (h & 0x001f_ffff_ffff_ffff) as i64
}

fn is_disc_dir(name: &str) -> bool {
    let n = name.to_lowercase();
    let n = n.trim();
    ["cd", "disc", "disk", "cd ", "disc ", "disk "]
        .iter()
        .any(|p| {
            n.strip_prefix(p)
                .map(|rest| !rest.is_empty() && rest.trim().chars().all(|c| c.is_ascii_digit()))
                .unwrap_or(false)
        })
}

/// The folder that represents an album on disk (skipping "CD1"/"Disc 2" subfolders).
fn album_dir(path: &Path) -> PathBuf {
    let dir = path.parent().unwrap_or(Path::new("")).to_path_buf();
    match dir.file_name().and_then(|n| n.to_str()) {
        Some(n) if is_disc_dir(n) => dir.parent().map(Path::to_path_buf).unwrap_or(dir),
        _ => dir,
    }
}

/// Albums are grouped by album artist + title when an album artist is tagged
/// (handles compilations spread across folders), otherwise by title + folder
/// (so two different albums both called "Greatest Hits" stay apart).
pub fn album_key(path: &Path, album: &str, album_artist: Option<&str>) -> i64 {
    let a = album.trim().to_lowercase();
    match album_artist {
        Some(aa) if !aa.trim().is_empty() && !a.is_empty() => {
            fnv1a(&format!("aa\u{1f}{}\u{1f}{}", aa.trim().to_lowercase(), a))
        }
        _ => fnv1a(&format!(
            "dir\u{1f}{}\u{1f}{}",
            album_dir(path).to_string_lossy(),
            a
        )),
    }
}

fn clean(s: Option<std::borrow::Cow<'_, str>>) -> Option<String> {
    s.map(|v| v.trim().trim_matches('\0').to_string())
        .filter(|v| !v.is_empty())
}

fn codec_name(f: &TaggedFile) -> Option<String> {
    let p = f.properties();
    Some(
        match f.file_type() {
            FileType::Flac => "FLAC",
            FileType::Mpeg => "MP3",
            FileType::Mp4 => {
                if p.bit_depth().is_some() {
                    "ALAC"
                } else {
                    "AAC"
                }
            }
            FileType::Wav => "WAV",
            FileType::Aiff => "AIFF",
            FileType::Vorbis => "OGG",
            FileType::Aac => "AAC",
            _ => return None,
        }
        .to_string(),
    )
}

pub fn read_meta(path: &Path, mtime: i64, size: i64) -> TrackMeta {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let parsed = Probe::open(path).and_then(|p| {
        p.options(ParseOptions::new().read_cover_art(false))
            .guess_file_type()
            .map_err(lofty::error::LoftyError::from)?
            .read()
    });

    let mut m = TrackMeta {
        path: path.to_string_lossy().to_string(),
        mtime,
        size,
        title: stem.clone(),
        artist: "Unknown Artist".into(),
        album: String::new(),
        album_artist: None,
        genre: None,
        year: None,
        track_no: None,
        disc_no: None,
        duration_ms: 0,
        sample_rate: None,
        bit_depth: None,
        bitrate: None,
        channels: None,
        codec: None,
        album_id: 0,
    };

    if let Ok(f) = parsed {
        let p = f.properties();
        m.duration_ms = p.duration().as_millis() as i64;
        m.sample_rate = p.sample_rate().map(|v| v as i64);
        m.bit_depth = p.bit_depth().map(|v| v as i64);
        m.bitrate = p.audio_bitrate().map(|v| v as i64);
        m.channels = p.channels().map(|v| v as i64);
        m.codec = codec_name(&f);
        if let Some(tag) = f.primary_tag().or_else(|| f.first_tag()) {
            if let Some(t) = clean(tag.title()) {
                m.title = t;
            }
            if let Some(a) = clean(tag.artist()) {
                m.artist = a;
            }
            m.album = clean(tag.album()).unwrap_or_default();
            m.album_artist = tag
                .get_string(&ItemKey::AlbumArtist)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            m.genre = clean(tag.genre());
            m.year = tag.year().filter(|y| *y > 0).map(|y| y as i64);
            m.track_no = tag.track().map(|v| v as i64);
            m.disc_no = tag.disk().map(|v| v as i64);
        }
    }
    if m.album.is_empty() {
        // Fall back to the folder name, which is usually the album name.
        m.album = album_dir(path)
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "Unknown Album".into());
    }
    m.album_id = album_key(path, &m.album, m.album_artist.as_deref());
    m
}

fn is_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| AUDIO_EXTS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

fn file_stamp(md: &std::fs::Metadata) -> (i64, i64) {
    let mtime = md
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    (mtime, md.len() as i64)
}

pub fn scan(
    db: &Db,
    roots: &[String],
    covers_dir: &Path,
    progress: &(dyn Fn(ScanProgress) + Sync),
) -> rusqlite::Result<ScanSummary> {
    let started = std::time::Instant::now();
    let mut summary = ScanSummary::default();

    // 1. Discover files.
    progress(ScanProgress {
        phase: "discover",
        done: 0,
        total: 0,
    });
    let mut files: Vec<(PathBuf, i64, i64)> = Vec::new();
    for root in roots {
        for entry in WalkDir::new(root)
            .follow_links(true)
            .into_iter()
            .filter_map(Result::ok)
        {
            if entry.file_type().is_file() && is_audio(entry.path()) {
                if let Ok(md) = entry.metadata() {
                    let (mtime, size) = file_stamp(&md);
                    files.push((entry.into_path(), mtime, size));
                    if files.len() % 2000 == 0 {
                        progress(ScanProgress {
                            phase: "discover",
                            done: files.len(),
                            total: 0,
                        });
                    }
                }
            }
        }
    }
    summary.found = files.len();

    // 2. Compare with what is already indexed.
    let existing: HashMap<String, (i64, i64)> = {
        let c = db.conn.lock();
        let mut st = c.prepare("SELECT path, mtime, size FROM tracks")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?))))?;
        rows.collect::<Result<_, _>>()?
    };
    let seen: HashSet<String> = files
        .iter()
        .map(|(p, _, _)| p.to_string_lossy().to_string())
        .collect();
    let changed: Vec<&(PathBuf, i64, i64)> = files
        .iter()
        .filter(|(p, m, s)| existing.get(p.to_string_lossy().as_ref()) != Some(&(*m, *s)))
        .collect();

    // Tracks that disappeared. A root that is currently missing (e.g. an unplugged
    // external drive) is left alone so the library isn't wiped.
    let live_roots: Vec<&String> = roots.iter().filter(|r| Path::new(r).exists()).collect();
    let removed: Vec<&String> = existing
        .keys()
        .filter(|p| !seen.contains(*p))
        .filter(|p| {
            let under_live = live_roots.iter().any(|r| Path::new(p).starts_with(r));
            let under_any = roots.iter().any(|r| Path::new(p).starts_with(r));
            under_live || !under_any
        })
        .collect();

    // 3. Read tags in parallel and write in batches.
    let total = changed.len();
    progress(ScanProgress {
        phase: "read",
        done: 0,
        total,
    });
    let now = now_secs();
    for (i, chunk) in changed.chunks(BATCH).enumerate() {
        let metas: Vec<TrackMeta> = chunk
            .par_iter()
            .filter_map(|(p, m, s)| std::panic::catch_unwind(|| read_meta(p, *m, *s)).ok())
            .collect();
        summary.errors += chunk.len() - metas.len();
        {
            let mut c = db.conn.lock();
            let tx = c.transaction()?;
            {
                let mut st = tx.prepare_cached(
                    "INSERT INTO tracks (path, mtime, size, title, artist, album, album_artist, genre, year,
                        track_no, disc_no, duration_ms, sample_rate, bit_depth, bitrate, channels, codec,
                        album_id, added_at)
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19)
                     ON CONFLICT(path) DO UPDATE SET
                        mtime=excluded.mtime, size=excluded.size, title=excluded.title,
                        artist=excluded.artist, album=excluded.album, album_artist=excluded.album_artist,
                        genre=excluded.genre, year=excluded.year, track_no=excluded.track_no,
                        disc_no=excluded.disc_no, duration_ms=excluded.duration_ms,
                        sample_rate=excluded.sample_rate, bit_depth=excluded.bit_depth,
                        bitrate=excluded.bitrate, channels=excluded.channels, codec=excluded.codec,
                        album_id=excluded.album_id",
                )?;
                for m in &metas {
                    st.execute(params![
                        m.path,
                        m.mtime,
                        m.size,
                        m.title,
                        m.artist,
                        m.album,
                        m.album_artist,
                        m.genre,
                        m.year,
                        m.track_no,
                        m.disc_no,
                        m.duration_ms,
                        m.sample_rate,
                        m.bit_depth,
                        m.bitrate,
                        m.channels,
                        m.codec,
                        m.album_id,
                        now
                    ])?;
                }
            }
            tx.commit()?;
        }
        summary.updated += metas.len();
        progress(ScanProgress {
            phase: "read",
            done: ((i + 1) * BATCH).min(total),
            total,
        });
    }

    if !removed.is_empty() {
        let mut c = db.conn.lock();
        let tx = c.transaction()?;
        {
            let mut st = tx.prepare_cached("DELETE FROM tracks WHERE path = ?")?;
            for p in &removed {
                st.execute([p])?;
            }
        }
        tx.commit()?;
        summary.removed = removed.len();
    }

    // 4. Albums.
    progress(ScanProgress {
        phase: "albums",
        done: 0,
        total: 0,
    });
    rebuild_albums(db)?;

    // 5. Artwork for albums that haven't been checked yet.
    extract_covers(db, covers_dir, progress)?;

    summary.millis = started.elapsed().as_millis();
    progress(ScanProgress {
        phase: "done",
        done: summary.found,
        total: summary.found,
    });
    Ok(summary)
}

pub fn rebuild_albums(db: &Db) -> rusqlite::Result<()> {
    let mut c = db.conn.lock();
    let tx = c.transaction()?;
    tx.execute_batch(
        "INSERT INTO albums (id, title, artist, year, genre, track_count, duration_ms, added_at, best_format)
         SELECT album_id,
                MAX(album),
                COALESCE(MAX(album_artist),
                         CASE WHEN COUNT(DISTINCT artist COLLATE NOCASE) = 1 THEN MAX(artist)
                              ELSE 'Various Artists' END),
                MAX(year), MAX(genre), COUNT(*), SUM(duration_ms), MIN(added_at),
                MAX(codec) || CASE WHEN MAX(bit_depth) IS NOT NULL AND MAX(sample_rate) IS NOT NULL
                    THEN ' ' || MAX(bit_depth) || '/' || printf('%g', MAX(sample_rate) / 1000.0) ELSE '' END
         FROM tracks GROUP BY album_id
         ON CONFLICT(id) DO UPDATE SET
            title=excluded.title, artist=excluded.artist, year=excluded.year, genre=excluded.genre,
            track_count=excluded.track_count, duration_ms=excluded.duration_ms,
            added_at=excluded.added_at, best_format=excluded.best_format;
         DELETE FROM albums WHERE id NOT IN (SELECT DISTINCT album_id FROM tracks);",
    )?;
    tx.commit()
}

const COVER_NAMES: &[&str] = &[
    "cover",
    "folder",
    "front",
    "album",
    "albumart",
    "albumartsmall",
];
const IMG_EXTS: &[&str] = &["jpg", "jpeg", "png", "webp"];

fn folder_image(track: &Path) -> Option<PathBuf> {
    let dirs = [track.parent()?.to_path_buf(), album_dir(track)];
    for dir in dirs.iter() {
        let Ok(rd) = std::fs::read_dir(dir) else {
            continue;
        };
        let images: Vec<PathBuf> = rd
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| {
                p.extension()
                    .and_then(|e| e.to_str())
                    .map(|e| IMG_EXTS.contains(&e.to_ascii_lowercase().as_str()))
                    .unwrap_or(false)
            })
            .collect();
        let named = images.iter().find(|p| {
            p.file_stem()
                .and_then(|s| s.to_str())
                .map(|s| COVER_NAMES.contains(&s.to_lowercase().as_str()))
                .unwrap_or(false)
        });
        if let Some(p) = named.or(images.first()) {
            return Some(p.clone());
        }
    }
    None
}

fn embedded_image(track: &Path) -> Option<Vec<u8>> {
    let f = Probe::open(track).ok()?.read().ok()?;
    let mut best: Option<&lofty::picture::Picture> = None;
    for tag in f.tags() {
        for pic in tag.pictures() {
            if pic.pic_type() == PictureType::CoverFront {
                return Some(pic.data().to_vec());
            }
            best.get_or_insert(pic);
        }
    }
    best.map(|p| p.data().to_vec())
}

/// A pleasant accent colour: the average of the more saturated pixels, darkened
/// slightly so white text stays readable on top of it.
fn accent_color(img: &image::RgbImage) -> String {
    // Sample a 24×24 grid of pixels; plenty for an average and essentially free.
    let (iw, ih) = img.dimensions();
    let (mut r, mut g, mut b, mut w) = (0f64, 0f64, 0f64, 0f64);
    for gy in 0..24 {
        for gx in 0..24 {
            let p = img.get_pixel((gx * iw + iw / 2) / 24, (gy * ih + ih / 2) / 24);
            let [pr, pg, pb] = p.0.map(|v| v as f64);
            let max = pr.max(pg).max(pb);
            let min = pr.min(pg).min(pb);
            let sat = if max > 0.0 { (max - min) / max } else { 0.0 };
            let lum = (0.2126 * pr + 0.7152 * pg + 0.0722 * pb) / 255.0;
            let weight = 0.05 + sat * sat * (1.0 - (lum - 0.5).abs());
            r += pr * weight;
            g += pg * weight;
            b += pb * weight;
            w += weight;
        }
    }
    let (mut r, mut g, mut b) = (r / w, g / w, b / w);
    let lum = (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255.0;
    if lum > 0.55 {
        let k = 0.55 / lum;
        r *= k;
        g *= k;
        b *= k;
    }
    format!("#{:02x}{:02x}{:02x}", r as u8, g as u8, b as u8)
}

/// Decodes artwork to RGB. JPEGs (nearly all cover art) are decoded with DCT
/// scaling straight to the smallest size >= the thumbnail, so a 3000 px cover
/// costs about as much as a 750 px one.
fn decode_rgb(bytes: &[u8]) -> Option<image::RgbImage> {
    if bytes.starts_with(&[0xFF, 0xD8]) {
        let mut d = jpeg_decoder::Decoder::new(std::io::Cursor::new(bytes));
        if d.read_info().is_ok() {
            if let Ok((w, h)) = d.scale(COVER_SIZE as u16, COVER_SIZE as u16) {
                if let (Ok(px), Some(info)) = (d.decode(), d.info()) {
                    use jpeg_decoder::PixelFormat::*;
                    let (w, h) = (w as u32, h as u32);
                    let rgb = match info.pixel_format {
                        RGB24 => Some(px),
                        L8 => Some(px.iter().flat_map(|&v| [v, v, v]).collect()),
                        _ => None, // CMYK/16-bit: let the generic decoder handle it
                    };
                    if let Some(img) = rgb.and_then(|v| image::RgbImage::from_raw(w, h, v)) {
                        return Some(img);
                    }
                }
            }
        }
    }
    image::load_from_memory(bytes).ok().map(|i| i.into_rgb8())
}

fn make_cover(track: &Path, out: &Path) -> Option<String> {
    use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
    let bytes = embedded_image(track)
        .or_else(|| folder_image(track).and_then(|p| std::fs::read(p).ok()))?;
    let rgb = decode_rgb(&bytes)?;
    let (w, h) = rgb.dimensions();
    let scale = COVER_SIZE as f64 / w.max(h) as f64;
    let rgb = if scale < 1.0 {
        // SIMD Lanczos: best quality at ~1 ms.
        let (nw, nh) = (
            ((w as f64 * scale).round() as u32).max(1),
            ((h as f64 * scale).round() as u32).max(1),
        );
        let mut dst = fast_image_resize::images::Image::new(nw, nh, PixelType::U8x3);
        let opts = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3));
        Resizer::new().resize(&rgb, &mut dst, &opts).ok()?;
        image::RgbImage::from_raw(nw, nh, dst.into_vec())?
    } else {
        rgb
    };
    let color = accent_color(&rgb);
    let enc = jpeg_encoder::Encoder::new_file(out, 86).ok()?;
    enc.encode(
        rgb.as_raw(),
        rgb.width() as u16,
        rgb.height() as u16,
        jpeg_encoder::ColorType::Rgb,
    )
    .ok()?;
    Some(color)
}

pub fn cover_path(covers_dir: &Path, album_id: i64) -> PathBuf {
    covers_dir.join(format!("{album_id:016x}.jpg"))
}

pub fn extract_covers(
    db: &Db,
    covers_dir: &Path,
    progress: &(dyn Fn(ScanProgress) + Sync),
) -> rusqlite::Result<()> {
    std::fs::create_dir_all(covers_dir).ok();
    let todo: Vec<(i64, String)> = {
        let c = db.conn.lock();
        let mut st = c.prepare(
            "SELECT a.id, (SELECT path FROM tracks t WHERE t.album_id = a.id ORDER BY disc_no, track_no LIMIT 1)
             FROM albums a WHERE a.cover_checked = 0",
        )?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<Result<_, _>>()?
    };
    let total = todo.len();
    progress(ScanProgress {
        phase: "covers",
        done: 0,
        total,
    });
    for (i, chunk) in todo.chunks(64).enumerate() {
        let results: Vec<(i64, Option<String>)> = chunk
            .par_iter()
            .map(|(id, path)| {
                let out = cover_path(covers_dir, *id);
                let color = std::panic::catch_unwind(|| make_cover(Path::new(path), &out))
                    .ok()
                    .flatten();
                (*id, color)
            })
            .collect();
        let mut c = db.conn.lock();
        let tx = c.transaction()?;
        {
            let mut st = tx.prepare_cached(
                "UPDATE albums SET cover_checked = 1, has_cover = ?, color = ? WHERE id = ?",
            )?;
            for (id, color) in &results {
                st.execute(params![color.is_some() as i64, color, id])?;
            }
        }
        tx.commit()?;
        progress(ScanProgress {
            phase: "covers",
            done: ((i + 1) * 64).min(total),
            total,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disc_folders_are_merged() {
        let a = album_key(
            Path::new("/m/Pink Floyd/The Wall/CD1/01.flac"),
            "The Wall",
            None,
        );
        let b = album_key(
            Path::new("/m/Pink Floyd/The Wall/Disc 2/01.flac"),
            "The Wall",
            None,
        );
        assert_eq!(a, b);
        let c = album_key(Path::new("/m/Other/The Wall/01.flac"), "The Wall", None);
        assert_ne!(a, c);
    }

    #[test]
    fn album_artist_groups_across_folders() {
        let a = album_key(Path::new("/x/a/1.mp3"), "Hits", Some("Various"));
        let b = album_key(Path::new("/y/b/2.mp3"), "hits", Some("various"));
        assert_eq!(a, b);
    }
}
