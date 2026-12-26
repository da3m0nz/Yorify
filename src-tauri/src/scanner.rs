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
    "flac", "mp3", "m4a", "mp4", "aac", "alac", "wav", "aif", "aiff", "ogg", "oga", "opus", "wv",
    "ape", "dsf", "dff", "caf",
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
    /// ReplayGain from tags: (track gain dB, track peak, album gain dB, album peak).
    pub rg: [Option<f64>; 4],
    /// For a CUE track: its range of the file in 1/75 s (end 0: to the end of the file).
    pub cue: Option<(i64, i64)>,
    /// Rating (0 to 5 stars) and play count from the file's tags.
    pub stats: (i64, i64),
    /// A CUE sheet inside the file's tags (CUESHEET), which splits it into songs.
    pub cuesheet: Option<String>,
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
pub(crate) fn album_dir(path: &Path) -> PathBuf {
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
            FileType::Ape => "APE",
            FileType::WavPack => "WavPack",
            FileType::Opus => "Opus",
            _ => return None,
        }
        .to_string(),
    )
}

/// Tags of a DSD file: DSF keeps an ID3v2 tag at `metadata_offset`, DSDIFF in an `ID3 ` chunk.
/// lofty doesn't read DSD files, so the tag is handed to it as a tag-only MP3 stream.
fn dsd_tagged(path: &Path) -> Option<(u32, u16, u64, Option<TaggedFile>)> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::io::BufReader::new(std::fs::File::open(path).ok()?);
    let is_dsf = path
        .extension()
        .map(|e| e.eq_ignore_ascii_case("dsf"))
        .unwrap_or(false);
    let (rate, channels, samples, id3) = if is_dsf {
        let h = dsd_file::dsf::read_header(&mut f).ok()?;
        let mut id3 = Vec::new();
        if h.metadata_offset > 0 && f.seek(SeekFrom::Start(h.metadata_offset)).is_ok() {
            let _ = (&mut f).take(16 << 20).read_to_end(&mut id3);
        }
        (h.sample_rate, h.channels as u16, h.sample_count, id3)
    } else {
        let h = dsd_file::dff::read_header(&mut f).ok()?;
        let id3 = dsd_file::dff::find_id3(&mut f, 16 << 20)
            .ok()
            .flatten()
            .unwrap_or_default();
        (h.sample_rate, h.channels as u16, h.sample_count(), id3)
    };
    let tags = (!id3.is_empty())
        .then(|| {
            Probe::new(std::io::Cursor::new(id3))
                .set_file_type(FileType::Mpeg)
                .options(
                    ParseOptions::new()
                        .read_properties(false)
                        .read_cover_art(false),
                )
                .read()
                .ok()
        })
        .flatten();
    Some((rate, channels, samples, tags))
}

pub fn is_dsd(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("dsf") || e.eq_ignore_ascii_case("dff"))
        .unwrap_or(false)
}

pub fn read_meta(path: &Path, mtime: i64, size: i64) -> TrackMeta {
    meta(path, path, mtime, size, true)
}

/// Reads `file` but names the song `name` (a song unpacked from an archive).
pub fn read_meta_named(file: &Path, name: &Path, mtime: i64, size: i64) -> TrackMeta {
    meta(file, name, mtime, size, true)
}

/// A song with only its file name, folder and size: for a file that crashed
/// Yorify while its tags were read (see `Journal`).
fn blank_meta(path: &Path, mtime: i64, size: i64) -> TrackMeta {
    meta(path, path, mtime, size, false)
}

