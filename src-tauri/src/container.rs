//! Files that hold several songs: ZIP archives and SACD disc images.
//!
//! Their songs get paths that name the song inside the file:
//! `music.zip#zip:CD1/01 Intro.flac` and `disc.iso#sacd:2/3` (stereo area,
//! track 3; `m` for the multichannel area). Like CUE songs (`album.flac#3`),
//! they sort right after the file's own path, so the scanner keeps and tidies
//! them per file.
//!
//! A song inside a ZIP archive is unpacked into a cache folder when it plays.
//! Plain-DSD SACD tracks play straight from the image (see `sacd.rs`).

use crate::scanner::TrackMeta;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const ZIP_MARK: &str = "#zip:";
const SACD_MARK: &str = "#sacd:";
/// The unpacked songs' cache stays under this size.
const CACHE_LIMIT: u64 = 2 << 30;
/// Songs larger than this inside an archive are skipped.
const MAX_ENTRY: u64 = 2 << 30;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Inner<'a> {
    Zip(&'a str),
    /// Area ('2' stereo, 'm' multichannel) and track number from 1.
    Sacd(char, usize),
}

fn ext_is(path: &str, want: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(want))
}

/// Splits a song path into the file on disk and the song inside it.
pub fn split(path: &str) -> Option<(&str, Inner<'_>)> {
    if let Some(i) = path.find(ZIP_MARK) {
        let file = &path[..i];
        if ext_is(file, "zip") {
            return Some((file, Inner::Zip(&path[i + ZIP_MARK.len()..])));
        }
    }
    if let Some(i) = path.rfind(SACD_MARK) {
        let file = &path[..i];
        let (area, n) = path[i + SACD_MARK.len()..].split_once('/')?;
        let area = match area {
            "2" => '2',
            "m" => 'm',
            _ => return None,
        };
        if ext_is(file, "iso") {
            return Some((file, Inner::Sacd(area, n.parse().ok()?)));
        }
    }
    None
}

pub fn zip_path(zip: &str, entry: &str) -> String {
    format!("{zip}{ZIP_MARK}{entry}")
}

pub fn sacd_path(iso: &str, multichannel: bool, n: usize) -> String {
    format!("{iso}{SACD_MARK}{}/{n}", if multichannel { "m" } else { "2" })
}

/// ZIP archives and disc images, which the scanner looks inside.
pub fn is_container(path: &Path) -> bool {
    let p = path.to_string_lossy();
    ext_is(&p, "zip") || ext_is(&p, "iso")
}

/// Where a song sits as if its archive were a folder: `music.zip#zip:CD1/01.flac`
/// → `music/CD1/01.flac`. Used to name and group albums.
pub fn as_folder(path: &str) -> Option<PathBuf> {
    let (file, inner) = split(path)?;
    let base = Path::new(file).with_extension("");
    Some(match inner {
        Inner::Zip(entry) => base.join(entry),
        Inner::Sacd(_, n) => base.join(format!("{n}.dsf")),
    })
}

// ------------------------------------------------------------------ cache

pub fn cache_dir() -> PathBuf {
    std::env::temp_dir().join("yorify-unpacked")
}

pub fn cache_key(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn stamp(path: &str) -> String {
    std::fs::metadata(path)
        .map(|m| {
            let t = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            format!("{t}:{}", m.len())
        })
        .unwrap_or_default()
}

/// Writes a cache file in one piece (another thread may be making the same one).
pub fn store(out: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = out.parent().ok_or("bad cache path")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    tidy(dir, bytes.len() as u64);
    let tmp = out.with_extension(format!("part{}", fastrand::u32(..)));
    std::fs::File::create(&tmp)
        .and_then(|mut f| f.write_all(bytes))
        .map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, out).map_err(|e| e.to_string())
}

