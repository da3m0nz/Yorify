//! The spectrum shown in Now Playing.
//!
//! A tap at the end of the audio chain copies a mono mix of what is played
//! into a small ring buffer, but only while the spectrum is on screen; the
//! rest of the time it costs one flag check. A separate thread turns the
//! latest 2048 samples into 24 bands (40 Hz to 16 kHz, spaced like hearing)
//! about 30 times a second.

use parking_lot::Mutex;
use rodio::source::SeekError;
use rodio::Source;
use rustfft::{num_complex::Complex, FftPlanner};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub const BANDS: usize = 24;
const SIZE: usize = 2048;

#[derive(Default)]
pub struct Analyzer {
    on: AtomicBool,
    rate: AtomicU32,
    /// Samples written so far; tells the thread whether anything new arrived.
    written: AtomicU64,
    ring: Mutex<Vec<f32>>,
}

impl Analyzer {
    pub fn new() -> Arc<Self> {
        Arc::new(Analyzer {
            ring: Mutex::new(vec![0.0; SIZE]),
            ..Default::default()
        })
    }

    pub fn set_on(&self, on: bool) {
        self.on.store(on, Ordering::Relaxed);
    }

    fn push(&self, samples: &[f32], rate: u32) {
        let w = self.written.load(Ordering::Relaxed);
        // Never wait on the audio thread: skip this block if the reader holds the lock.
        if let Some(mut ring) = self.ring.try_lock() {
            for (i, s) in samples.iter().enumerate() {
                let at = (w as usize + i) % SIZE;
                ring[at] = *s;
            }
            self.rate.store(rate, Ordering::Relaxed);
            self.written
                .store(w + samples.len() as u64, Ordering::Relaxed);
        }
    }

    /// Runs the analysis thread; `emit` gets the bands (0 to 1) while the spectrum is on.
    pub fn run(self: Arc<Self>, emit: impl Fn(&[f32; BANDS]) + Send + 'static) {
        std::thread::Builder::new()
            .name("spectrum".into())
            .spawn(move || {
                let fft = FftPlanner::<f32>::new().plan_fft_forward(SIZE);
                let window: Vec<f32> = (0..SIZE)
                    .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / SIZE as f32).cos())
                    .collect();
                let mut buf = vec![Complex::new(0.0, 0.0); SIZE];
                let mut bands = [0f32; BANDS];
                let mut last = 0u64;
                let mut idle = 0;
                loop {
                    if !self.on.load(Ordering::Relaxed) {
                        bands = [0.0; BANDS];
                        std::thread::sleep(Duration::from_millis(200));
                        continue;
                    }
                    std::thread::sleep(Duration::from_millis(33));
                    let written = self.written.load(Ordering::Relaxed);
                    let fresh = written != last;
                    last = written;
                    let mut target = [0f32; BANDS];
                    if fresh {
                        idle = 0;
                        {
                            let ring = self.ring.lock();
                            let start = written as usize % SIZE;
                            for i in 0..SIZE {
                                buf[i] = Complex::new(ring[(start + i) % SIZE] * window[i], 0.0);
                            }
                        }
                        fft.process(&mut buf);
                        let rate = self.rate.load(Ordering::Relaxed).max(1) as f32;
                        target = to_bands(&buf, rate);
                    } else {
                        idle += 1;
                    }
                    // Bars rise at once and fall smoothly; when playback stops they settle to zero.
                    for (b, t) in bands.iter_mut().zip(target) {
                        *b = if t > *b { t } else { (*b * 0.82).max(t) };
                    }
                    if idle < 60 || bands.iter().any(|b| *b > 0.001) {
                        emit(&bands);
                    }
                }
            })
            .expect("spawn spectrum thread");
    }
}