fn meta(path: &Path, name: &Path, mtime: i64, size: i64, read_tags: bool) -> TrackMeta {
    let stem = name
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let unknown = || lofty::error::LoftyError::new(lofty::error::ErrorKind::UnknownFormat);
    let parsed = if read_tags {
        Probe::open(path).and_then(|p| {
            p.options(ParseOptions::new().read_cover_art(false))
                .guess_file_type()
                .map_err(lofty::error::LoftyError::from)?
                .read()
        })
    } else {
        Err(unknown())
    };

    let mut m = TrackMeta {
        path: name.to_string_lossy().to_string(),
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
        rg: [None; 4],
        stats: (0, 0),
        cue: None,
        cuesheet: None,
    };

    if read_tags && crate::ffmpeg::handles(path) {
        ffmpeg_meta(path, &mut m);
        return finish_meta(name, m);
    }
    let dsd = read_tags && is_dsd(path);
    let parsed = if dsd {
        match dsd_tagged(path) {
            Some((rate, channels, samples, tags)) => {
                m.sample_rate = Some(rate as i64);
                m.bit_depth = Some(1);
                m.channels = Some(channels as i64);
                m.duration_ms = (samples as f64 / rate.max(1) as f64 * 1000.0) as i64;
                m.bitrate = Some(rate as i64 * channels as i64 / 1000);
                m.codec = Some("DSD".into());
                tags.ok_or_else(unknown)
            }
            None => Err(unknown()),
        }
    } else {
        parsed
    };

    if let Ok(f) = parsed {
        if !dsd {
            let p = f.properties();
            m.duration_ms = p.duration().as_millis() as i64;
            m.sample_rate = p.sample_rate().map(|v| v as i64);
            m.bit_depth = p.bit_depth().map(|v| v as i64);
            m.bitrate = p.audio_bitrate().map(|v| v as i64);
            m.channels = p.channels().map(|v| v as i64);
            m.codec = codec_name(&f);
        }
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
            m.rg = replaygain_tags(tag);
            m.stats = crate::tags::read_stats(tag);
            m.cuesheet = ["CUESHEET", "Cuesheet"]
                .iter()
                .find_map(|k| tag.get_string(&ItemKey::Unknown(k.to_string())))
                .filter(|c| c.contains("TRACK"))
                .map(str::to_string);
            if tag.tag_type() == lofty::tag::TagType::Id3v2 {
                if let Some(s) = crate::tags::read_popm(path) {
                    m.stats = s;
                }
            }
        }
    }
    finish_meta(name, m)
}

fn finish_meta(path: &Path, mut m: TrackMeta) -> TrackMeta {
    // Songs inside an archive are named and grouped as if the archive were a folder.
    let folder = crate::container::as_folder(&path.to_string_lossy());
    let path = folder.as_deref().unwrap_or(path);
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

/// Properties and tags of a file only ffmpeg can read.
fn ffmpeg_meta(path: &Path, m: &mut TrackMeta) {
    let Some(info) = crate::ffmpeg::probe(path) else { return };
    m.duration_ms = info.duration_ms;
    m.sample_rate = Some(info.sample_rate as i64);
    m.channels = Some(info.channels as i64);
    m.bit_depth = info.bit_depth;
    m.bitrate = info.bitrate;
    m.codec = Some(info.codec.clone());
    let tag = |keys: &[&str]| keys.iter().find_map(|k| info.tags.get(*k)).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let number = |keys: &[&str]| tag(keys).and_then(|v| v.split('/').next().and_then(|n| n.trim().parse::<i64>().ok()));
    if let Some(t) = tag(&["title"]) {
        m.title = t;
    }
    if let Some(a) = tag(&["artist", "author"]) {
        m.artist = a;
    }
    m.album = tag(&["album", "wm/albumtitle"]).unwrap_or_default();
    m.album_artist = tag(&["album_artist", "albumartist", "album artist", "wm/albumartist"]);
    m.genre = tag(&["genre", "wm/genre"]);
    m.year = tag(&["date", "year", "wm/year"]).and_then(|d| d.get(..4).and_then(|y| y.parse().ok())).filter(|y: &i64| *y > 0);
    m.track_no = number(&["track", "tracknumber", "wm/tracknumber"]);
    m.disc_no = number(&["disc", "discnumber", "wm/partofset"]);
    let gain = |k: &str| tag(&[k]).and_then(|v| v.trim_end_matches("dB").trim().parse::<f64>().ok());
    m.rg = [
        gain("replaygain_track_gain"),
        gain("replaygain_track_peak"),
        gain("replaygain_album_gain"),
        gain("replaygain_album_peak"),
    ];
    m.cuesheet = tag(&["cuesheet"]).filter(|c| c.contains("TRACK"));
}

/// Songs of a CUE sheet: the file's own properties and tags, with titles,
/// artists and ranges from the sheet.
pub fn read_cue_metas(
    audio: &Path,
    sheet: &crate::cue::Sheet,
    mtime: i64,
    size: i64,
) -> Vec<TrackMeta> {
    use crate::cue::FRAMES_PER_SEC;
    let base = read_meta(audio, mtime, size);
    let file_frames = (base.duration_ms.max(0) as u64) * FRAMES_PER_SEC / 1000;
    let album = sheet.title.clone().unwrap_or_else(|| base.album.clone());
    let album_artist = sheet
        .performer
        .clone()
        .or_else(|| base.album_artist.clone());
    let album_id = album_key(audio, &album, album_artist.as_deref());
    sheet
        .tracks
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let end = sheet.tracks.get(i + 1).map(|x| x.start);
            let frames = end.unwrap_or(file_frames).saturating_sub(t.start);
            TrackMeta {
                path: crate::cue::track_path(audio, t.number),
                title: t
                    .title
                    .clone()
                    .unwrap_or_else(|| format!("Track {}", t.number)),
                artist: t
                    .performer
                    .clone()
                    .or_else(|| sheet.performer.clone())
                    .unwrap_or_else(|| base.artist.clone()),
                album: album.clone(),
                album_artist: album_artist.clone(),
                genre: sheet.genre.clone().or_else(|| base.genre.clone()),
                year: sheet.year.or(base.year),
                track_no: Some(t.number),
                disc_no: sheet.disc.or(base.disc_no),
                duration_ms: (frames * 1000 / FRAMES_PER_SEC) as i64,
                album_id,
                // The file's own track gain covers the whole disc, so only its album gain applies.
                rg: [
                    t.gain,
                    t.peak,
                    sheet.album_gain.or(base.rg[2]).or(base.rg[0]),
                    sheet.album_peak.or(base.rg[3]).or(base.rg[1]),
                ],
                cue: Some((t.start as i64, end.map(|e| e as i64).unwrap_or(0))),
                stats: (0, 0),
                cuesheet: None,
                ..base.clone()
            }
        })
        .collect()
}

