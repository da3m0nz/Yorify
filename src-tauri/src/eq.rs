//! 10-band graphic equalizer.
//!
//! * Peaking biquad filters (RBJ cookbook) at the classic octave centres.
//! * Automatic headroom: the output is lowered by the largest boost, so raising
//!   a band never clips.
//! * When the EQ is off (or flat) samples pass through untouched, so playback
//!   stays bit-exact.
//! * The filter state is shared between consecutive tracks, so gapless
//!   transitions stay click-free with the EQ on. A crossfade starts a new
//!   chain, because two tracks then play at the same time.

use parking_lot::Mutex;
use rodio::source::SeekError;
use rodio::Source;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub const BANDS: [f32; 10] = [
    31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];
pub const MAX_DB: f32 = 12.0;
const Q: f32 = 1.41; // one octave wide

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct EqSettings {
    pub enabled: bool,
    /// Extra gain in dB applied before the bands (-12..12).
    pub preamp: f32,
    pub gains: [f32; 10],
    /// Name of the preset the gains came from, or "custom".
    pub preset: String,
}

impl Default for EqSettings {
    fn default() -> Self {
        EqSettings {
            enabled: false,
            preamp: 0.0,
            gains: [0.0; 10],
            preset: "flat".into(),
        }
    }
}

impl EqSettings {
    pub fn clamped(mut self) -> Self {
        self.preamp = clamp_db(self.preamp);
        for g in &mut self.gains {
            *g = clamp_db(*g);
        }
        self
    }

    fn active(&self) -> bool {
        self.enabled && (self.preamp != 0.0 || self.gains.iter().any(|g| *g != 0.0))
    }

    /// Output gain: preamp minus the largest boost (automatic headroom).
    fn output_gain(&self) -> f32 {
        let max_boost = self.gains.iter().fold(0.0f32, |m, g| m.max(*g));
        db_to_lin(self.preamp - max_boost)
    }
}

fn clamp_db(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(-MAX_DB, MAX_DB)
    } else {
        0.0
    }
}

