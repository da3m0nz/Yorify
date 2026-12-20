//! Listens to each song once, in the background, and saves what the radio,
//! the mixes and beat-matched transitions need:
//!
//! * tempo (BPM) and where the first beat falls, from the spectral flux
//!   (how much the sound changes from one moment to the next) and its
//!   autocorrelation;
//! * the key, from a chroma profile matched against the Krumhansl key profiles;
//! * energy (0–1), from loudness and how busy the song is;
//! * where the sound starts and where the ending fades, for transitions.
//!
//! Songs are decoded, mixed to mono and reduced to about 11 kHz, which is
//! plenty for beats and pitch. A song longer than 20 minutes (a mix, an
//! audiobook) gets no tempo or key.

use crate::db::{Db, TrackSource};
use rodio::Source;
use rusqlite::params;
use rustfft::{num_complex::Complex, FftPlanner};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};

/// The rate songs are reduced to before analysis.
const RATE: f32 = 11025.0;
const FRAME: usize = 1024;
const HOP: usize = 256;
const MAX_SECONDS: f32 = 20.0 * 60.0;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Analysis {
    pub bpm: Option<f32>,
    /// Time of the first beat, in ms from the start.
    pub beat_ms: Option<f32>,
    /// "C", "F#m" and so on.
    pub key: Option<String>,
    pub energy: Option<f32>,
    /// Where the sound starts, and where the ending begins to fade, in ms.
    pub intro_ms: Option<f32>,
    pub outro_ms: Option<f32>,
}

const NOTES: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];

/// The Camelot wheel number and letter of a key ("Am" is 8A), used to find keys that mix well.
pub fn camelot(key: &str) -> Option<(u8, char)> {
    let minor = key.ends_with('m');
    let root = key.trim_end_matches('m');
    let n = NOTES.iter().position(|n| *n == root)? as i32;
    // C major is 8B, A minor is 8A; each fifth up adds one.
    let base = if minor { (n - 9).rem_euclid(12) } else { n };
    let num = ((base * 7) % 12 + 8 - 1) % 12 + 1;
    Some((num as u8, if minor { 'A' } else { 'B' }))
}

/// How well two keys mix: 1 same, 0.8 next to each other on the wheel, 0 far apart.
pub fn key_match(a: &str, b: &str) -> f32 {
    let (Some((n1, l1)), Some((n2, l2))) = (camelot(a), camelot(b)) else { return 0.5 };
    let d = (n1 as i32 - n2 as i32).rem_euclid(12).min((n2 as i32 - n1 as i32).rem_euclid(12));
    match (d, l1 == l2) {
        (0, true) => 1.0,
        (0, false) | (1, true) => 0.8,
        (2, true) => 0.4,
        _ => 0.0,
    }
}