fn is_cue(path: &Path) -> bool {
    path.extension()
        .map(|e| e.eq_ignore_ascii_case("cue"))
        .unwrap_or(false)
}

/// A song to index: a file, or one track of a CUE sheet.
enum Item {
    File(PathBuf),
    Cue(PathBuf, std::sync::Arc<crate::cue::Sheet>, usize),
}

/// Reads the CUE sheets found in a scan. The audio files they cover are taken out of
/// `files` and replaced by one entry per track (path, stamp of file + sheet).
fn cue_items(
    cues: &[(PathBuf, i64, i64)],
    files: &mut Vec<(PathBuf, i64, i64)>,
) -> Vec<(String, i64, i64, Item)> {
    let mut out = vec![];
    let mut covered: HashSet<PathBuf> = HashSet::new();
    for (cue, cue_mtime, cue_size) in cues {
        let Ok(bytes) = std::fs::read(cue) else {
            continue;
        };
        let Some(sheet) = crate::cue::parse(&crate::lyrics::decode(&bytes)) else {
            continue;
        };
        let Some(audio) = crate::cue::resolve(cue, &sheet, is_audio) else {
            continue;
        };
        if covered.contains(&audio) {
            continue;
        }
        let Some((_, m, s)) = files.iter().find(|(p, _, _)| *p == audio).cloned() else {
            continue;
        };
        covered.insert(audio.clone());
        let sheet = std::sync::Arc::new(sheet);
        let (mtime, size) = (m.max(*cue_mtime), s + cue_size);
        for (i, t) in sheet.tracks.iter().enumerate() {
            out.push((
                crate::cue::track_path(&audio, t.number),
                mtime,
                size,
                Item::Cue(audio.clone(), sheet.clone(), i),
            ));
        }
    }
    files.retain(|(p, _, _)| !covered.contains(p));
    out
}

pub fn is_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| AUDIO_EXTS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
        || (crate::ffmpeg::handles(path) && crate::ffmpeg::tools().is_some())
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

/// Reads ReplayGain from tags: REPLAYGAIN_* ("-6.54 dB", "0.98") or Opus R128_* (Q7.8 relative
/// to -23 LUFS, converted to the ReplayGain reference of -18 LUFS).
fn replaygain_tags(tag: &lofty::tag::Tag) -> [Option<f64>; 4] {
    let num = |k: ItemKey| {
        tag.get_string(&k).and_then(|v| {
            v.trim()
                .trim_end_matches("dB")
                .trim_end_matches("db")
                .trim()
                .parse::<f64>()
                .ok()
        })
    };
    let r128 = |k: &str| {
        tag.get_string(&ItemKey::Unknown(k.into()))
            .and_then(|v| v.trim().parse::<f64>().ok())
            .map(|q| q / 256.0 + 5.0)
    };
    [
        num(ItemKey::ReplayGainTrackGain).or_else(|| r128("R128_TRACK_GAIN")),
        num(ItemKey::ReplayGainTrackPeak),
        num(ItemKey::ReplayGainAlbumGain).or_else(|| r128("R128_ALBUM_GAIN")),
        num(ItemKey::ReplayGainAlbumPeak),
    ]
}