fn db_to_lin(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

#[derive(Clone, Copy, Default)]
struct Coeffs {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
}

impl Coeffs {
    fn peaking(freq: f32, gain_db: f32, rate: u32) -> Option<Coeffs> {
        if gain_db == 0.0 || freq >= rate as f32 * 0.45 {
            return None; // identity: skip the band entirely
        }
        let a = 10f32.powf(gain_db / 40.0);
        let w0 = 2.0 * std::f32::consts::PI * freq / rate as f32;
        let (sin, cos) = w0.sin_cos();
        let alpha = sin / (2.0 * Q);
        let a0 = 1.0 + alpha / a;
        Some(Coeffs {
            b0: (1.0 + alpha * a) / a0,
            b1: (-2.0 * cos) / a0,
            b2: (1.0 - alpha * a) / a0,
            a1: (-2.0 * cos) / a0,
            a2: (1.0 - alpha / a) / a0,
        })
    }
}

/// Per-channel filter memory (transposed direct form II).
#[derive(Clone, Copy, Default)]
struct Mem {
    z1: f32,
    z2: f32,
}

struct Bank {
    version: u64,
    rate: u32,
    channels: u16,
    active: bool,
    gain: f32,
    filters: Vec<Coeffs>,
    /// mem[band * channels + channel]
    mem: Vec<Mem>,
}

impl Bank {
    fn rebuild(&mut self, s: &EqSettings, version: u64, rate: u32, channels: u16) {
        let filters: Vec<Coeffs> = BANDS
            .iter()
            .zip(s.gains.iter())
            .filter_map(|(f, g)| Coeffs::peaking(*f, *g, rate))
            .collect();
        if filters.len() != self.filters.len() || channels != self.channels || rate != self.rate {
            self.mem = vec![Mem::default(); filters.len() * channels as usize];
        }
        self.filters = filters;
        self.active = s.active();
        self.gain = s.output_gain();
        self.version = version;
        self.rate = rate;
        self.channels = channels;
    }

    fn process(&mut self, buf: &mut [f32], mut phase: usize) {
        let ch = self.channels as usize;
        for x in buf.iter_mut() {
            let mut v = *x;
            for (b, c) in self.filters.iter().enumerate() {
                let m = &mut self.mem[b * ch + phase];
                let y = c.b0 * v + m.z1;
                m.z1 = c.b1 * v - c.a1 * y + m.z2;
                m.z2 = c.b2 * v - c.a2 * y;
                v = y;
            }
            v *= self.gain;
            *x = if v.is_finite() { v } else { 0.0 };
            phase += 1;
            if phase == ch {
                phase = 0;
            }
        }
    }

    fn reset(&mut self) {
        self.mem.iter_mut().for_each(|m| *m = Mem::default());
    }
}

/// Shared between the UI-facing setter and every playing source.
pub struct Equalizer {
    settings: Mutex<EqSettings>,
    version: AtomicU64,
    /// Filter memory of the current chain of gapless tracks.
    chain: Mutex<Arc<Mutex<Bank>>>,
}

fn new_bank() -> Arc<Mutex<Bank>> {
    Arc::new(Mutex::new(Bank {
        version: 0,
        rate: 0,
        channels: 0,
        active: false,
        gain: 1.0,
        filters: vec![],
        mem: vec![],
    }))
}

impl Equalizer {
    pub fn new(settings: EqSettings) -> Arc<Self> {
        Arc::new(Equalizer {
            settings: Mutex::new(settings.clamped()),
            version: AtomicU64::new(1),
            chain: Mutex::new(new_bank()),
        })
    }

    pub fn settings(&self) -> EqSettings {
        self.settings.lock().clone()
    }

    pub fn set(&self, s: EqSettings) {
        *self.settings.lock() = s.clamped();
        self.version.fetch_add(1, Ordering::Release);
    }

    /// Wraps a source that follows the previous one without a gap.
    pub fn wrap<S: Source<Item = f32>>(self: &Arc<Self>, inner: S) -> EqSource<S> {
        let bank = self.chain.lock().clone();
        EqSource {
            inner,
            eq: self.clone(),
            bank,
            buf: Vec::with_capacity(4096),
            pos: 0,
            channels: 2,
            rate: 44_100,
            phase: 0,
        }
    }

    /// Wraps a source that overlaps the previous one (crossfade): it gets its own
    /// filter memory, which later gapless tracks then continue.
    pub fn wrap_new_chain<S: Source<Item = f32>>(self: &Arc<Self>, inner: S) -> EqSource<S> {
        *self.chain.lock() = new_bank();
        self.wrap(inner)
    }
}

pub struct EqSource<S> {
    inner: S,
    eq: Arc<Equalizer>,
    bank: Arc<Mutex<Bank>>,
    buf: Vec<f32>,
    pos: usize,
    /// Format of the samples in `buf`.
    channels: u16,
    rate: u32,
    phase: usize,
}

impl<S: Source<Item = f32>> EqSource<S> {
    fn refill(&mut self) -> bool {
        let channels = self.inner.channels().max(1);
        let rate = self.inner.sample_rate();
        // Stay inside one inner frame so the format can't change mid-buffer.
        let mut want = self
            .inner
            .current_frame_len()
            .unwrap_or(4096)
            .clamp(1, 4096);
        if want >= channels as usize {
            want -= want % channels as usize;
        }
        if channels != self.channels {
            self.phase = 0;
        }
        self.channels = channels;
        self.rate = rate;
        self.buf.clear();
        self.pos = 0;
        for _ in 0..want {
            match self.inner.next() {
                Some(s) => self.buf.push(s),
                None => break,
            }
        }
        if self.buf.is_empty() {
            return false;
        }
        let version = self.eq.version.load(Ordering::Acquire);
        let mut bank = self.bank.lock();
        if bank.version != version || bank.rate != rate || bank.channels != channels {
            let s = self.eq.settings.lock().clone();
            bank.rebuild(&s, version, rate, channels);
        }
        if bank.active {
            bank.process(&mut self.buf, self.phase);
        }
        self.phase = (self.phase + self.buf.len()) % channels as usize;
        true
    }
}

impl<S: Source<Item = f32>> Iterator for EqSource<S> {
    type Item = f32;

    #[inline]
    fn next(&mut self) -> Option<f32> {
        if self.pos >= self.buf.len() && !self.refill() {
            return None;
        }
        let s = self.buf[self.pos];
        self.pos += 1;
        Some(s)
    }
}

impl<S: Source<Item = f32>> Source for EqSource<S> {
    fn current_frame_len(&self) -> Option<usize> {
        let left = self.buf.len() - self.pos;
        if left > 0 {
            Some(left)
        } else {
            self.inner.current_frame_len()
        }
    }

    fn channels(&self) -> u16 {
        if self.pos < self.buf.len() {
            self.channels
        } else {
            self.inner.channels()
        }
    }

    fn sample_rate(&self) -> u32 {
        if self.pos < self.buf.len() {
            self.rate
        } else {
            self.inner.sample_rate()
        }
    }

    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        self.buf.clear();
        self.pos = 0;
        self.phase = 0;
        self.bank.lock().reset();
        self.inner.try_seek(pos)
    }
}

