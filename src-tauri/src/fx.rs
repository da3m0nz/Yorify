//! Sound effects: reverb, echo, chorus, flanger, bass boost, enhancer and voice
//! remover (after the equalizer), plus the pitch shift, multichannel downmix and
//! silence trimming stages. With every effect off, samples pass through untouched.

use parking_lot::Mutex;
use rodio::source::SeekError;
use rodio::Source;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct FxSettings {
    pub enabled: bool,
    /// Amounts from 0 (off) to 1.
    pub reverb: f32,
    pub echo: f32,
    /// Echo delay in milliseconds.
    pub echo_ms: f32,
    pub chorus: f32,
    pub flanger: f32,
    /// Bass boost in dB (0..12).
    pub bass: f32,
    pub enhancer: f32,
    /// Removes centred vocals (karaoke).
    pub voice_remover: bool,
    /// Pitch in semitones (-12..12), tempo unchanged.
    pub pitch: f32,
    /// The order the effects run in (see `STAGES`); missing ones keep their usual place.
    pub order: Vec<String>,
}

/// The effects that can be reordered, in their usual order.
pub const STAGES: [&str; 7] = ["voice", "bass", "enhancer", "chorus", "flanger", "echo", "reverb"];

impl Default for FxSettings {
    fn default() -> Self {
        FxSettings {
            enabled: false,
            reverb: 0.0,
            echo: 0.0,
            echo_ms: 300.0,
            chorus: 0.0,
            flanger: 0.0,
            bass: 0.0,
            enhancer: 0.0,
            voice_remover: false,
            pitch: 0.0,
            order: STAGES.iter().map(|s| s.to_string()).collect(),
        }
    }
}

impl FxSettings {
    pub fn clamped(mut self) -> Self {
        let c = |v: f32, lo: f32, hi: f32| if v.is_finite() { v.clamp(lo, hi) } else { 0.0 };
        self.reverb = c(self.reverb, 0.0, 1.0);
        self.echo = c(self.echo, 0.0, 1.0);
        self.echo_ms = c(self.echo_ms, 50.0, 1500.0);
        self.chorus = c(self.chorus, 0.0, 1.0);
        self.flanger = c(self.flanger, 0.0, 1.0);
        self.bass = c(self.bass, 0.0, 12.0);
        self.enhancer = c(self.enhancer, 0.0, 1.0);
        self.pitch = c(self.pitch, -12.0, 12.0);
        // Known names once each, then any that are missing in their usual place.
        let mut order: Vec<String> = vec![];
        for n in &self.order {
            if STAGES.contains(&n.as_str()) && !order.contains(n) {
                order.push(n.clone());
            }
        }
        for n in STAGES {
            if !order.iter().any(|o| o == n) {
                order.push(n.to_string());
            }
        }
        self.order = order;
        self
    }
    /// The stage numbers (indexes into `STAGES`) in the chosen order.
    fn stages(&self) -> [u8; 7] {
        let mut out = [0u8; 7];
        for (i, n) in self.order.iter().take(7).enumerate() {
            out[i] = STAGES.iter().position(|s| s == n).unwrap_or(i) as u8;
        }
        out
    }
    fn active(&self) -> bool {
        self.enabled
            && (self.reverb > 0.0
                || self.echo > 0.0
                || self.chorus > 0.0
                || self.flanger > 0.0
                || self.bass > 0.0
                || self.enhancer > 0.0
                || self.voice_remover)
    }
    /// Pitch as a frequency ratio (1 = unchanged).
    pub fn pitch_ratio(&self) -> f32 {
        if self.enabled && self.pitch != 0.0 {
            2f32.powf(self.pitch / 12.0)
        } else {
            1.0
        }
    }
}

/// Settings shared with every playing song; a version number tells sources to reload.
#[derive(Default)]
pub struct Effects {
    settings: Mutex<FxSettings>,
    version: AtomicU64,
}

impl Effects {
    pub fn new(s: FxSettings) -> Arc<Self> {
        Arc::new(Effects {
            settings: Mutex::new(s.clamped()),
            version: AtomicU64::new(1),
        })
    }
    pub fn set(&self, s: FxSettings) {
        *self.settings.lock() = s.clamped();
        self.version.fetch_add(1, Ordering::Release);
    }
    pub fn settings(&self) -> FxSettings {
        self.settings.lock().clone()
    }
}