/// Inserts or updates tracks. Play counts, favorites and the date added are kept;
/// ReplayGain from Yorify's own analysis is kept when the file has no ReplayGain tags.
pub fn upsert_tracks(
    db: &Db,
    metas: &[TrackMeta],
    now: i64,
    external: bool,
) -> rusqlite::Result<()> {
    let mut c = db.conn.lock();
    let tx = c.transaction()?;
    {
        let mut st = tx.prepare_cached(
            "INSERT INTO tracks (path, mtime, size, title, artist, album, album_artist, genre, year,
                track_no, disc_no, duration_ms, sample_rate, bit_depth, bitrate, channels, codec,
                album_id, added_at, rg_track_gain, rg_track_peak, rg_album_gain, rg_album_peak, external,
                cue_start, cue_end, rating, play_count)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28)
             ON CONFLICT(path) DO UPDATE SET
                mtime=excluded.mtime, size=excluded.size, title=excluded.title,
                artist=excluded.artist, album=excluded.album, album_artist=excluded.album_artist,
                genre=excluded.genre, year=excluded.year, track_no=excluded.track_no,
                disc_no=excluded.disc_no, duration_ms=excluded.duration_ms,
                sample_rate=excluded.sample_rate, bit_depth=excluded.bit_depth,
                bitrate=excluded.bitrate, channels=excluded.channels, codec=excluded.codec,
                album_id=excluded.album_id,
                cue_start=excluded.cue_start, cue_end=excluded.cue_end,
                analyzed=CASE WHEN duration_ms = excluded.duration_ms THEN analyzed ELSE 0 END,
                rating=CASE WHEN rating = 0 THEN excluded.rating ELSE rating END,
                play_count=MAX(play_count, excluded.play_count),
                rg_track_gain=COALESCE(excluded.rg_track_gain, rg_track_gain),
                rg_track_peak=COALESCE(excluded.rg_track_peak, rg_track_peak),
                rg_album_gain=COALESCE(excluded.rg_album_gain, rg_album_gain),
                rg_album_peak=COALESCE(excluded.rg_album_peak, rg_album_peak)",
        )?;
        for m in metas {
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
                now,
                m.rg[0],
                m.rg[1],
                m.rg[2],
                m.rg[3],
                external as i64,
                m.cue.map(|c| c.0),
                m.cue.map(|c| c.1),
                m.stats.0,
                m.stats.1
            ])?;
        }
    }
    tx.commit()
}

/// The threads that read tags and artwork: at most 8 (more only fight over the
/// disk), each with a large stack, since a few damaged files nest their tags deeply.
fn pool() -> &'static rayon::ThreadPool {
    static POOL: std::sync::OnceLock<rayon::ThreadPool> = std::sync::OnceLock::new();
    POOL.get_or_init(|| {
        let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(8);
        rayon::ThreadPoolBuilder::new()
            .num_threads(n)
            .stack_size(32 << 20)
            .thread_name(|i| format!("yorify-scan-{i}"))
            .build()
            .expect("scan threads")
    })
}

/// Crash recovery. Running out of memory or stack on a damaged file stops the
/// whole app and can't be caught, so the scan writes down what it is about to
/// read. After such a crash, the files of the unfinished batch are read again
/// one at a time, and a file that crashes on its own is skipped from then on.
struct Journal {
    batch: PathBuf,
    current: PathBuf,
    skip: PathBuf,
}

fn lines(p: &Path) -> HashSet<String> {
    std::fs::read_to_string(p)
        .map(|s| s.lines().filter(|l| !l.is_empty()).map(String::from).collect())
        .unwrap_or_default()
}

impl Journal {
    fn new(dir: &Path, kind: &str) -> Self {
        Journal {
            batch: dir.join(format!("scan-{kind}-batch.txt")),
            current: dir.join(format!("scan-{kind}-current.txt")),
            skip: dir.join(format!("scan-{kind}-skip.txt")),
        }
    }

    /// Reads what an earlier crash left: the files to read one at a time, and
    /// the files to skip.
    fn recover(&self) -> (HashSet<String>, HashSet<String>) {
        let mut skip = lines(&self.skip);
        if let Ok(c) = std::fs::read_to_string(&self.current) {
            let c = c.trim().to_string();
            if !c.is_empty() && skip.insert(c.clone()) {
                log::warn!("skipping {c}: it stopped Yorify while it was read");
                let all: Vec<&str> = skip.iter().map(String::as_str).collect();
                let _ = std::fs::write(&self.skip, all.join("\n"));
            }
            let _ = std::fs::remove_file(&self.current);
        }
        let suspects = lines(&self.batch)
            .into_iter()
            .filter(|k| !skip.contains(k))
            .collect();
        let _ = std::fs::remove_file(&self.batch);
        (suspects, skip)
    }

