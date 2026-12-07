//! Checking files: decodes every song from start to end to find damaged
//! ones, and measures its dynamic range on the way.
//!
//! Dynamic range follows the common "DR" meter method: each channel is cut
//! into 3-second blocks; DR is the second-highest block peak over the RMS of
//! the loudest 20% of blocks, in dB, averaged over the channels. An album's
//! DR is the rounded mean of its songs.

use crate::db::{Db, TrackSource};
use rayon::prelude::*;
use rodio::Source;
use rusqlite::params;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[derive(Serialize, Clone, Debug)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Problem {
    pub id: i64,
    pub path: String,
    /// "unreadable", "damaged" or "short".
    pub kind: String,
    pub detail: String,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Summary {
    pub checked: usize,
    /// Songs found to be HDCD-encoded.
    pub hdcd: usize,
    pub problems: Vec<Problem>,
    pub cancelled: bool,
}

/// What decoding one song found.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub dr: Option<f64>,
    pub errors: usize,
    pub frames: u64,
    pub expected: Option<u64>,
    pub rate: u32,
}

/// Running DR measurement for one channel.
#[derive(Default, Clone)]
struct Channel {
    sum: f64,
    peak: f32,
    blocks: Vec<(f64, f32)>,
}

pub struct DrMeter {
    block: usize,
    n: usize,
    ch: Vec<Channel>,
}

impl DrMeter {
    pub fn new(channels: usize, rate: u32) -> Self {
        DrMeter { block: (rate as usize * 3).max(1), n: 0, ch: vec![Channel::default(); channels.max(1)] }
    }

    /// Adds interleaved samples (whole frames).
    pub fn add(&mut self, samples: &[f32]) {
        let c = self.ch.len();
        for frame in samples.chunks_exact(c) {
            for (k, &x) in frame.iter().enumerate() {
                let ch = &mut self.ch[k];
                ch.sum += (x as f64) * (x as f64);
                ch.peak = ch.peak.max(x.abs());
            }
            self.n += 1;
            if self.n == self.block {
                self.close();
            }
        }
    }

    fn close(&mut self) {
        if self.n == 0 {
            return;
        }
        for ch in &mut self.ch {
            let rms = (2.0 * ch.sum / self.n as f64).sqrt();
            ch.blocks.push((rms, ch.peak));
            ch.sum = 0.0;
            ch.peak = 0.0;
        }
        self.n = 0;
    }

    pub fn finish(mut self) -> Option<f64> {
        self.close();
        let mut total = 0.0;
        for ch in &self.ch {
            let mut rms: Vec<f64> = ch.blocks.iter().map(|b| b.0).collect();
            let mut peaks: Vec<f32> = ch.blocks.iter().map(|b| b.1).collect();
            if rms.is_empty() {
                return None;
            }
            rms.sort_by(|a, b| b.total_cmp(a));
            peaks.sort_by(|a, b| b.total_cmp(a));
            let top = ((rms.len() as f64 * 0.2).round() as usize).max(1);
            let loud = (rms[..top].iter().map(|r| r * r).sum::<f64>() / top as f64).sqrt();
            let peak = *peaks.get(1).unwrap_or(&peaks[0]) as f64;
            if loud <= 0.0 || peak <= 0.0 {
                return None;
            }
            total += 20.0 * (peak / loud).log10();
        }
        Some(total / self.ch.len() as f64)
    }
}

/// Decodes one song to the end.
pub fn inspect(src: &TrackSource, cancel: &AtomicBool) -> Result<Report, String> {
    let mut f = src.open()?;
    let channels = f.channels() as usize;
    let rate = f.sample_rate();
    let expected = f.expected_frames();
    let mut meter = DrMeter::new(channels, rate);
    let mut buf = Vec::with_capacity(channels * 4096);
    let mut samples = 0u64;
    loop {
        buf.clear();
        buf.extend((&mut f).take(channels * 4096));
        if buf.is_empty() {
            break;
        }
        samples += buf.len() as u64;
        // Rare streams change format midway; stop measuring range there, but keep decoding.
        if f.channels() as usize == channels && f.sample_rate() == rate {
            let whole = buf.len() - buf.len() % channels;
            meter.add(&buf[..whole]);
        }
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
    }
    Ok(Report { dr: meter.finish(), errors: f.errors(), frames: samples / channels.max(1) as u64, expected, rate })
}

/// Turns a report into a problem, if there is one.
pub fn problem(r: &Report) -> Option<(&'static str, String)> {
    if r.errors > 0 {
        return Some(("damaged", format!("{} damaged part(s) skipped", r.errors)));
    }
    if let Some(exp) = r.expected {
        let missing = exp.saturating_sub(r.frames);
        // Allow half a second and 2%: some encoders round their stated length.
        if missing > r.rate as u64 / 2 && missing * 50 > exp {
            let secs = |f: u64| f as f64 / r.rate.max(1) as f64;
            return Some(("short", format!("ends at {:.0} s of {:.0} s", secs(r.frames), secs(exp))));
        }
    }
    None
}

/// Checks the given songs (all songs when `ids` is None), saving DR and problems.
pub fn check(
    db: &Db,
    ids: Option<Vec<i64>>,
    cancel: &AtomicBool,
    progress: &(dyn Fn(Progress) + Sync),
) -> rusqlite::Result<Summary> {
    type Row = (i64, String, Option<i64>, Option<i64>, bool);
    let rows: Vec<Row> = {
        let c = db.conn.lock();
        // HDCD exists only on CDs: 16-bit, 44.1 kHz, stereo, lossless.
        let mut st = c.prepare(
            "SELECT id, path, cue_start, cue_end,
                    COALESCE(bit_depth = 16 AND sample_rate = 44100 AND channels = 2
                             AND codec IN ('FLAC', 'WAV', 'ALAC', 'AIFF', 'APE', 'WavPack', 'TTA', 'TAK'), 0)
             FROM tracks",
        )?;
        let all = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get::<_, bool>(4)?)))?;
        let all: Vec<_> = all.collect::<Result<_, _>>()?;
        match ids {
            Some(ids) => {
                let want: std::collections::HashSet<i64> = ids.into_iter().collect();
                all.into_iter().filter(|r| want.contains(&r.0)).collect()
            }
            None => all,
        }
    };
    let total = rows.len();
    let done = AtomicUsize::new(0);
    progress(Progress { done: 0, total });
    // Leave a core for playback.
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).saturating_sub(1).clamp(1, 8);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .stack_size(32 << 20)
        .build()
        .expect("check threads");
    let hdcd_check = crate::ffmpeg::tools().is_some();
    type Out<'a> = (i64, String, Option<f64>, Option<(&'a str, String)>, Option<bool>);
    let results: Vec<Out> = pool.install(|| {
        rows.par_iter()
            .filter_map(|(id, path, start, end, cd)| {
                if cancel.load(Ordering::Relaxed) {
                    return None;
                }
                let src = TrackSource::new(path, start.map(|s| (s as u64, end.unwrap_or(0) as u64)));
                let out = match std::panic::catch_unwind(|| inspect(&src, cancel)) {
                    Ok(Ok(r)) => Some((r.dr, problem(&r))),
                    Ok(Err(e)) if e == "cancelled" => None,
                    Ok(Err(e)) => Some((None, Some(("unreadable", e)))),
                    Err(_) => Some((None, Some(("unreadable", "the decoder stopped on this file".to_string())))),
                };
                // Songs inside archives are left out (ffmpeg would need them unpacked).
                let hdcd = (out.is_some() && hdcd_check && *cd && crate::container::split(path).is_none())
                    .then(|| crate::ffmpeg::detect_hdcd(std::path::Path::new(&src.file)))
                    .flatten();
                let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                if n % 8 == 0 || n == total {
                    progress(Progress { done: n, total });
                }
                out.map(|(dr, p)| (*id, path.clone(), dr, p, hdcd))
            })
            .collect()
    });

    let mut summary = Summary { checked: results.len(), cancelled: cancel.load(Ordering::Relaxed), ..Default::default() };
    let mut c = db.conn.lock();
    let tx = c.transaction()?;
    {
        let mut st = tx.prepare("UPDATE tracks SET dr = ?2, problem = ?3, hdcd = COALESCE(?4, hdcd) WHERE id = ?1")?;
        for (id, path, dr, p, hdcd) in results {
            let text = p.as_ref().map(|(k, d)| format!("{k}: {d}"));
            st.execute(params![id, dr, text, hdcd])?;
            if hdcd == Some(true) {
                summary.hdcd += 1;
            }
            if let Some((kind, detail)) = p {
                summary.problems.push(Problem { id, path, kind: kind.into(), detail });
            }
        }
    }
    tx.commit()?;
    summary.problems.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(summary)
}