// ------------------------------------------------------------ building blocks

/// One-pole low-pass.
#[derive(Clone, Copy, Default)]
struct OnePole {
    a: f32,
    z: f32,
}
impl OnePole {
    fn new(hz: f32, rate: f32) -> Self {
        OnePole {
            a: 1.0 - (-std::f32::consts::TAU * hz / rate).exp(),
            z: 0.0,
        }
    }
    #[inline]
    fn run(&mut self, x: f32) -> f32 {
        self.z += self.a * (x - self.z);
        self.z
    }
}

/// RBJ low shelf.
#[derive(Clone, Copy, Default)]
struct Shelf {
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
}
impl Shelf {
    fn low(hz: f32, db: f32, rate: f32) -> Self {
        let a = 10f32.powf(db / 40.0);
        let w = std::f32::consts::TAU * hz / rate;
        let (sw, cw) = w.sin_cos();
        let alpha = sw / 2.0 * (2f32).sqrt();
        let k = 2.0 * a.sqrt() * alpha;
        let a0 = (a + 1.0) + (a - 1.0) * cw + k;
        Shelf {
            b: [
                a * ((a + 1.0) - (a - 1.0) * cw + k) / a0,
                2.0 * a * ((a - 1.0) - (a + 1.0) * cw) / a0,
                a * ((a + 1.0) - (a - 1.0) * cw - k) / a0,
            ],
            a: [
                -2.0 * ((a - 1.0) + (a + 1.0) * cw) / a0,
                ((a + 1.0) + (a - 1.0) * cw - k) / a0,
            ],
            z: [0.0; 2],
        }
    }
    #[inline]
    fn run(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// A delay line with fractional reads.
struct Delay {
    buf: Vec<f32>,
    pos: usize,
}
impl Delay {
    fn new(len: usize) -> Self {
        Delay {
            buf: vec![0.0; len.max(4)],
            pos: 0,
        }
    }
    #[inline]
    fn push(&mut self, x: f32) {
        self.buf[self.pos] = x;
        self.pos = (self.pos + 1) % self.buf.len();
    }
    /// The sample `d` samples ago (d ≥ 1, may be fractional).
    #[inline]
    fn read(&self, d: f32) -> f32 {
        let n = self.buf.len();
        let d = d.clamp(1.0, (n - 2) as f32);
        let i = d.floor() as usize;
        let f = d - i as f32;
        let a = self.buf[(self.pos + n - i) % n];
        let b = self.buf[(self.pos + n - i - 1) % n];
        a + (b - a) * f
    }
}

/// Freeverb: eight comb filters and four all-passes per channel.
struct Reverb {
    combs: [Vec<(Vec<f32>, usize, f32)>; 2],
    alls: [Vec<(Vec<f32>, usize)>; 2],
}
impl Reverb {
    fn new(rate: f32) -> Self {
        let scale = rate / 44_100.0;
        let combs = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
        let alls = [556, 441, 341, 225];
        let make = |spread: usize| {
            (
                combs
                    .iter()
                    .map(|n| (vec![0.0; ((n + spread) as f32 * scale) as usize + 1], 0, 0.0))
                    .collect(),
                alls.iter()
                    .map(|n| (vec![0.0; ((n + spread) as f32 * scale) as usize + 1], 0))
                    .collect(),
            )
        };
        let (c0, a0) = make(0);
        let (c1, a1) = make(23);
        Reverb {
            combs: [c0, c1],
            alls: [a0, a1],
        }
    }
    #[inline]
    fn run(&mut self, ch: usize, x: f32) -> f32 {
        let (feedback, damp) = (0.84, 0.2);
        let mut out = 0.0;
        for (buf, pos, store) in &mut self.combs[ch] {
            let y = buf[*pos];
            *store = y * (1.0 - damp) + *store * damp;
            buf[*pos] = x * 0.015 + *store * feedback;
            *pos = (*pos + 1) % buf.len();
            out += y;
        }
        for (buf, pos) in &mut self.alls[ch] {
            let b = buf[*pos];
            buf[*pos] = out + b * 0.5;
            *pos = (*pos + 1) % buf.len();
            out = b - out;
        }
        out
    }
}

/// The effect chain for one stereo song.
struct Chain {
    s: FxSettings,
    rate: f32,
    bass: [Shelf; 2],
    hi_lp: [OnePole; 2],
    vocal_lo: OnePole,
    echo: [Delay; 2],
    mod_line: [Delay; 2],
    flange: [Delay; 2],
    lfo: f32,
    reverb: Reverb,
    makeup: f32,
    stages: [u8; 7],
}

impl Chain {
    fn new(s: FxSettings, rate: u32) -> Self {
        let r = rate as f32;
        let bass = Shelf::low(110.0, s.bass, r);
        Chain {
            bass: [bass, bass],
            hi_lp: [OnePole::new(3000.0, r); 2],
            vocal_lo: OnePole::new(160.0, r),
            echo: [Delay::new((r * 1.6) as usize), Delay::new((r * 1.6) as usize)],
            mod_line: [Delay::new((r * 0.05) as usize), Delay::new((r * 0.05) as usize)],
            flange: [Delay::new((r * 0.02) as usize), Delay::new((r * 0.02) as usize)],
            lfo: 0.0,
            reverb: Reverb::new(r),
            // Bass boost is offset so it doesn't clip; effects that add energy are scaled down.
            makeup: 10f32.powf(-s.bass / 20.0) / (1.0 + 0.5 * (s.reverb + s.echo + s.chorus * 0.5)),
            rate: r,
            stages: s.stages(),
            s,
        }
    }

    #[inline]
    fn stage(&mut self, n: u8, l: f32, r: f32) -> (f32, f32) {
        let s = &self.s;
        let (mut l, mut r) = (l, r);
        let t = self.lfo * std::f32::consts::TAU;
        match n {
            0 if s.voice_remover => {
                // The centre (vocals) cancels in L − R; keep the bass, which is usually centred too.
                let lo = self.vocal_lo.run(0.5 * (l + r));
                let side = 0.5 * (l - r);
                l = side + lo;
                r = -side + lo;
            }
            1 if s.bass > 0.0 => {
                l = self.bass[0].run(l);
                r = self.bass[1].run(r);
            }
            2 if s.enhancer > 0.0 => {
                // Add soft harmonics of the high band.
                let hl = l - self.hi_lp[0].run(l);
                let hr = r - self.hi_lp[1].run(r);
                l += s.enhancer * 0.6 * (3.0 * hl).tanh();
                r += s.enhancer * 0.6 * (3.0 * hr).tanh();
            }
            3 if s.chorus > 0.0 => {
                self.mod_line[0].push(l);
                self.mod_line[1].push(r);
                let base = 0.018 * self.rate;
                let depth = 0.004 * self.rate;
                let cl = self.mod_line[0].read(base + depth * (0.8 * t).sin());
                let cr = self.mod_line[1].read(base + depth * (0.8 * t).cos());
                l += s.chorus * 0.6 * cl;
                r += s.chorus * 0.6 * cr;
            }
            4 if s.flanger > 0.0 => {
                let d = 0.001 * self.rate + 0.003 * self.rate * (0.5 + 0.5 * (0.25 * t).sin());
                let fl = self.flange[0].read(d);
                let fr = self.flange[1].read(d);
                self.flange[0].push(l + fl * 0.5);
                self.flange[1].push(r + fr * 0.5);
                l += s.flanger * 0.7 * fl;
                r += s.flanger * 0.7 * fr;
            }
            5 if s.echo > 0.0 => {
                let d = s.echo_ms / 1000.0 * self.rate;
                let el = self.echo[0].read(d);
                let er = self.echo[1].read(d);
                self.echo[0].push(l + el * 0.35);
                self.echo[1].push(r + er * 0.35);
                l += s.echo * 0.6 * el;
                r += s.echo * 0.6 * er;
            }
            6 if s.reverb > 0.0 => {
                let input = 0.5 * (l + r);
                let wl = self.reverb.run(0, input);
                let wr = self.reverb.run(1, input);
                l += s.reverb * 0.5 * wl;
                r += s.reverb * 0.5 * wr;
            }
            _ => {}
        }
        (l, r)
    }

    #[inline]
    fn frame(&mut self, l: f32, r: f32) -> (f32, f32) {
        let (mut l, mut r) = (l, r);
        self.lfo = (self.lfo + 1.0 / self.rate) % 1000.0;
        for i in 0..7 {
            (l, r) = self.stage(self.stages[i], l, r);
        }
        (l * self.makeup, r * self.makeup)
    }
}

pub struct FxSource<S> {
    inner: S,
    fx: Arc<Effects>,
    version: u64,
    chain: Option<Chain>,
    pending: Option<f32>,
    ch_i: u16,
}

impl<S: Source<Item = f32>> FxSource<S> {
    pub fn new(inner: S, fx: Arc<Effects>) -> Self {
        FxSource {
            inner,
            fx,
            version: 0,
            chain: None,
            pending: None,
            ch_i: 0,
        }
    }
    fn refresh(&mut self) {
        let v = self.fx.version.load(Ordering::Acquire);
        if v != self.version {
            self.version = v;
            let s = self.fx.settings();
            // Keep the delay lines when only amounts change, so effects don't click.
            self.chain = s.active().then(|| match self.chain.take() {
                Some(mut c) if c.rate as u32 == self.inner.sample_rate() && c.s.bass == s.bass => {
                    c.makeup = Chain::new(s.clone(), self.inner.sample_rate()).makeup;
                    c.stages = s.stages();
                    c.s = s;
                    c
                }
                _ => Chain::new(s, self.inner.sample_rate()),
            });
        }
    }
}

impl<S: Source<Item = f32>> Iterator for FxSource<S> {
    type Item = f32;
    #[inline]
    fn next(&mut self) -> Option<f32> {
        if let Some(r) = self.pending.take() {
            return Some(r);
        }
        if self.ch_i == 0 {
            self.refresh();
        }
        let s = self.inner.next()?;
        if self.inner.channels() != 2 || self.chain.is_none() {
            self.ch_i = (self.ch_i + 1) % self.inner.channels().max(1);
            return Some(s);
        }
        let r = self.inner.next()?;
        let (l, r) = self.chain.as_mut().unwrap().frame(s, r);
        self.pending = Some(r);
        Some(l)
    }
}

impl<S: Source<Item = f32>> Source for FxSource<S> {
    fn current_frame_len(&self) -> Option<usize> {
        self.inner.current_frame_len().map(|n| n + self.pending.is_some() as usize)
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

// ------------------------------------------------------------ pitch

/// Changes pitch by resampling (cubic); the speed stage before it stretches time by
/// the inverse ratio, so the tempo stays the same. At ratio 1 samples pass through.
pub struct Pitch<S> {
    inner: S,
    fx: Arc<Effects>,
    ch: usize,
    /// Input frames, interleaved; the interpolation reads frames 0..4.
    hist: VecDeque<f32>,
    /// Output samples of the frame being returned.
    out: VecDeque<f32>,
    frac: f64,
    done: bool,
}

impl<S: Source<Item = f32>> Pitch<S> {
    pub fn new(inner: S, fx: Arc<Effects>) -> Self {
        let ch = inner.channels().max(1) as usize;
        Pitch {
            inner,
            fx,
            ch,
            hist: VecDeque::new(),
            out: VecDeque::new(),
            frac: 0.0,
            done: false,
        }
    }

    fn fill(&mut self) {
        while !self.done && self.hist.len() < 4 * self.ch {
            match self.inner.next() {
                Some(s) => self.hist.push_back(s),
                None => self.done = true,
            }
        }
    }

    fn make_frame(&mut self, ratio: f64) -> bool {
        self.fill();
        if self.hist.len() < 4 * self.ch {
            // The end: hand out what's left as it is.
            self.out.extend(self.hist.drain(..));
            return !self.out.is_empty();
        }
        let t = self.frac as f32;
        for c in 0..self.ch {
            let y = |k: usize| self.hist[k * self.ch + c];
            let (y0, y1, y2, y3) = (y(0), y(1), y(2), y(3));
            let a = -0.5 * y0 + 1.5 * y1 - 1.5 * y2 + 0.5 * y3;
            let b = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
            let cc = -0.5 * y0 + 0.5 * y2;
            self.out.push_back(((a * t + b) * t + cc) * t + y1);
        }
        self.frac += ratio;
        while self.frac >= 1.0 {
            self.frac -= 1.0;
            self.hist.drain(..self.ch.min(self.hist.len()));
            self.fill();
        }
        true
    }
}

impl<S: Source<Item = f32>> Iterator for Pitch<S> {
    type Item = f32;
    #[inline]
    fn next(&mut self) -> Option<f32> {
        if let Some(s) = self.out.pop_front() {
            return Some(s);
        }
        let ratio = self.fx.settings.lock().pitch_ratio() as f64;
        if ratio == 1.0 && self.frac == 0.0 && self.hist.is_empty() {
            return self.inner.next();
        }
        if !self.make_frame(ratio) {
            return None;
        }
        self.out.pop_front()
    }
}

impl<S: Source<Item = f32>> Source for Pitch<S> {
    fn current_frame_len(&self) -> Option<usize> {
        None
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
        self.hist.clear();
        self.out.clear();
        self.frac = 0.0;
        self.done = false;
        self.inner.try_seek(pos)
    }
}

// ------------------------------------------------------------ upmix

/// Spreads stereo (or mono) over 5.1 or 7.1 speakers, in the WAVE channel order
/// FL FR FC LFE BL BR (SL SR), or ALSA's order on Linux. Front left and right stay as they are; the centre
/// gets what both sides share, the subwoofer the bass below 120 Hz, and the
/// surrounds what differs between left and right, a little later (Haas effect)
/// so the sound stays anchored at the front. No channel can get louder than the
/// stereo input, so nothing clips.
pub struct Upmix<S> {
    inner: S,
    out: usize,
    frame: [f32; 8],
    at: usize,
    lfe: [f32; 4],
    lfe_k: [f32; 5],
    delay: Vec<f32>,
    pos: usize,
}

impl<S: Source<Item = f32>> Upmix<S> {
    pub fn new(inner: S, channels: u16) -> Self {
        let rate = inner.sample_rate().max(1) as f32;
        // Butterworth low-pass at 120 Hz for the subwoofer.
        let w = 2.0 * std::f32::consts::PI * 120.0 / rate;
        let (sin, cos) = w.sin_cos();
        let alpha = sin / (2.0 * std::f32::consts::FRAC_1_SQRT_2);
        let a0 = 1.0 + alpha;
        let b0 = (1.0 - cos) / 2.0 / a0;
        let lfe_k = [b0, 2.0 * b0, b0, -2.0 * cos / a0, (1.0 - alpha) / a0];
        let delay = vec![0.0; ((rate * 0.012) as usize).max(1)];
        Upmix {
            out: if channels >= 8 { 8 } else { 6 },
            inner,
            frame: [0.0; 8],
            at: 8,
            lfe: [0.0; 4],
            lfe_k,
            delay,
            pos: 0,
        }
    }

    /// The source's channel count, or `None` when it shouldn't be upmixed.
    fn input(&self) -> Option<usize> {
        match self.inner.channels() {
            1 => Some(1),
            2 => Some(2),
            _ => None,
        }
    }

    fn fill(&mut self) -> Option<()> {
        let ch = self.input().unwrap_or(2);
        let l = self.inner.next()?;
        let r = if ch == 2 { self.inner.next()? } else { l };
        let k = std::f32::consts::FRAC_1_SQRT_2;
        let mid = 0.5 * (l + r);
        let side = 0.5 * (l - r);
        // Subwoofer: low-passed mid, a little quieter.
        let [b0, b1, b2, a1, a2] = self.lfe_k;
        let [x1, x2, y1, y2] = self.lfe;
        let y = b0 * mid + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
        self.lfe = [mid, x1, y, y1];
        // Surrounds: the side signal, delayed.
        let late = self.delay[self.pos];
        self.delay[self.pos] = side;
        self.pos = (self.pos + 1) % self.delay.len();
        self.frame[0] = l;
        self.frame[1] = r;
        self.frame[2] = k * mid;
        self.frame[3] = k * y;
        if self.out == 8 {
            // Back pair delayed, side pair direct but quieter.
            self.frame[4] = k * late;
            self.frame[5] = -k * late;
            self.frame[6] = 0.5 * side;
            self.frame[7] = -0.5 * side;
        } else {
            self.frame[4] = k * late;
            self.frame[5] = -k * late;
        }
        // ALSA (Linux) orders speakers FL FR RL RR FC LFE (SL SR); Windows and
        // macOS use the WAVE order built above.
        if cfg!(target_os = "linux") {
            let f = self.frame;
            for (i, from) in [0, 1, 4, 5, 2, 3, 6, 7].into_iter().take(self.out).enumerate() {
                self.frame[i] = f[from];
            }
        }
        self.at = 0;
        Some(())
    }
}

impl<S: Source<Item = f32>> Iterator for Upmix<S> {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.input().is_none() {
            return self.inner.next();
        }
        if self.at >= self.out {
            self.fill()?;
        }
        let v = self.frame[self.at];
        self.at += 1;
        Some(v)
    }
}

impl<S: Source<Item = f32>> Source for Upmix<S> {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        match self.input() {
            Some(_) => self.out as u16,
            None => self.inner.channels(),
        }
    }
    fn sample_rate(&self) -> u32 {
        self.inner.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        // A seek can come halfway through a frame: finish the frame already
        // made, or every channel after it would land on the wrong speaker.
        self.lfe = [0.0; 4];
        self.delay.iter_mut().for_each(|v| *v = 0.0);
        self.inner.try_seek(pos)
    }
}

// ------------------------------------------------------------ downmix

/// Mixes 5.1 / 7.1 (or any layout above stereo) down to stereo, ITU-style:
/// centre and surrounds at −3 dB, LFE left out, scaled so it can't clip.
pub struct Downmix<S> {
    inner: S,
    ch: usize,
    pending: Option<f32>,
}

impl<S: Source<Item = f32>> Downmix<S> {
    pub fn new(inner: S) -> Self {
        Downmix {
            ch: inner.channels().max(1) as usize,
            inner,
            pending: None,
        }
    }
}

impl<S: Source<Item = f32>> Iterator for Downmix<S> {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.ch <= 2 {
            return self.inner.next();
        }
        if let Some(r) = self.pending.take() {
            return Some(r);
        }
        let mut f = vec![0.0f32; self.ch];
        for v in f.iter_mut() {
            *v = self.inner.next()?;
        }
        // Common order: FL FR FC LFE then surround pairs (left, right, …).
        let k = std::f32::consts::FRAC_1_SQRT_2;
        let (mut l, mut r) = (f[0], f[1]);
        if self.ch >= 3 {
            l += k * f[2];
            r += k * f[2];
        }
        let mut i = 4;
        while i + 1 < self.ch {
            l += k * f[i];
            r += k * f[i + 1];
            i += 2;
        }
        let pairs = ((self.ch.saturating_sub(4)) / 2) as f32;
        let norm = 1.0 / (1.0 + k + k * pairs);
        self.pending = Some(r * norm);
        Some(l * norm)
    }
}

impl<S: Source<Item = f32>> Source for Downmix<S> {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        self.ch.min(2) as u16
    }
    fn sample_rate(&self) -> u32 {
        self.inner.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        // Keep a waiting right sample, so left and right stay in place.
        self.inner.try_seek(pos)
    }
}