/// Spectrum to bands: the loudest bin in each band, from -70 dB (0) to 0 dB (1).
fn to_bands(spec: &[Complex<f32>], rate: f32) -> [f32; BANDS] {
    let mut out = [0f32; BANDS];
    let (lo, hi) = (40f32, 16_000f32.min(rate / 2.0));
    let bin_hz = rate / SIZE as f32;
    for (i, o) in out.iter_mut().enumerate() {
        let f0 = lo * (hi / lo).powf(i as f32 / BANDS as f32);
        let f1 = lo * (hi / lo).powf((i + 1) as f32 / BANDS as f32);
        let (b0, b1) = (
            (f0 / bin_hz) as usize,
            ((f1 / bin_hz) as usize).max(f0 as usize / bin_hz as usize + 1),
        );
        let peak = spec[b0.min(SIZE / 2)..b1.min(SIZE / 2).max(b0.min(SIZE / 2) + 1)]
            .iter()
            .map(|c| c.norm())
            .fold(0f32, f32::max);
        // A full-scale sine through a Hann window peaks at SIZE / 4.
        let db = 20.0 * (peak / (SIZE as f32 / 4.0)).max(1e-9).log10();
        *o = ((db + 70.0) / 70.0).clamp(0.0, 1.0);
    }
    out
}

/// Copies what is played to the analyzer while it is on.
pub struct Tap<S> {
    inner: S,
    an: Arc<Analyzer>,
    block: Vec<f32>,
    acc: f32,
    ch_i: u16,
}

impl<S: Source<Item = f32>> Tap<S> {
    pub fn new(inner: S, an: Arc<Analyzer>) -> Self {
        Tap {
            inner,
            an,
            block: Vec::with_capacity(512),
            acc: 0.0,
            ch_i: 0,
        }
    }
}

impl<S: Source<Item = f32>> Iterator for Tap<S> {
    type Item = f32;

    #[inline]
    fn next(&mut self) -> Option<f32> {
        let s = self.inner.next()?;
        if self.an.on.load(Ordering::Relaxed) {
            let ch = self.inner.channels().max(1);
            self.acc += s;
            self.ch_i += 1;
            if self.ch_i >= ch {
                self.block.push(self.acc / ch as f32);
                self.acc = 0.0;
                self.ch_i = 0;
                if self.block.len() >= 512 {
                    self.an.push(&self.block, self.inner.sample_rate());
                    self.block.clear();
                }
            }
        }
        Some(s)
    }
}

impl<S: Source<Item = f32>> Source for Tap<S> {
    fn current_frame_len(&self) -> Option<usize> {
        self.inner.current_frame_len()
    }
    fn channels(&self) -> u16 {
        self.inner.channels()
    }
    fn sample_rate(&self) -> u32 {
        self.inner.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        self.ch_i = 0;
        self.acc = 0.0;
        self.inner.try_seek(pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_lights_its_band() {
        let rate = 44_100.0;
        let mut buf: Vec<Complex<f32>> = (0..SIZE)
            .map(|i| {
                let w = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / SIZE as f32).cos();
                Complex::new(
                    (std::f32::consts::TAU * 1000.0 * i as f32 / rate).sin() * w,
                    0.0,
                )
            })
            .collect();
        FftPlanner::<f32>::new()
            .plan_fft_forward(SIZE)
            .process(&mut buf);
        let b = to_bands(&buf, rate);
        let loudest = (0..BANDS).max_by(|&x, &y| b[x].total_cmp(&b[y])).unwrap();
        let f0 = 40f32 * (16_000f32 / 40.0).powf(loudest as f32 / BANDS as f32);
        let f1 = 40f32 * (16_000f32 / 40.0).powf((loudest + 1) as f32 / BANDS as f32);
        assert!(
            f0 <= 1000.0 && 1000.0 <= f1 * 1.1,
            "1 kHz in band {loudest} ({f0:.0}–{f1:.0} Hz)"
        );
        assert!(
            b[loudest] > 0.9,
            "full scale is near the top: {}",
            b[loudest]
        );
        assert!(b[0] < 0.3, "40 Hz stays low: {}", b[0]);
    }
}