    fn begin_batch<'a>(&self, keys: impl Iterator<Item = &'a str>) {
        let _ = std::fs::write(&self.batch, keys.collect::<Vec<_>>().join("\n"));
    }
    fn end_batch(&self) {
        let _ = std::fs::remove_file(&self.batch);
    }
    fn begin_one(&self, key: &str) {
        let _ = std::fs::write(&self.current, key);
    }
    fn end_one(&self) {
        let _ = std::fs::remove_file(&self.current);
    }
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
    let mut cues: Vec<(PathBuf, i64, i64)> = Vec::new();
    for root in roots {
        for entry in WalkDir::new(root)
            .follow_links(true)
            .into_iter()
            .filter_map(Result::ok)
        {
            if entry.file_type().is_file() && is_cue(entry.path()) {
                if let Ok(md) = entry.metadata() {
                    let (mtime, size) = file_stamp(&md);
                    cues.push((entry.into_path(), mtime, size));
                }
            } else if entry.file_type().is_file()
                && (is_audio(entry.path()) || crate::container::is_container(entry.path()))
            {
                if let Ok(md) = entry.metadata() {
                    let (mtime, size) = file_stamp(&md);
                    files.push((entry.into_path(), mtime, size));
                    if files.len().is_multiple_of(2000) {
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
    let mut items = cue_items(&cues, &mut files);
    items.extend(
        files
            .into_iter()
            .map(|(p, m, s)| (p.to_string_lossy().to_string(), m, s, Item::File(p))),
    );
    summary.found = items.len();

    // 2. Compare with what is already indexed.
    let existing: HashMap<String, (i64, i64)> = {
        let c = db.conn.lock();
        let mut st = c.prepare("SELECT path, mtime, size FROM tracks")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?))))?;
        rows.collect::<Result<_, _>>()?
    };
    // Files dropped onto the app live outside the library folders.
    let external: HashSet<String> = {
        let c = db.conn.lock();
        let mut st = c.prepare("SELECT path FROM tracks WHERE external = 1")?;
        let rows = st.query_map([], |r| r.get::<_, String>(0))?;
        rows.collect::<Result<_, _>>()?
    };
    let seen: HashSet<String> = items.iter().map(|(k, ..)| k.clone()).collect();
    // A file split into songs (its own CUE sheet, an archive, a disc image) is
    // indexed as file#1, file#zip:…, file#sacd:…: its stamp is on those rows.
    let split_stamps: HashMap<&str, (i64, i64)> = existing
        .iter()
        .filter(|(p, _)| crate::cue::is_virtual(p))
        .map(|(p, st)| (crate::cue::real_path(p), *st))
        .collect();
    let changed: Vec<&(String, i64, i64, Item)> = items
        .iter()
        .filter(|(k, m, s, _)| {
            existing.get(k) != Some(&(*m, *s)) && split_stamps.get(k.as_str()) != Some(&(*m, *s))
        })
        .collect();

    // Tracks that disappeared. A root that is currently missing (e.g. an unplugged
    // external drive) is left alone so the library isn't wiped.
    let live_roots: Vec<&String> = roots.iter().filter(|r| Path::new(r).exists()).collect();
    let removed: Vec<&String> = existing
        .keys()
        .filter(|p| !seen.contains(*p))
        // Songs of a file with its own CUE sheet: kept while the file is (see tidy_split_files).
        .filter(|p| !(crate::cue::is_virtual(p) && seen.contains(crate::cue::real_path(p))))
        .filter(|p| !external.contains(*p) || !Path::new(crate::cue::real_path(p)).exists())
        .filter(|p| {
            external.contains(*p) || {
                let under_live = live_roots.iter().any(|r| Path::new(p).starts_with(r));
                let under_any = roots.iter().any(|r| Path::new(p).starts_with(r));
                under_live || !under_any
            }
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
    let journal = Journal::new(covers_dir.parent().unwrap_or(covers_dir), "read");
    let (suspects, skip) = journal.recover();
    // A file gives one song, or several when it carries its own CUE sheet.
    let read = |(k, m, s, item): &&(String, i64, i64, Item)| -> Option<Vec<TrackMeta>> {
        if skip.contains(k) {
            return match item {
                Item::File(p) => Some(vec![blank_meta(p, *m, *s)]),
                Item::Cue(..) => None,
            };
        }
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match item {
            Item::File(p) if crate::container::is_container(p) => Some(crate::container::metas(p, *m, *s)),
            Item::File(p) => {
                let meta = read_meta(p, *m, *s);
                let sheet = meta.cuesheet.as_deref().and_then(crate::cue::parse).filter(|s| s.tracks.len() > 1);
                Some(match sheet {
                    Some(sheet) => read_cue_metas(p, &sheet, *m, *s),
                    None => vec![meta],
                })
            }
            Item::Cue(audio, sheet, i) => {
                let mut metas = read_cue_metas(audio, sheet, *m, *s);
                (*i < metas.len()).then(|| vec![metas.swap_remove(*i)])
            }
        }))
        .unwrap_or_else(|_| {
            log::warn!("couldn't read {k}");
            None
        })
    };
    let (risky, changed): (Vec<_>, Vec<_>) = changed.into_iter().partition(|(k, ..)| suspects.contains(k));
    let mut done = 0;
    // Files that were being read when Yorify stopped last time: one at a time.
    for item in &risky {
        journal.begin_one(&item.0);
        let meta = pool().install(|| read(&item));
        journal.end_one();
        match meta {
            Some(metas) => {
                upsert_tracks(db, &metas, now, false)?;
                tidy_split_files(db, std::slice::from_ref(item), &metas)?;
                summary.updated += metas.len();
            }
            None => summary.errors += 1,
        }
        done += 1;
    }
    for chunk in changed.chunks(BATCH) {
        journal.begin_batch(chunk.iter().map(|(k, ..)| k.as_str()));
        let read_ok: Vec<Vec<TrackMeta>> = pool().install(|| chunk.par_iter().filter_map(read).collect());
        summary.errors += chunk.len() - read_ok.len();
        let metas: Vec<TrackMeta> = read_ok.into_iter().flatten().collect();
        upsert_tracks(db, &metas, now, false)?;
        tidy_split_files(db, chunk, &metas)?;
        journal.end_batch();
        summary.updated += metas.len();
        done += chunk.len();
        progress(ScanProgress {
            phase: "read",
            done,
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

/// After reading files: drops the rows a file no longer gives, as when a CUE
/// sheet was added to its tags (the whole-file row goes) or taken out (its songs go).
fn tidy_split_files(db: &Db, items: &[&(String, i64, i64, Item)], metas: &[TrackMeta]) -> rusqlite::Result<()> {
    let made: HashSet<&str> = metas.iter().map(|m| m.path.as_str()).collect();
    let mut c = db.conn.lock();
    let tx = c.transaction()?;
    {
        // Paths "file#…" sort between "file#" and "file$".
        let mut st = tx.prepare_cached("SELECT path FROM tracks WHERE path = ?1 OR (path > ?1 || '#' AND path < ?1 || '$')")?;
        let mut del = tx.prepare_cached("DELETE FROM tracks WHERE path = ?")?;
        for (k, _, _, item) in items {
            if !matches!(item, Item::File(_)) {
                continue;
            }
            let rows: Vec<String> = st.query_map([k], |r| r.get(0))?.collect::<Result<_, _>>()?;
            for p in rows {
                if !made.contains(p.as_str()) {
                    del.execute([&p])?;
                }
            }
        }
    }
    tx.commit()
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
                -- The label of the album's best track (DSD first, then bit depth, then rate).
                (SELECT CASE
                        WHEN b.codec = 'DSD' THEN 'DSD' || (b.sample_rate / 44100)
                        WHEN b.bit_depth IS NOT NULL AND b.sample_rate IS NOT NULL
                            THEN b.codec || ' ' || b.bit_depth || '/' || printf('%g', b.sample_rate / 1000.0)
                        ELSE b.codec END
                 FROM tracks b WHERE b.album_id = tracks.album_id
                 ORDER BY (b.codec = 'DSD') DESC, COALESCE(b.bit_depth, 0) DESC, COALESCE(b.sample_rate, 0) DESC
                 LIMIT 1)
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
pub(crate) const IMG_EXTS: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "bmp"];
const MAX_IMAGE_BYTES: u64 = 40 << 20;

/// The folder's own picture: `cover.jpg`, `folder.png` and the like (any image
/// whose name says it's the cover). With `any`, falls back to the first image.
pub(crate) fn dir_image(dir: &Path, any: bool) -> Option<PathBuf> {
    {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return None;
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
        // Booklet scans can be hundreds of megabytes; artwork never is.
        let mut images: Vec<PathBuf> = images
            .into_iter()
            .filter(|p| std::fs::metadata(p).map(|m| m.len() <= MAX_IMAGE_BYTES).unwrap_or(false))
            .collect();
        images.sort();
        let stem = |p: &PathBuf| {
            p.file_stem()
                .and_then(|s| s.to_str())
                .map(|s| s.to_lowercase())
                .unwrap_or_default()
        };
        let named = images
            .iter()
            .find(|p| COVER_NAMES.contains(&stem(p).as_str()))
            .or_else(|| {
                images
                    .iter()
                    .find(|p| ["cover", "front", "folder"].iter().any(|w| stem(p).contains(w)))
            });
        if any { named.or(images.first()).cloned() } else { named.cloned() }
    }
}

pub(crate) fn folder_image(track: &Path) -> Option<PathBuf> {
    let dirs = [track.parent()?.to_path_buf(), album_dir(track)];
    // A picture named as the cover beats any other image in either folder.
    for any in [false, true] {
        if let Some(p) = dirs.iter().find_map(|d| dir_image(d, any)) {
            return Some(p);
        }
    }
    None
}

/// Whether `path` is a picture file that could be a folder's artwork.
pub fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| IMG_EXTS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

pub(crate) fn embedded_image(track: &Path) -> Option<Vec<u8>> {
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
    // Other formats: refuse pictures that would take more than 256 MB to decode.
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(256 << 20);
    limits.max_image_width = Some(12_000);
    limits.max_image_height = Some(12_000);
    let mut r = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    r.limits(limits);
    r.decode().ok().map(|i| i.into_rgb8())
}

fn make_cover(track: &Path, out: &Path) -> Option<String> {
    // A cover picture you put in the folder wins over the one inside the files;
    // other images in the folder are used only when the files have none.
    let dirs = [track.parent().map(Path::to_path_buf), Some(album_dir(track))];
    let named = dirs.iter().flatten().find_map(|d| dir_image(d, false));
    let bytes = named
        .and_then(|p| std::fs::read(p).ok())
        .or_else(|| embedded_image(track))
        .or_else(|| folder_image(track).and_then(|p| std::fs::read(p).ok()))?;
    cover_from_bytes(&bytes, out)
}

/// Artwork for a folder shown as a playlist, from its own cover picture:
/// a thumbnail in `covers/folders`, remade when the picture changes. Returns its name.
pub fn folder_art(covers_dir: &Path, dir: &Path) -> Option<String> {
    let img = dir_image(dir, false)?;
    let key = format!("{:016x}", fnv1a(&img.to_string_lossy()) as u64);
    let out = covers_dir.join("folders").join(format!("{key}.jpg"));
    let changed = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    if changed(&out).is_none() || changed(&img) > changed(&out) {
        std::fs::create_dir_all(out.parent()?).ok()?;
        let bytes = std::fs::read(&img).ok()?;
        cover_from_bytes(&bytes, &out)?;
    }
    Some(key)
}

/// Marks the albums with songs in `dir`, or one folder below it (CD1, CD2),
/// for new artwork.
pub fn recheck_covers_in(db: &Db, dir: &Path) -> rusqlite::Result<usize> {
    let mut d = dir.to_string_lossy().to_string();
    let sep = if d.contains('\\') && !d.contains('/') { '\\' } else { '/' };
    if !d.ends_with(sep) {
        d.push(sep);
    }
    let ids: Vec<i64> = {
        let c = db.conn.lock();
        let mut st = c.prepare("SELECT path, album_id FROM tracks WHERE substr(path, 1, length(?1)) = ?1")?;
        let rows = st.query_map([&d], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        let mut ids: Vec<i64> = rows
            .filter_map(Result::ok)
            .filter(|(p, _)| p[d.len()..].matches(['/', '\\']).count() <= 1)
            .map(|(_, id)| id)
            .collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    };
    let c = db.conn.lock();
    let mut st = c.prepare_cached("UPDATE albums SET cover_checked = 0 WHERE id = ?")?;
    for id in &ids {
        st.execute([id])?;
    }
    Ok(ids.len())
}

/// Turns any image into the 512 px artwork thumbnail; returns its accent colour.
pub fn cover_from_bytes(bytes: &[u8], out: &Path) -> Option<String> {
    use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
    let rgb = decode_rgb(bytes)?;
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

/// Uses `bytes` as an album's artwork (chosen online or dropped in). The
/// picture is kept, so it stays when the album's artwork is made again (after
/// a tag edit, for example) until the files or the folder get a newer one.
pub fn set_album_cover(
    db: &Db,
    covers_dir: &Path,
    album_id: i64,
    bytes: &[u8],
) -> Result<(), String> {
    std::fs::create_dir_all(covers_dir).ok();
    let color = cover_from_bytes(bytes, &cover_path(covers_dir, album_id))
        .ok_or("this image couldn't be read")?;
    let chosen = chosen_cover_path(covers_dir, album_id);
    std::fs::create_dir_all(chosen.parent().unwrap_or(covers_dir)).ok();
    std::fs::write(&chosen, bytes).map_err(|e| e.to_string())?;
    db.conn
        .lock()
        .execute(
            "UPDATE albums SET has_cover = 1, cover_checked = 1, color = ? WHERE id = ?",
            params![color, album_id],
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn cover_path(covers_dir: &Path, album_id: i64) -> PathBuf {
    covers_dir.join(format!("{album_id:016x}.jpg"))
}

/// The picture someone chose for an album, as they gave it.
pub fn chosen_cover_path(covers_dir: &Path, album_id: i64) -> PathBuf {
    covers_dir.join("chosen").join(format!("{album_id:016x}"))
}

/// Forgets the picture chosen for an album (new artwork went into its files).
pub fn forget_chosen_cover(covers_dir: &Path, album_id: i64) {
    let _ = std::fs::remove_file(chosen_cover_path(covers_dir, album_id));
}

/// Keeps a chosen picture with its songs when they move to another album
/// (their album or artist tag changed).
pub fn move_chosen_cover(covers_dir: &Path, from: i64, to: i64) {
    let old = chosen_cover_path(covers_dir, from);
    let new = chosen_cover_path(covers_dir, to);
    if from != to && old.exists() && !new.exists() {
        let _ = std::fs::copy(&old, &new);
    }
}

/// The chosen picture for an album, unless the folder has a newer one.
fn chosen_cover(covers_dir: &Path, album_id: i64, track: &str) -> Option<Vec<u8>> {
    let chosen = chosen_cover_path(covers_dir, album_id);
    let when = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let picked = when(&chosen)?;
    let real = Path::new(crate::cue::real_path(track));
    if crate::container::split(track).is_none() {
        if let Some(folder) = folder_image(real) {
            if when(&folder).is_some_and(|t| t > picked) {
                let _ = std::fs::remove_file(&chosen);
                return None;
            }
        }
    }
    std::fs::read(&chosen).ok()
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
    let journal = Journal::new(covers_dir.parent().unwrap_or(covers_dir), "covers");
    let (suspects, skip) = journal.recover();
    let make = |(id, path): &(i64, String)| -> (i64, Option<String>) {
        if skip.contains(&id.to_string()) {
            return (*id, None);
        }
        let out = cover_path(covers_dir, *id);
        if let Some(bytes) = chosen_cover(covers_dir, *id, path) {
            if let Some(color) = cover_from_bytes(&bytes, &out) {
                return (*id, Some(color));
            }
        }
        let color = std::panic::catch_unwind(|| match crate::container::split(path) {
            Some(_) => crate::container::cover(path).and_then(|b| cover_from_bytes(&b, &out)),
            None => make_cover(Path::new(crate::cue::real_path(path)), &out),
        })
            .ok()
            .flatten();
        (*id, color)
    };
    let save = |results: &[(i64, Option<String>)]| -> rusqlite::Result<()> {
        let mut c = db.conn.lock();
        let tx = c.transaction()?;
        {
            let mut st = tx.prepare_cached(
                "UPDATE albums SET cover_checked = 1, has_cover = ?, color = ? WHERE id = ?",
            )?;
            for (id, color) in results {
                st.execute(params![color.is_some() as i64, color, id])?;
            }
        }
        tx.commit()
    };
    let (risky, todo): (Vec<_>, Vec<_>) = todo.into_iter().partition(|(id, _)| suspects.contains(&id.to_string()));
    for item in &risky {
        journal.begin_one(&item.0.to_string());
        let r = pool().install(|| make(item));
        journal.end_one();
        save(&[r])?;
    }
    let mut done = 0;
    for chunk in todo.chunks(64) {
        let ids: Vec<String> = chunk.iter().map(|(id, _)| id.to_string()).collect();
        journal.begin_batch(ids.iter().map(String::as_str));
        let results: Vec<(i64, Option<String>)> = pool().install(|| chunk.par_iter().map(make).collect());
        save(&results)?;
        journal.end_batch();
        done += chunk.len();
        progress(ScanProgress {
            phase: "covers",
            done,
            total,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_pictures() {
        let dir = std::env::temp_dir().join(format!("yorify-art-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("CD1")).unwrap();
        let png = |p: &Path, c: [u8; 3]| image::RgbImage::from_pixel(64, 64, image::Rgb(c)).save(p).unwrap();
        png(&dir.join("booklet-01.png"), [0, 0, 255]);
        let song = dir.join("CD1").join("01.flac");
        // No cover-named picture: only "any image" finds the booklet.
        assert_eq!(dir_image(&dir, false), None);
        assert_eq!(folder_image(&song), Some(dir.join("booklet-01.png")));
        // A picture named cover wins, in any supported format, even one folder up.
        png(&dir.join("Cover.bmp"), [255, 0, 0]);
        assert_eq!(dir_image(&dir, false), Some(dir.join("Cover.bmp")));
        assert_eq!(folder_image(&song), Some(dir.join("Cover.bmp")));
        // A playlist folder's own picture becomes a thumbnail, remade when it changes.
        let covers = dir.join("covers");
        let key = folder_art(&covers, &dir).unwrap();
        let thumb = covers.join("folders").join(format!("{key}.jpg"));
        assert!(thumb.exists());
        assert_eq!(folder_art(&covers, &dir.join("CD1")), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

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