// ------------------------------------------------------------ silence trim

/// Skips digital silence (below −60 dBFS) at the start of a song and drops it at the
/// end, when it lasts over half a second. Silence inside a song is kept.
pub struct TrimSilence<S> {
    inner: S,
    ch: usize,
    started: bool,
    /// Quiet samples held back until it's clear whether music follows.
    quiet: VecDeque<f32>,
    min_quiet: usize,
    passing: usize,
}

const QUIET: f32 = 0.001;

impl<S: Source<Item = f32>> TrimSilence<S> {
    pub fn new(inner: S) -> Self {
        let ch = inner.channels().max(1) as usize;
        let min_quiet = inner.sample_rate() as usize / 2 * ch;
        TrimSilence {
            inner,
            ch,
            started: false,
            quiet: VecDeque::new(),
            min_quiet,
            passing: 0,
        }
    }
}

impl<S: Source<Item = f32>> Iterator for TrimSilence<S> {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        // Hand out held-back quiet samples once music resumed after them.
        if self.passing > 0 {
            self.passing -= 1;
            return self.quiet.pop_front();
        }
        loop {
            if !self.started {
                // Leading silence: skip whole frames while they're quiet (at most 30 s).
                let mut frame = Vec::with_capacity(self.ch);
                for _ in 0..self.ch {
                    frame.push(self.inner.next()?);
                }
                if frame.iter().all(|s| s.abs() < QUIET) && self.quiet.len() < 30 * self.min_quiet * 2 {
                    self.quiet.extend(frame);
                    continue;
                }
                self.started = true;
                // A short pause at the start is kept: only long silence is skipped.
                let keep = self.quiet.len() < self.min_quiet;
                if !keep {
                    self.quiet.clear();
                }
                self.quiet.extend(frame);
                self.passing = self.quiet.len() - 1;
                return self.quiet.pop_front();
            }
            match self.inner.next() {
                Some(s) if s.abs() < QUIET => self.quiet.push_back(s),
                Some(s) => {
                    self.quiet.push_back(s);
                    self.passing = self.quiet.len() - 1;
                    return self.quiet.pop_front();
                }
                None => {
                    // The end: long trailing silence is dropped, a short one is kept.
                    if self.quiet.len() >= self.min_quiet {
                        self.quiet.clear();
                        return None;
                    }
                    return self.quiet.pop_front();
                }
            }
            // Keep memory bounded: long quiet stretches inside a song are played as they come.
            if self.quiet.len() > 120 * self.min_quiet {
                self.passing = self.quiet.len() - 1;
                return self.quiet.pop_front();
            }
        }
    }
}