/// Songs a previous check found a problem with.
pub fn problems(db: &Db) -> rusqlite::Result<Vec<Problem>> {
    let c = db.conn.lock();
    let mut st = c.prepare("SELECT id, path, problem FROM tracks WHERE problem IS NOT NULL ORDER BY path")?;
    let rows = st.query_map([], |r| {
        let text: String = r.get(2)?;
        let (kind, detail) = text.split_once(": ").unwrap_or(("damaged", text.as_str()));
        Ok(Problem { id: r.get(0)?, path: r.get(1)?, kind: kind.into(), detail: detail.into() })
    })?;
    rows.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(amp: f32, secs: usize, rate: u32) -> Vec<f32> {
        (0..secs * rate as usize)
            .flat_map(|i| {
                let v = amp * (i as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin();
                [v, v]
            })
            .collect()
    }

    #[test]
    fn a_sine_has_almost_no_range() {
        // A full-scale sine: RMS (times √2) equals the peak, so DR is 0.
        let mut m = DrMeter::new(2, 44100);
        m.add(&sine(1.0, 30, 44100));
        assert!(m.finish().unwrap().abs() < 0.1);
    }

    #[test]
    fn quiet_parts_add_range() {
        // A quiet sine (-20 dB) with full-scale clicks in two blocks: about 20 dB of range.
        let mut m = DrMeter::new(2, 44100);
        let mut s = sine(0.1, 30, 44100);
        for i in [1000, 1001, 2 * 44100 * 10, 2 * 44100 * 10 + 1] {
            s[i] = 1.0; // both channels
        }
        m.add(&s);
        let dr = m.finish().unwrap();
        assert!((dr - 20.0).abs() < 0.5, "{dr}");
    }

    #[test]
    fn short_files_are_found() {
        let r = Report { dr: None, errors: 0, frames: 44100 * 10, expected: Some(44100 * 60), rate: 44100 };
        assert_eq!(problem(&r).unwrap().0, "short");
        let ok = Report { frames: 44100 * 60 - 100, ..r.clone() };
        assert!(problem(&ok).is_none());
        let bad = Report { errors: 3, ..ok };
        assert_eq!(problem(&bad).unwrap().0, "damaged");
    }
}