/// Removes the oldest cached songs until `incoming` more bytes fit.
fn tidy(dir: &Path, incoming: u64) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = rd
        .filter_map(Result::ok)
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            Some((m.accessed().or_else(|_| m.modified()).ok()?, m.len(), e.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum::<u64>() + incoming;
    files.sort();
    for (_, len, p) in files {
        if total <= CACHE_LIMIT {
            break;
        }
        if std::fs::remove_file(&p).is_ok() {
            total -= len;
        }
    }
}

// ------------------------------------------------------------------ ZIP

fn open_zip(zip: &str) -> Result<zip::ZipArchive<std::io::BufReader<std::fs::File>>, String> {
    let f = std::fs::File::open(zip).map_err(|e| e.to_string())?;
    zip::ZipArchive::new(std::io::BufReader::new(f)).map_err(|e| e.to_string())
}

fn read_entry(zip: &str, entry: &str) -> Result<Vec<u8>, String> {
    let mut a = open_zip(zip)?;
    let mut f = a.by_name(entry).map_err(|e| e.to_string())?;
    if f.size() > MAX_ENTRY {
        return Err("this song is too large to unpack".into());
    }
    let mut out = Vec::with_capacity(f.size() as usize);
    f.read_to_end(&mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

/// The song unpacked into the cache, ready to decode.
pub fn unpack(zip: &str, entry: &str) -> Result<PathBuf, String> {
    let ext = Path::new(entry).extension().and_then(|e| e.to_str()).unwrap_or("bin").to_ascii_lowercase();
    let key = cache_key(&format!("{zip}|{entry}|{}", stamp(zip)));
    let out = cache_dir().join(format!("{key:016x}.{ext}"));
    if !out.is_file() {
        store(&out, &read_entry(zip, entry)?)?;
    }
    Ok(out)
}

/// Audio files inside an archive (CUE sheets and nested archives are left out).
pub fn zip_songs(zip: &str) -> Vec<String> {
    let Ok(mut a) = open_zip(zip) else { return vec![] };
    let mut out = vec![];
    for i in 0..a.len() {
        let Ok(f) = a.by_index(i) else { continue };
        let Ok(name) = f.name().map(|n| n.to_string()) else { continue };
        if f.is_dir() || f.size() > MAX_ENTRY || f.enclosed_name().is_none() {
            continue;
        }
        let p = Path::new(&name);
        if crate::scanner::is_audio(p) && !is_container(p) {
            out.push(name);
        }
    }
    out.sort();
    out
}

fn zip_metas(zip: &Path, mtime: i64, size: i64) -> Vec<TrackMeta> {
    let file = zip.to_string_lossy().to_string();
    let scratch = cache_dir().join("scan");
    let _ = std::fs::create_dir_all(&scratch);
    zip_songs(&file)
        .into_iter()
        .filter_map(|entry| {
            let bytes = read_entry(&file, &entry).ok()?;
            let ext = Path::new(&entry).extension()?.to_str()?.to_ascii_lowercase();
            let tmp = scratch.join(format!("{:016x}.{ext}", cache_key(&format!("{file}|{entry}"))));
            std::fs::write(&tmp, &bytes).ok()?;
            let name = zip_path(&file, &entry);
            let mut m = crate::scanner::read_meta_named(&tmp, Path::new(&name), mtime, size);
            let _ = std::fs::remove_file(&tmp);
            // A CUE sheet inside a song inside an archive is one level too many.
            m.cuesheet = None;
            Some(m)
        })
        .collect()
}

// ------------------------------------------------------------------ SACD

fn sacd_metas(iso: &Path, mtime: i64, size: i64) -> Vec<TrackMeta> {
    let file = iso.to_string_lossy().to_string();
    let Ok(disc) = crate::sacd::disc(&file) else { return vec![] };
    let Some((_, area)) = disc.main_area() else { return vec![] };
    let stem = iso.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let album = disc.title.clone().unwrap_or(stem);
    let album_artist = disc.artist.clone();
    let album_id = crate::scanner::album_key(iso, &album, album_artist.as_deref());
    area.tracks
        .iter()
        .enumerate()
        .map(|(i, t)| TrackMeta {
            path: sacd_path(&file, area.multichannel, i + 1),
            mtime,
            size,
            title: t.title.clone().unwrap_or_else(|| format!("Track {}", i + 1)),
            artist: t
                .performer
                .clone()
                .or_else(|| album_artist.clone())
                .unwrap_or_else(|| "Unknown Artist".into()),
            album: album.clone(),
            album_artist: album_artist.clone(),
            genre: None,
            year: disc.year,
            track_no: Some(i as i64 + 1),
            disc_no: None,
            duration_ms: (t.frames * 1000 / crate::sacd::FRAME_RATE) as i64,
            sample_rate: Some(area.rate as i64),
            bit_depth: Some(1),
            bitrate: Some(area.rate as i64 * area.channels as i64 / 1000),
            channels: Some(area.channels as i64),
            codec: Some(if area.dst { "DST" } else { "DSD" }.into()),
            album_id,
            rg: [None; 4],
            cue: None,
            stats: (0, 0),
            cuesheet: None,
        })
        .collect()
}

/// A DST-compressed SACD track, unpacked for ffmpeg.
pub fn sacd_dst(file: &str, area: char, n: usize) -> Result<PathBuf, String> {
    if crate::ffmpeg::tools().is_none() {
        return Err("this SACD is DST-compressed: install ffmpeg to play it".into());
    }
    let (disc, a, t) = crate::sacd::track(file, area, n)?;
    crate::sacd::dst_to_dff(file, &disc.areas[a], &disc.areas[a].tracks[t])
}

// ------------------------------------------------------------------ both

/// The songs inside a container file.
pub fn metas(path: &Path, mtime: i64, size: i64) -> Vec<TrackMeta> {
    let p = path.to_string_lossy();
    if ext_is(&p, "zip") {
        zip_metas(path, mtime, size)
    } else {
        sacd_metas(path, mtime, size)
    }
}

/// Artwork for a song inside a container: an image in the archive (next to the
/// song or at the top), the song's own embedded picture, or an image beside the file.
pub fn cover(path: &str) -> Option<Vec<u8>> {
    let (file, inner) = split(path)?;
    if let Inner::Zip(entry) = inner {
        if let Ok(mut a) = open_zip(file) {
            let dir = Path::new(entry).parent().map(|d| d.to_string_lossy().to_string()).unwrap_or_default();
            let mut images: Vec<String> = (0..a.len())
                .filter_map(|i| a.by_index(i).ok().and_then(|f| Some((f.name().ok()?.to_string(), f.size()))))
                .filter(|(n, size)| {
                    *size <= 32 << 20
                        && Path::new(n)
                            .extension()
                            .and_then(|e| e.to_str())
                            .is_some_and(|e| ["jpg", "jpeg", "png", "webp", "bmp"].contains(&e.to_ascii_lowercase().as_str()))
                })
                .map(|(n, _)| n)
                .collect();
            images.sort();
            let in_dir = |n: &String| Path::new(n).parent().map(|d| d.to_string_lossy() == dir).unwrap_or(dir.is_empty());
            let named = |n: &String| {
                let s = Path::new(n).file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
                ["cover", "front", "folder"].iter().any(|w| s.contains(w))
            };
            let pick = images
                .iter()
                .find(|n| in_dir(n) && named(n))
                .or_else(|| images.iter().find(|n| named(n)))
                .or_else(|| images.iter().find(|n| in_dir(n)));
            if let Some(n) = pick {
                if let Ok(b) = read_entry(file, n) {
                    return Some(b);
                }
            }
        }
        if let Some(b) = unpack(file, entry).ok().and_then(|p| crate::scanner::embedded_image(&p)) {
            return Some(b);
        }
    }
    crate::scanner::folder_image(Path::new(file)).and_then(|p| std::fs::read(p).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_split() {
        assert_eq!(split("/m/a.zip#zip:CD1/01 #1.flac"), Some(("/m/a.zip", Inner::Zip("CD1/01 #1.flac"))));
        assert_eq!(split("/m/d.iso#sacd:2/3"), Some(("/m/d.iso", Inner::Sacd('2', 3))));
        assert_eq!(split("/m/d.iso#sacd:m/12"), Some(("/m/d.iso", Inner::Sacd('m', 12))));
        assert_eq!(split("/m/a.flac#3"), None);
        assert_eq!(split("/m/a#zip:b.flac"), None);
        assert_eq!(crate::cue::real_path("/m/a.zip#zip:x/y.flac"), "/m/a.zip");
        assert_eq!(crate::cue::audio_path("/m/a.zip#zip:x/y.flac"), "/m/a.zip#zip:x/y.flac");
        assert_eq!(crate::cue::real_path("/m/a.flac#3"), "/m/a.flac");
        assert!(crate::cue::is_virtual("/m/d.iso#sacd:2/3"));
        assert_eq!(as_folder("/m/a.zip#zip:CD1/01.flac"), Some(PathBuf::from("/m/a/CD1/01.flac")));
    }
}
