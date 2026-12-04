//! Playback speed without changing the pitch (WSOLA: waveform-similarity
//! overlap-add), for audiobooks, podcasts and practice.
//!
//! At 1× the samples pass through untouched (bit-perfect). At other speeds the
//! input is cut into overlapping Hann-windowed pieces (about 40 ms). Each piece
//! is taken near its ideal place and shifted to where it best continues the
//! previous one, so there is no echo or warble.
//!
//! The song position is counted here, in song time, because the output runs
//! faster or slower than the song.

use rodio::source::SeekError;
use rodio::Source;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Playback speed shared by every song, and the pitch ratio of the pitch effect
/// (time is stretched by speed ÷ pitch, so a pitch change keeps the tempo); `f32` bits.
#[derive(Debug)]
pub struct Speed(AtomicU32, AtomicU32);

impl Default for Speed {
    fn default() -> Self {
        Speed(AtomicU32::new(1f32.to_bits()), AtomicU32::new(1f32.to_bits()))
    }
}

impl Speed {
    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
    pub fn set(&self, v: f32) {
        self.0.store(v.clamp(0.5, 2.0).to_bits(), Ordering::Relaxed);
    }
    pub fn set_pitch(&self, ratio: f32) {
        self.1.store(ratio.clamp(0.5, 2.0).to_bits(), Ordering::Relaxed);
    }
    /// How much faster the song's time runs through the time stretcher.
    pub fn stretch(&self) -> f32 {
        (self.get() / f32::from_bits(self.1.load(Ordering::Relaxed))).clamp(0.25, 4.0)
    }
}

/// Where a song is, in its own time: frames played and the sample rate.
#[derive(Default, Debug)]
pub struct Clock {
    frames: AtomicU64,
    rate: AtomicU32,
}

impl Clock {
    pub fn position(&self) -> Duration {
        let rate = self.rate.load(Ordering::Relaxed).max(1) as f64;
        Duration::from_secs_f64(self.frames.load(Ordering::Relaxed) as f64 / rate)
    }
}

pub struct Tempo<S: Source<Item = f32>> {
    inner: S,
    speed: Arc<Speed>,
    clock: Arc<Clock>,
    ch: usize,
    /// Window length and hop, in frames.
    n: usize,
    hop: usize,
    /// How far a piece may move from its ideal place, in frames.
    search: usize,
    window: Vec<f32>,
    /// Input not yet used; `input[0]` is song frame `base`.
    input: VecDeque<f32>,
    base: u64,
    out: VecDeque<f32>,
    /// Second half of the last windowed piece, still to be overlapped.
    tail: Vec<f32>,
    /// Ideal place of the next piece, and where the last piece started.
    ideal: f64,
    prev: Option<u64>,
    stretching: bool,
    ended: bool,
    /// Samples into the current frame (pass-through).
    ch_i: usize,
}

