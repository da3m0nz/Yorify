//! Loudness analysis for songs without ReplayGain tags (EBU R128, ReplayGain 2.0).
//!
//! Each song is decoded once; its integrated loudness gives the track gain
//! (reference -18 LUFS) and the album gain comes from all of an album's songs
//! measured together. Results go to the database only; music files are never
//! changed. Songs that already have ReplayGain tags are skipped.

use crate::db::{Db, TrackSource};
use ebur128::{EbuR128, Mode};
use rayon::prelude::*;
use rodio::Source;
use rusqlite::params;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

pub const REFERENCE_LUFS: f64 = -18.0;

#[derive(Serialize, Clone, Debug)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
}

/// Measures one file: returns its loudness state (for the album) and sample peak.
pub(crate) fn measure(src: &TrackSource, cancel: &AtomicBool) -> Option<(EbuR128, f64)> {
    let mut f = src.open().ok()?;
    let channels = f.channels() as u32;
    let rate = f.sample_rate();
    let mut meter = EbuR128::new(channels, rate, Mode::I | Mode::SAMPLE_PEAK).ok()?;
    let mut buf = Vec::with_capacity(channels as usize * 4096);
    loop {
        buf.clear();
        buf.extend((&mut f).take(channels as usize * 4096));
        if buf.is_empty() {
            break;
        }
        // The format can change mid-file only in exotic streams; stop measuring if it does.
        if f.channels() as u32 != channels || f.sample_rate() != rate {
            break;
        }
        let whole = buf.len() - buf.len() % channels as usize;
        meter.add_frames_f32(&buf[..whole]).ok()?;
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
    }
    let peak = (0..channels)
        .filter_map(|c| meter.sample_peak(c).ok())
        .fold(0.0, f64::max);
    Some((meter, peak))
}

pub(crate) fn gain(lufs: f64) -> Option<f64> {
    lufs.is_finite().then_some(REFERENCE_LUFS - lufs)
}

/// Analyzes every album that has songs without ReplayGain. Returns how many songs were measured.
pub fn analyze(
    db: &Db,
    cancel: &AtomicBool,
    progress: &(dyn Fn(Progress) + Sync),
) -> rusqlite::Result<usize> {
    let albums: Vec<(i64, Vec<(i64, TrackSource)>)> = {
        let c = db.conn.lock();
        let mut st = c.prepare(
            "SELECT album_id, id, path, cue_start, cue_end FROM tracks
             WHERE album_id IN (SELECT DISTINCT album_id FROM tracks
                                WHERE rg_track_gain IS NULL AND loudness_analyzed = 0)
             ORDER BY album_id, disc_no, track_no",
        )?;
        let rows = st.query_map([], |r| {
            let path: String = r.get(2)?;
            let start: Option<i64> = r.get(3)?;
            let end: Option<i64> = r.get(4)?;
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                TrackSource {
                    file: crate::cue::real_path(&path).to_string(),
                    range: start.map(|s| (s as u64, end.unwrap_or(0) as u64)),
                },
            ))
        })?;
        let mut out: Vec<(i64, Vec<(i64, TrackSource)>)> = vec![];
        for row in rows {
            let (album, id, path) = row?;
            match out.last_mut() {
                Some((a, v)) if *a == album => v.push((id, path)),
                _ => out.push((album, vec![(id, path)])),
            }
        }
        out
    };
    let total: usize = albums.iter().map(|(_, t)| t.len()).sum();
    let done = AtomicUsize::new(0);
    progress(Progress { done: 0, total });

    let results: Vec<Vec<(i64, Option<f64>, f64, Option<f64>, f64)>> = albums
        .par_iter()
        .map(|(_, tracks)| {
            if cancel.load(Ordering::Relaxed) {
                return vec![];
            }
            let measured: Vec<(i64, Option<(EbuR128, f64)>)> = tracks
                .iter()
                .map(|(id, path)| {
                    let m = std::panic::catch_unwind(|| measure(path, cancel))
                        .ok()
                        .flatten();
                    let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                    if n.is_multiple_of(10) || n == total {
                        progress(Progress { done: n, total });
                    }
                    (*id, m)
                })
                .collect();
            let states: Vec<&EbuR128> = measured
                .iter()
                .filter_map(|(_, m)| m.as_ref().map(|(s, _)| s))
                .collect();
            let album_gain = EbuR128::loudness_global_multiple(states.into_iter())
                .ok()
                .and_then(gain);
            let album_peak = measured
                .iter()
                .filter_map(|(_, m)| m.as_ref().map(|(_, p)| *p))
                .fold(0.0, f64::max);
            measured
                .into_iter()
                .filter_map(|(id, m)| {
                    let (state, peak) = m?;
                    Some((
                        id,
                        state.loudness_global().ok().and_then(gain),
                        peak,
                        album_gain,
                        album_peak,
                    ))
                })
                .collect()
        })
        .collect();

    let mut c = db.conn.lock();
    let tx = c.transaction()?;
    let mut n = 0;
    {
        // Tags win: only fill what the files don't say themselves.
        let mut st = tx.prepare(
            "UPDATE tracks SET loudness_analyzed = 1,
                rg_track_gain = COALESCE(rg_track_gain, ?2), rg_track_peak = COALESCE(rg_track_peak, ?3),
                rg_album_gain = COALESCE(rg_album_gain, ?4), rg_album_peak = COALESCE(rg_album_peak, ?5)
             WHERE id = ?1",
        )?;
        for (id, tg, tp, ag, ap) in results.into_iter().flatten() {
            st.execute(params![id, tg, tp, ag, ap])?;
            n += 1;
        }
    }
    tx.commit()?;
    progress(Progress { done: total, total });
    Ok(n)
}

/// How many songs still have no ReplayGain at all.
pub fn pending(db: &Db) -> i64 {
    db.conn
        .lock()
        .query_row(
            "SELECT COUNT(*) FROM tracks WHERE rg_track_gain IS NULL AND loudness_analyzed = 0",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0)
}