/// Analyzes mono samples at `RATE`.
pub fn analyze_mono(x: &[f32]) -> Analysis {
    let seconds = x.len() as f32 / RATE;
    if seconds < 5.0 {
        return Analysis::default();
    }
    let mut out = Analysis::default();

    // Loudness in 100 ms blocks: start of sound, fade at the end, energy.
    let block = (RATE / 10.0) as usize;
    let rms: Vec<f32> = x
        .chunks(block)
        .map(|c| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt())
        .collect();
    let db = |v: f32| 20.0 * v.max(1e-9).log10();
    let mut sorted: Vec<f32> = rms.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let typical = sorted[sorted.len() * 9 / 10];
    if typical < 1e-5 {
        return Analysis::default(); // Silence.
    }
    let start = rms.iter().position(|&v| db(v) > db(typical) - 30.0).unwrap_or(0);
    let end = rms.iter().rposition(|&v| db(v) > db(typical) - 12.0).unwrap_or(rms.len() - 1);
    out.intro_ms = Some(start as f32 * 100.0);
    out.outro_ms = Some((end + 1) as f32 * 100.0);

    // Spectral flux, which jumps where notes and drums start.
    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(FRAME);
    let window: Vec<f32> = (0..FRAME)
        .map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / FRAME as f32).cos())
        .collect();
    let mut prev = vec![0f32; FRAME / 2];
    let mut flux = Vec::with_capacity(x.len() / HOP);
    let mut buf = vec![Complex::new(0f32, 0f32); FRAME];
    let mut i = 0;
    while i + FRAME <= x.len() {
        for (k, b) in buf.iter_mut().enumerate() {
            *b = Complex::new(x[i + k] * window[k], 0.0);
        }
        fft.process(&mut buf);
        let mut f = 0.0;
        for (k, p) in prev.iter_mut().enumerate() {
            let m = (1.0 + 1000.0 * buf[k].norm()).ln();
            f += (m - *p).max(0.0);
            *p = m;
        }
        flux.push(f);
        i += HOP;
    }
    let fps = RATE / HOP as f32;
    // Remove the slow trend so only the jumps remain.
    let avg: Vec<f32> = moving_mean(&flux, (fps * 0.5) as usize);
    let onset: Vec<f32> = flux.iter().zip(&avg).map(|(f, a)| (f - a).max(0.0)).collect();

    if seconds <= MAX_SECONDS {
        if let Some((bpm, phase)) = tempo(&onset, fps) {
            out.bpm = Some((bpm * 10.0).round() / 10.0);
            // A beat shows in the flux before it reaches the middle of the window.
            let lead = (FRAME * 3 / 4) as f32 / RATE * 1000.0;
            out.beat_ms = Some((phase / fps * 1000.0 + lead) % (60_000.0 / bpm));
        }
        out.key = key(x, &mut planner);
    }

    // Energy: loudness and how often things happen.
    let loud = ((db(typical) + 30.0) / 24.0).clamp(0.0, 1.0);
    let mean_onset = onset.iter().sum::<f32>() / onset.len().max(1) as f32;
    let mean_flux = flux.iter().sum::<f32>() / flux.len().max(1) as f32;
    let busy = (mean_onset / mean_flux.max(1e-6) * 4.0).clamp(0.0, 1.0);
    out.energy = Some(((loud * 0.6 + busy * 0.4) * 100.0).round() / 100.0);
    out
}

fn moving_mean(x: &[f32], half: usize) -> Vec<f32> {
    let mut sum = vec![0f32; x.len() + 1];
    for (i, v) in x.iter().enumerate() {
        sum[i + 1] = sum[i] + v;
    }
    (0..x.len())
        .map(|i| {
            let (a, b) = (i.saturating_sub(half), (i + half + 1).min(x.len()));
            (sum[b] - sum[a]) / (b - a) as f32
        })
        .collect()
}

/// Tempo in BPM and the frame of the first beat, from the onset curve.
fn tempo(onset: &[f32], fps: f32) -> Option<(f32, f32)> {
    let n = onset.len();
    let (min_lag, max_lag) = ((fps * 60.0 / 190.0) as usize, (fps * 60.0 / 65.0) as usize);
    if n < max_lag * 4 {
        return None;
    }
    // Smoothed a little, so a period between two whole frames still lines up.
    let smooth = moving_mean(onset, 2);
    let mean = smooth.iter().sum::<f32>() / n as f32;
    let o: Vec<f32> = smooth.iter().map(|v| v - mean).collect();
    let ac = |lag: usize| -> f32 { (0..n - lag).map(|i| o[i] * o[i + lag]).sum::<f32>() / (n - lag) as f32 };
    let acs: Vec<f32> = (0..=max_lag + 1).map(|l| if l >= min_lag - 1 { ac(l) } else { 0.0 }).collect();
    // Prefer tempos near 120 BPM a little, as people tap them; include the
    // beat at twice the period, so a strong half-time pulse counts too.
    let mut best = (0.0f32, 0usize);
    for lag in min_lag..=max_lag {
        let bpm = 60.0 * fps / lag as f32;
        let w = (-0.5 * ((bpm / 120.0).log2() / 0.9).powi(2)).exp();
        let twice = if lag * 2 <= max_lag + 1 { acs[lag * 2] * 0.5 } else { ac(lag * 2) * 0.5 };
        let score = (acs[lag] + twice) * w;
        if score > best.0 {
            best = (score, lag);
        }
    }
    if best.0 <= 0.0 {
        return None;
    }
    let lag = best.1;
    // Between two lags: a parabola through the peak.
    let (a, b, c) = (acs[lag - 1], acs[lag], acs[lag + 1]);
    let shift = if a - 2.0 * b + c != 0.0 { 0.5 * (a - c) / (a - 2.0 * b + c) } else { 0.0 };
    let rough = lag as f32 + shift.clamp(-0.5, 0.5);
    // Fine-tune the period and find the phase together: the beat grid that
    // lands on the most onsets over the whole song (a tiny tempo error would
    // otherwise drift the beats apart by the end).
    let comb = |period: f32, phase: f32| -> f32 {
        let mut s = 0.0;
        let mut t = phase;
        while t < (n - 1) as f32 {
            let (k, f) = (t as usize, t.fract());
            s += onset[k] * (1.0 - f) + onset[k + 1] * f;
            t += period;
        }
        s
    };
    let mut best = (f32::MIN, rough, 0.0f32);
    for step in -20..=20 {
        let period = rough * (1.0 + step as f32 * 0.001);
        let mut ph = 0.0;
        while ph < period {
            let s = comb(period, ph);
            if s > best.0 {
                best = (s, period, ph);
            }
            ph += 0.25;
        }
    }
    let bpm = 60.0 * fps / best.1;
    Some((bpm, best.2))
}

