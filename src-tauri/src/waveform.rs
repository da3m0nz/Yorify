//! The waveform drawn in the seek bar: the loudness (RMS) of a song in a few
//! hundred slices, worked out by decoding it once and cached on disk.

use crate::db::TrackSource;
use rodio::Source;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

pub const POINTS: usize = 400;

/// Bumped for every request, so a song you skipped past stops decoding.
static LATEST: AtomicU64 = AtomicU64::new(0);

fn cache_name(src: &TrackSource) -> String {
    let mtime = std::fs::metadata(&src.file)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (&src.file, mtime, src.range).hash(&mut h);
    format!("{:016x}.bin", h.finish())
}

/// Loudness in `POINTS` slices, 0–255 (the loudest slice is 255). None if the
/// song can't be decoded or a newer request took over.
pub fn waveform(src: &TrackSource, cache_dir: &Path) -> Option<Vec<u8>> {
    // A song on a CD: reading it all from the drive would interrupt playback.
    if crate::cd::split(&src.file).is_some() {
        return None;
    }
    let me = LATEST.fetch_add(1, Ordering::SeqCst) + 1;
    let cached = cache_dir.join(cache_name(src));
    if let Ok(b) = std::fs::read(&cached) {
        if b.len() == POINTS {
            return Some(b);
        }
    }
    let mut f = src.open().ok()?;
    let ch = (f.channels() as usize).max(1);
    let rate = f.sample_rate().max(1) as u64;
    // Mean square per chunk of about 10 ms; later folded into POINTS slices.
    let chunk = (rate as usize / 100).max(1) * ch;
    let mut chunks: Vec<f32> = Vec::with_capacity(f.expected_frames().map(|n| (n / (rate / 100).max(1)) as usize + 1).unwrap_or(30_000));
    let mut buf = Vec::with_capacity(chunk);
    loop {
        buf.clear();
        buf.extend((&mut f).take(chunk));
        if buf.is_empty() {
            break;
        }
        chunks.push(buf.iter().map(|x| x * x).sum::<f32>() / buf.len() as f32);
        if chunks.len() % 1000 == 0 && LATEST.load(Ordering::Relaxed) != me {
            return None;
        }
    }
    if chunks.is_empty() {
        return None;
    }
    let mut slices = vec![0f32; POINTS];
    for (i, s) in slices.iter_mut().enumerate() {
        let a = i * chunks.len() / POINTS;
        let b = ((i + 1) * chunks.len() / POINTS).max(a + 1).min(chunks.len());
        if a < chunks.len() {
            *s = (chunks[a..b].iter().sum::<f32>() / (b - a) as f32).sqrt();
        }
    }
    let top = slices.iter().cloned().fold(0f32, f32::max).max(1e-6);
    let out: Vec<u8> = slices.iter().map(|s| (s / top * 255.0).round() as u8).collect();
    let _ = std::fs::create_dir_all(cache_dir);
    let _ = std::fs::write(&cached, &out);
    Some(out)
}