impl<S: Source<Item = f32>> Source for TrimSilence<S> {
    fn current_frame_len(&self) -> Option<usize> {
        None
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
        self.quiet.clear();
        self.passing = 0;
        self.started = true;
        self.inner.try_seek(pos)
    }
}

// ------------------------------------------------------------ fixed output rate

/// Converts to a fixed output rate (FFT resampler, rubato), for setups that want
/// one rate for everything. The resampler's delay is trimmed, so seeking stays exact.
pub struct Resample<S> {
    inner: S,
    ch: usize,
    out_rate: u32,
    rs: rubato::Fft<f32>,
    inbuf: Vec<f32>,
    outbuf: Vec<f32>,
    out: VecDeque<f32>,
    /// Output frames still to drop (the resampler's delay).
    skip: usize,
    done: bool,
    tail: usize,
}

impl<S: Source<Item = f32>> Resample<S> {
    pub fn new(inner: S, out_rate: u32) -> Result<Self, String> {
        use rubato::Resampler;
        let ch = inner.channels().max(1) as usize;
        let rs = rubato::Fft::<f32>::new(
            inner.sample_rate() as usize,
            out_rate as usize,
            1024,
            ch,
            rubato::FixedSync::Input,
        )
        .map_err(|e| e.to_string())?;
        let skip = rs.output_delay();
        let max_out = rs.output_frames_max();
        Ok(Resample {
            inner,
            ch,
            out_rate,
            inbuf: vec![0.0; 1024 * ch],
            outbuf: vec![0.0; max_out * ch],
            out: VecDeque::new(),
            skip,
            done: false,
            tail: 0,
            rs,
        })
    }