/// Key from the average chroma of the song.
fn key(x: &[f32], planner: &mut FftPlanner<f32>) -> Option<String> {
    const N: usize = 4096;
    let fft = planner.plan_fft_forward(N);
    let mut chroma = [0f64; 12];
    let mut buf = vec![Complex::new(0f32, 0f32); N];
    let mut i = 0;
    let hop = N * 2;
    while i + N <= x.len() {
        for (k, b) in buf.iter_mut().enumerate() {
            let w = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * k as f32 / N as f32).cos();
            *b = Complex::new(x[i + k] * w, 0.0);
        }
        fft.process(&mut buf);
        for (k, b) in buf.iter().enumerate().take(N / 2).skip(1) {
            let f = k as f32 * RATE / N as f32;
            if !(60.0..=2000.0).contains(&f) {
                continue;
            }
            let midi = 69.0 + 12.0 * (f / 440.0).log2();
            let pc = (midi.round() as i32).rem_euclid(12) as usize;
            chroma[pc] += b.norm_sqr() as f64;
        }
        i += hop;
    }
    let total: f64 = chroma.iter().sum();
    if total <= 0.0 {
        return None;
    }
    const MAJOR: [f64; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
    const MINOR: [f64; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
    let corr = |profile: &[f64; 12], root: usize| -> f64 {
        let p: Vec<f64> = (0..12).map(|i| profile[(i + 12 - root) % 12]).collect();
        let (mc, mp) = (chroma.iter().sum::<f64>() / 12.0, p.iter().sum::<f64>() / 12.0);
        let (mut num, mut dc, mut dp) = (0.0, 0.0, 0.0);
        for i in 0..12 {
            num += (chroma[i] - mc) * (p[i] - mp);
            dc += (chroma[i] - mc).powi(2);
            dp += (p[i] - mp).powi(2);
        }
        num / (dc * dp).sqrt().max(1e-12)
    };
    let mut best = (f64::MIN, String::new());
    for root in 0..12 {
        let (maj, min) = (corr(&MAJOR, root), corr(&MINOR, root));
        if maj > best.0 {
            best = (maj, NOTES[root].to_string());
        }
        if min > best.0 {
            best = (min, format!("{}m", NOTES[root]));
        }
    }
    (best.0 > 0.2).then_some(best.1)
}

/// Decodes a song, mixed to mono and reduced to about 11 kHz.
pub fn decode_mono(src: &TrackSource, cancel: &AtomicBool) -> Result<Vec<f32>, String> {
    let mut f = src.open()?;
    let channels = f.channels().max(1) as usize;
    let rate = f.sample_rate() as f32;
    let step = (rate / RATE).round().max(1.0) as usize;
    let scale = 1.0 / (channels * step) as f32;
    let limit = (MAX_SECONDS * 1.5 * RATE) as usize;
    let mut out = Vec::new();
    let mut acc = 0.0;
    let mut n = 0;
    let mut buf = Vec::with_capacity(channels * 4096);
    loop {
        buf.clear();
        buf.extend((&mut f).take(channels * 4096));
        if buf.is_empty() || out.len() > limit {
            break;
        }
        for frame in buf.chunks_exact(channels) {
            acc += frame.iter().sum::<f32>();
            n += 1;
            if n == step {
                out.push(acc * scale);
                acc = 0.0;
                n = 0;
            }
        }
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
    }
    // A rate far from a multiple of 11025 (48 kHz → 4 steps = 12 kHz) is
    // brought back to the analysis rate, so times and tempos stay right.
    let real = rate / step as f32;
    if (real - RATE).abs() > 1.0 {
        let ratio = real / RATE;
        let len = (out.len() as f32 / ratio) as usize;
        out = (0..len)
            .map(|i| {
                let p = i as f32 * ratio;
                let (a, t) = (p as usize, p.fract());
                let b = (a + 1).min(out.len() - 1);
                out[a] * (1.0 - t) + out[b] * t
            })
            .collect();
    }
    Ok(out)
}

/// Set while songs are being analyzed; set CANCEL to stop.
pub static RUNNING: AtomicBool = AtomicBool::new(false);
pub static CANCEL: AtomicBool = AtomicBool::new(false);

#[derive(Serialize, Clone, Debug, Default)]
pub struct Status {
    pub analyzed: i64,
    pub total: i64,
    pub running: bool,
}

pub fn status(db: &Db) -> Status {
    let c = db.conn.lock();
    let (analyzed, total) = c
        .query_row("SELECT COALESCE(SUM(analyzed != 0), 0), COUNT(*) FROM tracks", [], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap_or((0, 0));
    Status { analyzed, total, running: RUNNING.load(Ordering::SeqCst) }
}

#[derive(Serialize, Clone, Debug)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
}

/// Songs not analyzed yet (or all, with `all`).
pub fn pending(db: &Db, all: bool) -> rusqlite::Result<Vec<(i64, String, Option<i64>, Option<i64>)>> {
    let c = db.conn.lock();
    let mut st = c.prepare(&format!(
        "SELECT id, path, cue_start, cue_end FROM tracks {} ORDER BY last_played IS NULL, last_played DESC, added_at DESC",
        if all { "" } else { "WHERE analyzed = 0" }
    ))?;
    let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
    rows.collect()
}

pub fn save(db: &Db, id: i64, a: Option<&Analysis>) -> rusqlite::Result<()> {
    let c = db.conn.lock();
    match a {
        Some(a) => c.execute(
            "UPDATE tracks SET analyzed = 1, bpm = ?2, beat_ms = ?3, music_key = ?4, energy = ?5, intro_ms = ?6, outro_ms = ?7 WHERE id = ?1",
            params![id, a.bpm, a.beat_ms, a.key, a.energy, a.intro_ms, a.outro_ms],
        )?,
        None => c.execute("UPDATE tracks SET analyzed = -1 WHERE id = ?1", params![id])?,
    };
    Ok(())
}

pub fn load(db: &Db, id: i64) -> Option<Analysis> {
    let c = db.conn.lock();
    c.query_row(
        "SELECT bpm, beat_ms, music_key, energy, intro_ms, outro_ms FROM tracks WHERE id = ?1 AND analyzed = 1",
        params![id],
        |r| {
            Ok(Analysis {
                bpm: r.get(0)?,
                beat_ms: r.get(1)?,
                key: r.get(2)?,
                energy: r.get(3)?,
                intro_ms: r.get(4)?,
                outro_ms: r.get(5)?,
            })
        },
    )
    .ok()
}

/// Analyzes songs one at a time, on one thread so playback keeps its share.
pub fn run(db: &Db, all: bool, cancel: &AtomicBool, progress: &dyn Fn(Progress)) -> rusqlite::Result<usize> {
    let rows = pending(db, all)?;
    let total = rows.len();
    progress(Progress { done: 0, total });
    for (i, (id, path, start, end)) in rows.into_iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let src = TrackSource::new(&path, start.map(|s| (s as u64, end.unwrap_or(0) as u64)));
        let result = std::panic::catch_unwind(|| decode_mono(&src, cancel).map(|x| analyze_mono(&x)));
        match result {
            Ok(Ok(a)) => save(db, id, Some(&a))?,
            Ok(Err(e)) if e == "cancelled" => break,
            _ => save(db, id, None)?,
        }
        if (i + 1) % 4 == 0 || i + 1 == total {
            progress(Progress { done: i + 1, total });
        }
    }
    Ok(total)
}