/// Built-in presets: (id, gains). Names are translated in the UI.
pub const PRESETS: &[(&str, [f32; 10])] = &[
    ("flat", [0.0; 10]),
    ("bass", [6.0, 5.0, 4.0, 2.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("treble", [0.0, 0.0, 0.0, 0.0, 0.0, 0.5, 2.0, 4.0, 5.0, 6.0]),
    (
        "vocal",
        [-2.0, -2.0, -1.0, 1.0, 3.0, 3.5, 3.0, 1.5, 0.0, -1.0],
    ),
    ("rock", [4.5, 3.5, 2.0, 0.0, -1.0, -0.5, 1.5, 3.0, 4.0, 4.5]),
    ("pop", [-1.0, 0.0, 1.5, 3.0, 3.5, 2.5, 1.0, 0.0, -0.5, -1.0]),
    ("jazz", [3.0, 2.0, 1.0, 1.5, -1.0, -1.0, 0.0, 1.5, 2.5, 3.0]),
    (
        "classical",
        [3.5, 2.5, 1.5, 1.0, -0.5, -0.5, 0.0, 1.5, 2.5, 3.0],
    ),
    (
        "electronic",
        [5.0, 4.0, 1.5, 0.0, -1.5, 1.0, 0.5, 1.5, 4.0, 5.0],
    ),
    (
        "acoustic",
        [3.0, 2.5, 2.0, 1.0, 1.5, 1.5, 2.5, 3.0, 2.5, 1.5],
    ),
    (
        "night",
        [-3.0, -2.0, -1.0, 0.0, 1.0, 1.5, 1.0, 0.0, -1.0, -2.0],
    ),
];

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::source::SineWave;

    fn rms(it: impl Iterator<Item = f32>) -> f32 {
        let v: Vec<f32> = it.collect();
        (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt()
    }

    fn level(freq: f32, s: EqSettings) -> f32 {
        let eq = Equalizer::new(s);
        // Skip the filters' settling time, then measure.
        let src = eq.wrap(SineWave::new(freq).take_duration(Duration::from_millis(600)));
        rms(src.skip(44_100 / 4))
    }

    #[test]
    fn flat_or_disabled_is_bit_exact() {
        let a: Vec<f32> = SineWave::new(440.0)
            .take_duration(Duration::from_millis(50))
            .collect();
        let mut on = EqSettings::default();
        on.enabled = true;
        let mut off = EqSettings::default();
        off.gains[3] = 9.0;
        for s in [on, off] {
            let b: Vec<f32> = Equalizer::new(s)
                .wrap(SineWave::new(440.0).take_duration(Duration::from_millis(50)))
                .collect();
            assert_eq!(a, b);
        }
    }

    #[test]
    fn band_boost_with_headroom() {
        let mut s = EqSettings {
            enabled: true,
            ..Default::default()
        };
        s.gains[5] = 6.0; // +6 dB at 1 kHz
        let flat = level(1000.0, EqSettings::default());
        let at_1k = level(1000.0, s.clone());
        let at_31 = level(31.0, s.clone());
        let db = |x: f32| 20.0 * (x / flat).log10();
        // Headroom takes the boost back off at 1 kHz and lowers everything else by 6 dB.
        assert!(db(at_1k).abs() < 0.5, "1k: {}", db(at_1k));
        assert!((db(at_31) + 6.0).abs() < 0.7, "31: {}", db(at_31));
        // Never louder than the input.
        assert!(at_1k <= flat * 1.06);
    }

    #[test]
    fn cut_lowers_band() {
        let mut s = EqSettings {
            enabled: true,
            ..Default::default()
        };
        s.gains[0] = -12.0;
        let flat = level(31.0, EqSettings::default());
        let cut = level(31.0, s);
        assert!(20.0 * (cut / flat).log10() < -9.0);
    }
}