    fn refill(&mut self) -> bool {
        use rubato::audioadapter_buffers::direct::InterleavedSlice;
        use rubato::Resampler;
        let need = self.rs.input_frames_next();
        let mut got = 0;
        if !self.done {
            for f in 0..need {
                for c in 0..self.ch {
                    match self.inner.next() {
                        Some(s) => self.inbuf[f * self.ch + c] = s,
                        None => {
                            self.done = true;
                            break;
                        }
                    }
                }
                if self.done {
                    break;
                }
                got = f + 1;
            }
        }
        if self.done {
            // Flush the resampler's delay with silence, then stop.
            if got == 0 {
                if self.tail > self.rs.output_delay() / need + 1 {
                    return false;
                }
                self.tail += 1;
            }
            for v in &mut self.inbuf[got * self.ch..] {
                *v = 0.0;
            }
        }
        let max_out = self.outbuf.len() / self.ch;
        let (Ok(input), Ok(mut output)) = (
            InterleavedSlice::new(&self.inbuf, self.ch, need),
            InterleavedSlice::new_mut(&mut self.outbuf, self.ch, max_out),
        ) else {
            return false;
        };
        let Ok((_, produced)) = self.rs.process_into_buffer(&input, &mut output, None) else {
            return false;
        };
        let drop = self.skip.min(produced);
        self.skip -= drop;
        self.out
            .extend(&self.outbuf[drop * self.ch..produced * self.ch]);
        true
    }
}