/// An AutoMix transition: when the playing song starts to fade, how long the
/// blend lasts, and where the next song starts (ms, seconds, ms).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MixPlan {
    pub at_ms: f32,
    pub secs: f32,
    pub next_from_ms: f32,
}

/// Plans a blend from song `a` (`a_len` ms long) into song `b`. The blend
/// ends where `a` starts to fade and skips the silence at the start of `b`.
/// When both tempos are known and close (or one is double the other), it
/// lasts 8 or 16 beats and starts on a beat of both songs, so the beats line up.
pub fn mix_plan(a: &Analysis, a_len: f32, b: &Analysis, b_len: f32) -> Option<MixPlan> {
    if a_len < 30_000.0 || b_len < 30_000.0 {
        return None;
    }
    let end = a.outro_ms.unwrap_or(a_len).clamp(a_len * 0.6, a_len);
    // Leading silence only; a long quiet intro is part of the song.
    let intro = b.intro_ms.unwrap_or(0.0).clamp(0.0, (b_len * 0.15).min(20_000.0));
    let beats = match (a.bpm, a.beat_ms, b.bpm, b.beat_ms) {
        (Some(ta), Some(pa), Some(tb), Some(pb)) if ta > 0.0 && tb > 0.0 => {
            let r = ta / tb;
            let close = [0.5f32, 1.0, 2.0].iter().any(|m| (r / m - 1.0).abs() <= 0.06);
            close.then_some((60_000.0 / ta, pa, 60_000.0 / tb, pb))
        }
        _ => None,
    };
    let plan = match beats {
        Some((ba, pa, bb, pb)) => {
            let n = if 8.0 * ba < 4_000.0 { 16.0 } else { 8.0 };
            let len = (n * ba).min(12_000.0);
            // The last beat of `a` at or before the planned start.
            let k = ((end - len - pa) / ba).floor();
            let at = pa + k * ba;
            // The first beat of `b` at or after its sound starts.
            let kb = ((intro - pb) / bb).ceil().max(0.0);
            MixPlan { at_ms: at, secs: len / 1000.0, next_from_ms: pb + kb * bb }
        }
        None => {
            let len = 6_000.0;
            MixPlan { at_ms: end - len, secs: len / 1000.0, next_from_ms: intro }
        }
    };
    (plan.at_ms > a_len * 0.5 && plan.next_from_ms < b_len * 0.3).then_some(plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(freqs: &[f32], secs: f32) -> Vec<f32> {
        (0..(secs * RATE) as usize)
            .map(|i| {
                let t = i as f32 / RATE;
                freqs.iter().map(|f| (2.0 * std::f32::consts::PI * f * t).sin()).sum::<f32>() * 0.2 / freqs.len() as f32
            })
            .collect()
    }

    /// A click track: short noise bursts on every beat, starting `first` seconds in.
    fn clicks(bpm: f32, first: f32, secs: f32) -> Vec<f32> {
        let mut x = vec![0f32; (secs * RATE) as usize];
        let mut seed = 1u32;
        let mut t = first;
        while t < secs {
            let s = (t * RATE) as usize;
            for k in 0..300.min(x.len().saturating_sub(s)) {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                x[s + k] += ((seed >> 9) as f32 / (1u32 << 23) as f32 - 0.5) * (1.0 - k as f32 / 300.0);
            }
            t += 60.0 / bpm;
        }
        x
    }

    #[test]
    fn finds_tempo_and_first_beat() {
        for (bpm, first) in [(120.0, 0.5), (96.0, 1.2), (140.0, 0.3)] {
            let mut x = clicks(bpm, first, 40.0);
            // A quiet pad under the clicks, as in a real song.
            for (v, p) in x.iter_mut().zip(tone(&[220.0], 40.0)) {
                *v += p * 0.3;
            }
            let a = analyze_mono(&x);
            let got = a.bpm.unwrap();
            assert!((got - bpm).abs() < 1.5, "bpm {bpm}: got {got}");
            let beat = 60_000.0 / bpm;
            let off = (a.beat_ms.unwrap() - first * 1000.0).rem_euclid(beat);
            assert!(off < 25.0 || beat - off < 25.0, "first beat {first}: got {:?}", a.beat_ms);
        }
    }

    #[test]
    fn finds_key() {
        // A minor triad (A C E) with A as the strongest note.
        let mut x = tone(&[220.0, 261.63, 329.63, 440.0], 30.0);
        x.extend(tone(&[220.0, 261.63, 329.63, 110.0], 30.0));
        assert_eq!(analyze_mono(&x).key.as_deref(), Some("Am"));
        // C major (C E G).
        let x = tone(&[261.63, 329.63, 392.0, 130.81], 30.0);
        assert_eq!(analyze_mono(&x).key.as_deref(), Some("C"));
    }

    #[test]
    fn camelot_wheel() {
        assert_eq!(camelot("C"), Some((8, 'B')));
        assert_eq!(camelot("Am"), Some((8, 'A')));
        assert_eq!(camelot("G"), Some((9, 'B')));
        assert_eq!(camelot("Em"), Some((9, 'A')));
        assert_eq!(camelot("F"), Some((7, 'B')));
        assert_eq!(key_match("C", "Am"), 0.8);
        assert_eq!(key_match("C", "G"), 0.8);
        assert_eq!(key_match("C", "F#"), 0.0);
    }

    #[test]
    fn start_and_fade() {
        let mut x = vec![0f32; (2.0 * RATE) as usize];
        x.extend(clicks(120.0, 0.0, 30.0));
        let a = analyze_mono(&x);
        assert!((a.intro_ms.unwrap() - 2000.0).abs() <= 100.0, "{:?}", a.intro_ms);
        assert!(a.outro_ms.unwrap() > 30_000.0);
        assert!(a.energy.unwrap() > 0.0);
    }

    #[test]
    fn mixes_on_the_beat() {
        let a = Analysis { bpm: Some(120.0), beat_ms: Some(130.0), outro_ms: Some(200_000.0), ..Default::default() };
        let b = Analysis { bpm: Some(122.0), beat_ms: Some(40.0), intro_ms: Some(900.0), ..Default::default() };
        let p = mix_plan(&a, 210_000.0, &b, 180_000.0).unwrap();
        // 8 beats of 500 ms, on a beat of `a`, ending at or after the fade.
        assert!((p.secs - 4.0).abs() < 1e-3);
        assert!(((p.at_ms - 130.0) / 500.0).fract().abs() < 1e-3);
        assert!(p.at_ms + p.secs * 1000.0 <= 200_000.0 && p.at_ms + p.secs * 1000.0 > 199_400.0);
        // `b` starts on its own beat, once its sound has started.
        let bb = 60_000.0 / 122.0;
        assert!(p.next_from_ms >= 900.0 && p.next_from_ms < 900.0 + bb);
        assert!((((p.next_from_ms - 40.0) / bb).round() * bb + 40.0 - p.next_from_ms).abs() < 1e-2);
        // Far apart tempos: a plain blend.
        let c = Analysis { bpm: Some(90.0), beat_ms: Some(0.0), ..Default::default() };
        let q = mix_plan(&a, 210_000.0, &c, 180_000.0).unwrap();
        assert_eq!(q.secs, 6.0);
        assert_eq!(q.next_from_ms, 0.0);
        // Short songs aren't mixed.
        assert!(mix_plan(&a, 20_000.0, &c, 180_000.0).is_none());
    }
}