impl<S: Source<Item = f32>> Tempo<S> {
    pub fn new(inner: S, speed: Arc<Speed>, clock: Arc<Clock>) -> Self {
        let rate = inner.sample_rate() as usize;
        let ch = inner.channels().max(1) as usize;
        let n = (rate / 25).max(256) & !1; // 40 ms, even
        let hop = n / 2;
        let window = (0..n)
            .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos())
            .collect();
        clock.rate.store(rate as u32, Ordering::Relaxed);
        clock.frames.store(0, Ordering::Relaxed);
        Tempo {
            inner,
            speed,
            clock,
            ch,
            n,
            hop,
            search: rate / 100, // ±10 ms
            window,
            input: VecDeque::new(),
            base: 0,
            out: VecDeque::new(),
            tail: vec![],
            ideal: 0.0,
            prev: None,
            stretching: false,
            ended: false,
            ch_i: 0,
        }
    }

    /// Reads input until it holds song frames up to `until`, or the song ends.
    fn fill(&mut self, until: u64) {
        let want = (until.saturating_sub(self.base) as usize) * self.ch;
        while self.input.len() < want && !self.ended {
            match self.inner.next() {
                Some(s) => self.input.push_back(s),
                None => self.ended = true,
            }
        }
    }

    fn frames_in(&self) -> u64 {
        (self.input.len() / self.ch) as u64
    }

    fn drop_before(&mut self, frame: u64) {
        let n = (frame.saturating_sub(self.base) as usize).min(self.input.len() / self.ch);
        self.input.drain(..n * self.ch);
        self.base += n as u64;
    }

    /// Mono value of song frame `f` (must be buffered).
    #[inline]
    fn mono(&self, f: u64) -> f32 {
        let i = (f - self.base) as usize * self.ch;
        let mut s = 0.0;
        for c in 0..self.ch {
            s += self.input[i + c];
        }
        s
    }

    /// The start near `ideal` whose first half best matches what naturally follows `prev`.
    fn best_start(&self, ideal: u64, natural: u64) -> u64 {
        let lo = ideal.saturating_sub(self.search as u64).max(self.base);
        let hi = ideal + self.search as u64;
        let avail = self.base + self.frames_in();
        let len = self.hop as u64;
        if natural + len > avail {
            return ideal.max(lo);
        }
        let (mut best, mut best_score) = (ideal.max(lo), f32::MIN);
        // Every second candidate and every fourth sample: plenty for speech and music.
        let mut s = lo;
        while s <= hi && s + len <= avail {
            let (mut xy, mut yy) = (0.0f32, 1e-9f32);
            let mut k = 0;
            while k < len {
                let x = self.mono(natural + k);
                let y = self.mono(s + k);
                xy += x * y;
                yy += y * y;
                k += 4;
            }
            let score = xy / yy.sqrt();
            if score > best_score {
                best_score = score;
                best = s;
            }
            s += 2;
        }
        best
    }

    /// Makes one hop of stretched output. Returns false at the end of the song.
    fn stretch_hop(&mut self, speed: f32) -> bool {
        let ideal = self.ideal.round() as u64;
        self.fill(ideal + (self.search + self.n) as u64);
        let start = match self.prev {
            None => ideal.max(self.base),
            Some(p) => self.best_start(ideal, p + self.hop as u64),
        };
        let avail = self.base + self.frames_in();
        if start + self.n as u64 > avail {
            // The end: let the last piece ring out.
            self.out.extend(self.tail.drain(..));
            let rest = avail.saturating_sub(start).min(self.hop as u64);
            for f in 0..rest {
                for c in 0..self.ch {
                    let i = (start + f - self.base) as usize * self.ch + c;
                    self.out.push_back(self.input[i]);
                }
            }
            self.clock.frames.store(avail, Ordering::Relaxed);
            self.drop_before(avail);
            return !self.out.is_empty();
        }
        let off = (start - self.base) as usize * self.ch;
        let half = self.hop * self.ch;
        let mut piece = Vec::with_capacity(self.n * self.ch);
        for f in 0..self.n {
            let w = self.window[f];
            for c in 0..self.ch {
                piece.push(self.input[off + f * self.ch + c] * w);
            }
        }
        if self.tail.len() != half {
            self.tail = vec![0.0; half];
        }
        for i in 0..half {
            self.out.push_back(self.tail[i] + piece[i]);
        }
        self.tail.copy_from_slice(&piece[half..]);
        self.clock.frames.store(start, Ordering::Relaxed);
        self.prev = Some(start);
        self.ideal += self.hop as f64 * speed as f64;
        let keep = (self.ideal as u64)
            .saturating_sub(self.search as u64)
            .min(start + self.hop as u64);
        self.drop_before(keep);
        true
    }

    /// Switches between pass-through and stretching at the current place.
    fn switch(&mut self, stretch: bool) {
        if stretch {
            // Start stretching where the pass-through left off.
            self.ideal = self.base as f64;
            self.prev = None;
            self.tail.clear();
        } else {
            // Continue unstretched from where the stretched output had arrived.
            let at = self.prev.map(|p| p + self.hop as u64).unwrap_or(self.base);
            self.out.clear();
            self.tail.clear();
            self.drop_before(at);
            self.clock.frames.store(self.base, Ordering::Relaxed);
        }
        self.stretching = stretch;
    }
}

impl<S: Source<Item = f32>> Iterator for Tempo<S> {
    type Item = f32;

    #[inline]
    fn next(&mut self) -> Option<f32> {
        if let Some(s) = self.out.pop_front() {
            return Some(s);
        }
        // Speed changes take effect between frames.
        if self.ch_i == 0 {
            let speed = self.speed.stretch();
            let stretch = (speed - 1.0).abs() > 0.001;
            if stretch != self.stretching {
                self.switch(stretch);
            }
            if stretch {
                if !self.stretch_hop(speed) {
                    return None;
                }
                return self.out.pop_front();
            }
        }
        // Pass-through.
        let s = match self.input.pop_front() {
            Some(s) => Some(s),
            None if self.ended => None,
            None => self.inner.next(),
        }?;
        self.ch_i += 1;
        if self.ch_i == self.ch {
            // `base` is the next song frame, whether it comes from the buffer or the file.
            self.ch_i = 0;
            self.base += 1;
            self.clock.frames.store(self.base, Ordering::Relaxed);
        }
        Some(s)
    }
}