impl<S: Source<Item = f32>> Iterator for Resample<S> {
    type Item = f32;
    #[inline]
    fn next(&mut self) -> Option<f32> {
        loop {
            if let Some(s) = self.out.pop_front() {
                return Some(s);
            }
            if !self.refill() {
                return None;
            }
        }
    }
}

impl<S: Source<Item = f32>> Source for Resample<S> {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        self.ch as u16
    }
    fn sample_rate(&self) -> u32 {
        self.out_rate
    }
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        use rubato::Resampler;
        self.inner.try_seek(pos)?;
        self.rs.reset();
        self.out.clear();
        self.skip = self.rs.output_delay();
        self.done = false;
        self.tail = 0;
        Ok(())
    }
}

#[cfg(test)]
mod order_tests {
    use super::*;

    #[test]
    fn order_is_cleaned_and_followed() {
        let s = FxSettings {
            order: vec!["reverb".into(), "nope".into(), "reverb".into(), "bass".into()],
            ..Default::default()
        }
        .clamped();
        assert_eq!(s.order[..2], ["reverb".to_string(), "bass".to_string()]);
        assert_eq!(s.order.len(), STAGES.len());
        assert_eq!(s.stages()[0], 6);

        // Bass boost before or after the enhancer (which isn't linear) sounds different.
        let run = |order: &[&str]| {
            let s = FxSettings {
                enabled: true,
                bass: 9.0,
                enhancer: 1.0,
                order: order.iter().map(|s| s.to_string()).collect(),
                ..Default::default()
            }
            .clamped();
            let mut c = Chain::new(s, 44_100);
            (0..2000).map(|i| c.frame((i as f32 * 0.01).sin(), (i as f32 * 0.013).sin()).0).sum::<f32>()
        };
        assert!((run(&["enhancer", "bass"]) - run(&["bass", "enhancer"])).abs() > 1e-3);
    }

