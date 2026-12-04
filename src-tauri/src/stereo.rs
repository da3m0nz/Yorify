//! Balance, mono and headphone crossfeed. With all three off, samples pass
//! through untouched.
//!
//! Crossfeed mixes a little of each channel into the other, low-passed
//! (first order at 700 Hz) and delayed by 0.3 ms, the way sound from two
//! speakers reaches both ears. Old hard-panned stereo then sounds less tiring
//! on headphones. The result is scaled down so it never clips.

use rodio::source::SeekError;
use rodio::Source;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Crossfeed {
    #[default]
    Off,
    Light,
    Strong,
}

impl Crossfeed {
    fn level(self) -> f32 {
        match self {
            Crossfeed::Off => 0.0,
            Crossfeed::Light => 0.3,   // about -10 dB
            Crossfeed::Strong => 0.45, // about -7 dB
        }
    }
}

/// Settings shared with every playing song.
#[derive(Default, Debug)]
pub struct StereoCtl {
    /// -1 (left only) … 0 (centre) … 1 (right only); `f32` bits.
    balance: AtomicU32,
    mono: AtomicBool,
    crossfeed: AtomicU8,
}

impl StereoCtl {
    pub fn set(&self, balance: f32, mono: bool, crossfeed: Crossfeed) {
        let b = if balance.is_finite() {
            balance.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        self.balance.store(b.to_bits(), Ordering::Relaxed);
        self.mono.store(mono, Ordering::Relaxed);
        self.crossfeed.store(crossfeed as u8, Ordering::Relaxed);
    }
    fn get(&self) -> (f32, bool, Crossfeed) {
        let cf = match self.crossfeed.load(Ordering::Relaxed) {
            1 => Crossfeed::Light,
            2 => Crossfeed::Strong,
            _ => Crossfeed::Off,
        };
        (
            f32::from_bits(self.balance.load(Ordering::Relaxed)),
            self.mono.load(Ordering::Relaxed),
            cf,
        )
    }
}

pub struct Stereo<S> {
    inner: S,
    ctl: Arc<StereoCtl>,
    /// The left sample of the frame being made, and the right one waiting.
    pending: Option<f32>,
    ch_i: u16,
    // Crossfeed state: low-pass memory and delay lines for each side.
    lp: [f32; 2],
    delay: [Vec<f32>; 2],
    di: usize,
    rate: u32,
    alpha: f32,
}

impl<S: Source<Item = f32>> Stereo<S> {
    pub fn new(inner: S, ctl: Arc<StereoCtl>) -> Self {
        let mut s = Stereo {
            inner,
            ctl,
            pending: None,
            ch_i: 0,
            lp: [0.0; 2],
            delay: [vec![], vec![]],
            di: 0,
            rate: 0,
            alpha: 0.0,
        };
        s.setup();
        s
    }

    fn setup(&mut self) {
        let rate = self.inner.sample_rate().max(1);
        if rate == self.rate {
            return;
        }
        self.rate = rate;
        let n = ((rate as f32 * 0.0003).round() as usize).max(1);
        self.delay = [vec![0.0; n], vec![0.0; n]];
        self.di = 0;
        self.alpha = 1.0 - (-std::f32::consts::TAU * 700.0 / rate as f32).exp();
    }

    /// Processes one stereo frame.
    fn frame(&mut self, l: f32, r: f32) -> (f32, f32) {
        let (balance, mono, cf) = self.ctl.get();
        let (mut l, mut r) = (l, r);
        if mono {
            let m = 0.5 * (l + r);
            l = m;
            r = m;
        }
        let k = cf.level();
        if k > 0.0 {
            self.setup();
            // Low-pass each side, delay it, and add it to the other side.
            self.lp[0] += self.alpha * (l - self.lp[0]);
            self.lp[1] += self.alpha * (r - self.lp[1]);
            let from_l = std::mem::replace(&mut self.delay[0][self.di], self.lp[0]);
            let from_r = std::mem::replace(&mut self.delay[1][self.di], self.lp[1]);
            self.di = (self.di + 1) % self.delay[0].len();
            let norm = 1.0 / (1.0 + k);
            (l, r) = ((l + k * from_r) * norm, (r + k * from_l) * norm);
        }
        if balance != 0.0 {
            l *= (1.0 - balance).min(1.0);
            r *= (1.0 + balance).min(1.0);
        }
        (l, r)
    }

    fn active(&self) -> bool {
        let (b, m, cf) = self.ctl.get();
        b != 0.0 || m || cf != Crossfeed::Off
    }
}

impl<S: Source<Item = f32>> Iterator for Stereo<S> {
    type Item = f32;

    #[inline]
    fn next(&mut self) -> Option<f32> {
        if let Some(r) = self.pending.take() {
            return Some(r);
        }
        let s = self.inner.next()?;
        if self.inner.channels() != 2 {
            return Some(s);
        }
        if self.ch_i == 0 && self.active() {
            let r = self.inner.next()?;
            let (l, r) = self.frame(s, r);
            self.pending = Some(r);
            return Some(l);
        }
        self.ch_i ^= 1;
        Some(s)
    }
}

impl<S: Source<Item = f32>> Source for Stereo<S> {
    fn current_frame_len(&self) -> Option<usize> {
        self.inner
            .current_frame_len()
            .map(|n| n + self.pending.is_some() as usize)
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
        self.pending = None;
        self.ch_i = 0;
        self.inner.try_seek(pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::buffer::SamplesBuffer;

    fn run(samples: Vec<f32>, balance: f32, mono: bool, cf: Crossfeed) -> Vec<f32> {
        let ctl = Arc::new(StereoCtl::default());
        ctl.set(balance, mono, cf);
        Stereo::new(SamplesBuffer::new(2, 44_100, samples), ctl).collect()
    }

    #[test]
    fn off_is_bit_perfect() {
        let input: Vec<f32> = (0..1000)
            .map(|i| ((i * 37 % 101) as f32 / 101.0) - 0.5)
            .collect();
        assert!(run(input.clone(), 0.0, false, Crossfeed::Off) == input);
    }

    #[test]
    fn balance_mono_and_crossfeed() {
        // Left only: a full-scale 100 Hz tone; right silent.
        let input: Vec<f32> = (0..44_100)
            .flat_map(|i| {
                [
                    (std::f32::consts::TAU * 100.0 * i as f32 / 44_100.0).sin(),
                    0.0,
                ]
            })
            .collect();
        let right_rms = |v: &[f32]| {
            (v.iter().skip(1).step_by(2).map(|s| s * s).sum::<f32>() / (v.len() / 2) as f32).sqrt()
        };
        let left_rms = |v: &[f32]| {
            (v.iter().step_by(2).map(|s| s * s).sum::<f32>() / (v.len() / 2) as f32).sqrt()
        };

        let m = run(input.clone(), 0.0, true, Crossfeed::Off);
        assert!(
            (left_rms(&m) - right_rms(&m)).abs() < 1e-4,
            "mono: both sides equal"
        );

        let b = run(input.clone(), 0.5, false, Crossfeed::Off);
        assert!(
            (left_rms(&b) - 0.5 * left_rms(&input)).abs() < 1e-3,
            "balance right halves the left"
        );

        let x = run(input.clone(), 0.0, false, Crossfeed::Strong);
        let ratio = right_rms(&x) / left_rms(&x);
        assert!(
            ratio > 0.3 && ratio < 0.5,
            "a low tone crosses over: {ratio}"
        );
        assert!(x.iter().all(|s| s.abs() <= 1.0), "never clips");
    }
}