impl<S: Source<Item = f32>> Source for Tempo<S> {
    fn current_frame_len(&self) -> Option<usize> {
        if self.stretching {
            None
        } else {
            self.inner.current_frame_len()
        }
    }
    fn channels(&self) -> u16 {
        self.ch as u16
    }
    fn sample_rate(&self) -> u32 {
        self.inner.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        self.inner.try_seek(pos)?;
        let frame = (pos.as_secs_f64() * self.inner.sample_rate() as f64) as u64;
        self.input.clear();
        self.out.clear();
        self.tail.clear();
        self.base = frame;
        self.ideal = frame as f64;
        self.prev = None;
        self.ended = false;
        self.ch_i = 0;
        self.clock.frames.store(frame, Ordering::Relaxed);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::buffer::SamplesBuffer;

    const RATE: u32 = 44_100;

    fn sine(hz: f32, secs: f32) -> Vec<f32> {
        let n = (RATE as f32 * secs) as usize;
        (0..n)
            .flat_map(|i| {
                let v = 0.5 * (std::f32::consts::TAU * hz * i as f32 / RATE as f32).sin();
                [v, v]
            })
            .collect()
    }

    fn run(samples: Vec<f32>, speed: f32) -> (Vec<f32>, Arc<Clock>) {
        let sp = Arc::new(Speed::default());
        sp.set(speed);
        let clock = Arc::new(Clock::default());
        let t = Tempo::new(SamplesBuffer::new(2, RATE, samples), sp, clock.clone());
        (t.collect(), clock)
    }

    fn pitch(s: &[f32]) -> f32 {
        let left: Vec<f32> = s.iter().step_by(2).copied().collect();
        let n = left
            .windows(2)
            .filter(|w| (w[0] < 0.0) != (w[1] < 0.0))
            .count();
        n as f32 / 2.0 / (left.len() as f32 / RATE as f32)
    }

    #[test]
    fn normal_speed_is_bit_perfect() {
        let input = sine(440.0, 1.0);
        let (out, clock) = run(input.clone(), 1.0);
        assert!(out == input);
        assert_eq!(clock.position().as_millis(), 1000);
    }

    #[test]
    fn other_speeds_keep_the_pitch() {
        for speed in [0.5f32, 0.75, 1.25, 1.5, 2.0] {
            let input = sine(440.0, 4.0);
            let (out, clock) = run(input.clone(), speed);
            let ratio = input.len() as f32 / out.len() as f32;
            assert!(
                (ratio - speed).abs() < speed * 0.03,
                "{speed}×: length ratio {ratio}"
            );
            let p = pitch(&out[4000..out.len() - 4000]);
            assert!((p - 440.0).abs() < 440.0 * 0.02, "{speed}×: pitch {p}");
            assert!(
                clock.position().as_secs_f32() > 3.9,
                "{speed}×: clock {:?}",
                clock.position()
            );
            let peak = out.iter().fold(0f32, |m, s| m.max(s.abs()));
            assert!(peak < 0.6, "{speed}×: no overshoot ({peak})");
        }
    }

    #[test]
    fn switching_speed_mid_song_and_seeking() {
        let sp = Arc::new(Speed::default());
        let clock = Arc::new(Clock::default());
        let mut t = Tempo::new(
            SamplesBuffer::new(2, RATE, sine(440.0, 6.0)),
            sp.clone(),
            clock.clone(),
        );
        let mut take = |t: &mut Tempo<_>, secs: f32| -> usize {
            let n = (RATE as f32 * secs) as usize * 2;
            t.by_ref().take(n).count()
        };
        take(&mut t, 1.0);
        assert_eq!(clock.position().as_millis(), 1000);
        sp.set(2.0);
        take(&mut t, 1.0); // 1 s of output at 2× covers about 2 s of the song
        let at = clock.position().as_secs_f32();
        assert!((at - 3.0).abs() < 0.1, "after 2×: {at}");
        sp.set(1.0);
        take(&mut t, 0.5);
        let at2 = clock.position().as_secs_f32();
        assert!((at2 - at - 0.5).abs() < 0.1, "back to 1×: {at2}");
        t.try_seek(Duration::from_millis(500)).unwrap();
        assert_eq!(clock.position().as_millis(), 500);
        let rest = t.count();
        assert_eq!(
            rest,
            (RATE as usize * 11 / 2) * 2,
            "5.5 s left after seeking to 0.5 s"
        );
    }
}