    #[test]
    fn upmix_spreads_stereo() {
        // Left only: centre gets half, surrounds get the difference, nothing clips.
        let src = rodio::buffer::SamplesBuffer::new(2, 48_000, vec![1.0f32, 0.0].repeat(4800));
        let out: Vec<f32> = Upmix::new(src, 6).collect();
        assert_eq!(out.len(), 4800 * 6);
        let last = &out[out.len() - 6..];
        assert_eq!((last[0], last[1]), (1.0, 0.0));
        let (centre, rear) = if cfg!(target_os = "linux") { (4, 2) } else { (2, 4) };
        assert!((last[centre] - 0.5 * std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-4);
        assert!(last[rear] > 0.3 && last[rear + 1] < -0.3);
        assert!(out.iter().all(|v| v.abs() <= 1.0));
        // 7.1 has eight channels; surround sources pass through untouched.
        let src = rodio::buffer::SamplesBuffer::new(2, 44_100, vec![0.5f32; 100]);
        assert_eq!(Upmix::new(src, 8).channels(), 8);
        let src = rodio::buffer::SamplesBuffer::new(6, 44_100, vec![0.5f32; 60]);
        assert_eq!(Upmix::new(src, 8).count(), 60);
    }

    #[test]
    fn upmix_stays_aligned_after_a_seek() {
        let src = rodio::buffer::SamplesBuffer::new(2, 48_000, vec![1.0f32, 0.0].repeat(48_000));
        let mut up = Upmix::new(src, 6);
        up.next();
        up.next(); // halfway through a frame
        up.try_seek(Duration::from_millis(100)).ok();
        let rest: Vec<f32> = up.by_ref().take(4 + 6 * 100).collect();
        // The four samples left of the frame, then whole frames starting at front left.
        let last = &rest[rest.len() - 6..];
        assert_eq!((last[0], last[1]), (1.0, 0.0));
    }
}
