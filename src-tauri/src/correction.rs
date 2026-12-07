//! Headphone correction and convolution, after the equalizer.
//!
//! * Headphone correction: a parametric EQ in the EqualizerAPO format that AutoEQ
//!   publishes ("Preamp: -6.1 dB", "Filter 1: ON PK Fc 105 Hz Gain 6.4 dB Q 0.70").
//!   Profiles come from the AutoEQ project (MIT) on GitHub, or from a file.
//! * Convolution: an impulse response (a WAV or FLAC file: a room correction,
//!   a speaker or a reverb), applied with uniformly partitioned FFT convolution.
//!   The IR is matched to the song's sample rate and scaled so it never adds gain
//!   at any frequency.
//!
//! When both are off, samples pass through untouched. Like the equalizer, the
//! filter memory carries over between gapless songs.

use parking_lot::Mutex;
use rodio::source::SeekError;
use rodio::Source;
use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Filter {
    /// "PK" (peak), "LSC" (low shelf), "HSC" (high shelf), "LPQ" (low pass), "HPQ" (high pass).
    pub kind: String,
    pub freq: f32,
    pub gain: f32,
    pub q: f32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct CorrectionSettings {
    pub headphone_on: bool,
    /// The headphones (or file) the filters came from.
    pub headphone: String,
    pub preamp: f32,
    pub filters: Vec<Filter>,
    pub convolution_on: bool,
    pub ir_path: String,
    /// Share of the convolved sound, 0 to 1.
    pub ir_mix: f32,
    /// Level of the convolved sound in dB.
    pub ir_gain: f32,
}

impl Default for CorrectionSettings {
    fn default() -> Self {
        CorrectionSettings {
            headphone_on: false,
            headphone: String::new(),
            preamp: 0.0,
            filters: vec![],
            convolution_on: false,
            ir_path: String::new(),
            ir_mix: 1.0,
            ir_gain: 0.0,
        }
    }
}

impl CorrectionSettings {
    fn clamped(mut self) -> Self {
        let fin = |v: f32, lo: f32, hi: f32, d: f32| if v.is_finite() { v.clamp(lo, hi) } else { d };
        self.preamp = fin(self.preamp, -30.0, 12.0, 0.0);
        self.ir_mix = fin(self.ir_mix, 0.0, 1.0, 1.0);
        self.ir_gain = fin(self.ir_gain, -30.0, 12.0, 0.0);
        self.filters.retain(|f| f.freq.is_finite() && f.freq > 0.0 && f.gain.is_finite() && f.q.is_finite());
        self.filters.truncate(64);
        for f in &mut self.filters {
            f.gain = f.gain.clamp(-30.0, 30.0);
            f.q = if f.q > 0.0 { f.q.clamp(0.05, 50.0) } else { 0.707 };
        }
        self
    }
    fn peq_active(&self) -> bool {
        self.headphone_on && (!self.filters.is_empty() || self.preamp != 0.0)
    }
}

// ------------------------------------------------------------ EqualizerAPO text

/// Reads a parametric EQ in the EqualizerAPO format: (preamp in dB, filters).
pub fn parse_parametric(text: &str) -> Result<(f32, Vec<Filter>), String> {
    let mut preamp = 0.0;
    let mut filters = vec![];
    let num = |s: Option<&&str>| s.and_then(|v| v.trim_end_matches(',').parse::<f32>().ok());
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("Preamp:") {
            preamp += rest.split_whitespace().next().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
            continue;
        }
        if !line.starts_with("Filter") {
            continue;
        }
        let Some((_, body)) = line.split_once(':') else { continue };
        let t: Vec<&str> = body.split_whitespace().collect();
        if t.first() != Some(&"ON") {
            continue;
        }
        let kind = match t.get(1).copied().unwrap_or("") {
            "PK" | "PEQ" | "Modal" => "PK",
            "LS" | "LSC" | "LSQ" => "LSC",
            "HS" | "HSC" | "HSQ" => "HSC",
            "LP" | "LPQ" => "LPQ",
            "HP" | "HPQ" => "HPQ",
            _ => continue,
        };
        let after = |key: &str| t.iter().position(|x| *x == key).and_then(|i| num(t.get(i + 1)));
        let Some(freq) = after("Fc") else { continue };
        let gain = after("Gain").unwrap_or(0.0);
        let q = after("Q").unwrap_or(0.707);
        filters.push(Filter { kind: kind.into(), freq, gain, q });
    }
    if filters.is_empty() && preamp == 0.0 {
        return Err("No filters found. Use a parametric EQ file in the EqualizerAPO format.".into());
    }
    Ok((preamp, filters))
}

// ------------------------------------------------------------ biquads

#[derive(Clone, Copy)]
struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
}

impl Biquad {
    /// RBJ audio EQ cookbook.
    fn new(f: &Filter, rate: u32) -> Option<Biquad> {
        let fs = rate as f64;
        let freq = f.freq as f64;
        if freq >= fs * 0.49 {
            return None;
        }
        let q = f.q as f64;
        let a = 10f64.powf(f.gain as f64 / 40.0);
        let w0 = 2.0 * std::f64::consts::PI * freq / fs;
        let (sin, cos) = w0.sin_cos();
        let alpha = sin / (2.0 * q);
        let (b0, b1, b2, a0, a1, a2) = match f.kind.as_str() {
            "PK" => {
                if f.gain == 0.0 {
                    return None;
                }
                (1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a, 1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a)
            }
            "LSC" => {
                let s = 2.0 * a.sqrt() * alpha;
                (
                    a * ((a + 1.0) - (a - 1.0) * cos + s),
                    2.0 * a * ((a - 1.0) - (a + 1.0) * cos),
                    a * ((a + 1.0) - (a - 1.0) * cos - s),
                    (a + 1.0) + (a - 1.0) * cos + s,
                    -2.0 * ((a - 1.0) + (a + 1.0) * cos),
                    (a + 1.0) + (a - 1.0) * cos - s,
                )
            }
            "HSC" => {
                let s = 2.0 * a.sqrt() * alpha;
                (
                    a * ((a + 1.0) + (a - 1.0) * cos + s),
                    -2.0 * a * ((a - 1.0) + (a + 1.0) * cos),
                    a * ((a + 1.0) + (a - 1.0) * cos - s),
                    (a + 1.0) - (a - 1.0) * cos + s,
                    2.0 * ((a - 1.0) - (a + 1.0) * cos),
                    (a + 1.0) - (a - 1.0) * cos - s,
                )
            }
            "LPQ" => ((1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0, 1.0 + alpha, -2.0 * cos, 1.0 - alpha),
            "HPQ" => ((1.0 + cos) / 2.0, -(1.0 + cos), (1.0 + cos) / 2.0, 1.0 + alpha, -2.0 * cos, 1.0 - alpha),
            _ => return None,
        };
        Some(Biquad { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0 })
    }

    /// Gain in dB at a frequency, for drawing and tests.
    fn response_db(&self, freq: f64, rate: u32) -> f64 {
        let w = 2.0 * std::f64::consts::PI * freq / rate as f64;
        let z1 = Complex::new(w.cos(), -w.sin());
        let z2 = z1 * z1;
        let num = Complex::new(self.b0, 0.0) + z1 * self.b1 + z2 * self.b2;
        let den = Complex::new(1.0, 0.0) + z1 * self.a1 + z2 * self.a2;
        20.0 * (num.norm() / den.norm()).log10()
    }
}

/// The correction curve in dB at the given frequencies (for the interface).
pub fn curve(preamp: f32, filters: &[Filter], freqs: &[f32]) -> Vec<f32> {
    let rate = 96_000;
    let qs: Vec<Biquad> = filters.iter().filter_map(|f| Biquad::new(f, rate)).collect();
    freqs
        .iter()
        .map(|&f| preamp + qs.iter().map(|b| b.response_db(f as f64, rate)).sum::<f64>() as f32)
        .collect()
}

// ------------------------------------------------------------ impulse responses

/// An impulse response, one list of samples per channel.
pub struct Ir {
    pub rate: u32,
    pub channels: Vec<Vec<f32>>,
}

/// Longest impulse response used: 10 seconds.
const MAX_IR_SECS: u32 = 10;

pub fn load_ir(path: &std::path::Path) -> Result<Ir, String> {
    let dec = crate::decoder::AudioFile::open(path)?;
    let ch = dec.channels().max(1) as usize;
    let rate = dec.sample_rate();
    let max = (rate * MAX_IR_SECS) as usize * ch;
    let data: Vec<f32> = dec.take(max).collect();
    if data.len() < ch {
        return Err("The impulse response is empty.".into());
    }
    let mut channels = vec![Vec::with_capacity(data.len() / ch); ch];
    for (i, s) in data.iter().enumerate() {
        channels[i % ch].push(*s);
    }
    // More than two channels: keep the first two (left and right).
    channels.truncate(2);
    Ok(Ir { rate, channels })
}

/// The IR at another sample rate.
fn resample_ir(ir: &Ir, rate: u32) -> Result<Ir, String> {
    if ir.rate == rate {
        return Ok(Ir { rate, channels: ir.channels.clone() });
    }
    let ch = ir.channels.len();
    let n = ir.channels[0].len();
    let mut inter = Vec::with_capacity(n * ch);
    for i in 0..n {
        for c in &ir.channels {
            inter.push(c[i]);
        }
    }
    let src = rodio::buffer::SamplesBuffer::new(ch as u16, ir.rate, inter);
    let out: Vec<f32> = crate::fx::Resample::new(src, rate)?.collect();
    let mut channels = vec![Vec::with_capacity(out.len() / ch); ch];
    for (i, s) in out.iter().enumerate() {
        channels[i % ch].push(*s);
    }
    Ok(Ir { rate, channels })
}

const BLOCK: usize = 1024;

/// The IR cut into blocks, each as a spectrum, ready for convolution.
struct Kernel {
    /// parts[channel][partition] = spectrum of length 2 * BLOCK.
    parts: Vec<Vec<Vec<Complex<f32>>>>,
}

fn kernel(ir: &Ir, fft: &Arc<dyn Fft<f32>>) -> Kernel {
    let n = BLOCK * 2;
    let mut parts = vec![];
    for c in &ir.channels {
        let mut ps = vec![];
        for chunk in c.chunks(BLOCK) {
            let mut buf = vec![Complex::new(0.0, 0.0); n];
            for (i, s) in chunk.iter().enumerate() {
                buf[i].re = *s;
            }
            fft.process(&mut buf);
            ps.push(buf);
        }
        parts.push(ps);
    }
    // Never louder than the input at any frequency: scale by the loudest point
    // of the whole response.
    let mut planner = FftPlanner::<f32>::new();
    let len = ir.channels[0].len().next_power_of_two().max(n);
    let big = planner.plan_fft_forward(len);
    let mut peak = 1e-9f32;
    for c in &ir.channels {
        let mut buf = vec![Complex::new(0.0, 0.0); len];
        for (i, s) in c.iter().enumerate() {
            buf[i].re = *s;
        }
        big.process(&mut buf);
        peak = buf[..len / 2 + 1].iter().fold(peak, |m, x| m.max(x.norm()));
    }
    // The inverse FFT isn't normalized, so divide by its length as well.
    let k = 1.0 / (peak * n as f32);
    for ch in &mut parts {
        for p in ch.iter_mut() {
            p.iter_mut().for_each(|x| *x *= k);
        }
    }
    Kernel { parts }
}

/// Convolution state of one channel.
struct ConvChannel {
    /// The previous input block.
    prev: Vec<f32>,
    /// Spectra of the latest input blocks, newest at `head`.
    fdl: Vec<Vec<Complex<f32>>>,
    head: usize,
}

struct Convolver {
    kernel: Arc<Kernel>,
    fwd: Arc<dyn Fft<f32>>,
    inv: Arc<dyn Fft<f32>>,
    chans: Vec<ConvChannel>,
    scratch: Vec<Complex<f32>>,
    acc: Vec<Complex<f32>>,
}

impl Convolver {
    fn new(kernel: Arc<Kernel>, fwd: Arc<dyn Fft<f32>>, inv: Arc<dyn Fft<f32>>, channels: usize) -> Self {
        let n = BLOCK * 2;
        let parts = kernel.parts[0].len();
        let chans = (0..channels)
            .map(|_| ConvChannel { prev: vec![0.0; BLOCK], fdl: vec![vec![Complex::new(0.0, 0.0); n]; parts], head: 0 })
            .collect();
        Convolver { kernel, fwd, inv, chans, scratch: vec![Complex::new(0.0, 0.0); n], acc: vec![Complex::new(0.0, 0.0); n] }
    }

    fn reset(&mut self) {
        for c in &mut self.chans {
            c.prev.iter_mut().for_each(|x| *x = 0.0);
            c.fdl.iter_mut().for_each(|b| b.iter_mut().for_each(|x| *x = Complex::new(0.0, 0.0)));
        }
    }

    /// Convolves one block of one channel in place (overlap-save).
    fn block(&mut self, channel: usize, data: &mut [f32]) {
        let n = BLOCK * 2;
        let kparts = &self.kernel.parts[channel % self.kernel.parts.len()];
        let c = &mut self.chans[channel];
        for i in 0..BLOCK {
            self.scratch[i] = Complex::new(c.prev[i], 0.0);
            self.scratch[BLOCK + i] = Complex::new(data[i], 0.0);
        }
        c.prev.copy_from_slice(data);
        self.fwd.process(&mut self.scratch);
        let p = c.fdl.len();
        c.head = (c.head + 1) % p;
        c.fdl[c.head].copy_from_slice(&self.scratch);
        self.acc.iter_mut().for_each(|x| *x = Complex::new(0.0, 0.0));
        for (k, h) in kparts.iter().enumerate() {
            let x = &c.fdl[(c.head + p - k) % p];
            for i in 0..n {
                self.acc[i] += x[i] * h[i];
            }
        }
        self.inv.process(&mut self.acc);
        for i in 0..BLOCK {
            data[i] = self.acc[BLOCK + i].re;
        }
    }
}

// ------------------------------------------------------------ the stage

struct Bank {
    version: u64,
    rate: u32,
    channels: u16,
    peq: Vec<Biquad>,
    peq_gain: f32,
    /// mem[filter * channels + channel] = (z1, z2)
    mem: Vec<(f64, f64)>,
    conv: Option<Convolver>,
    mix: f32,
    wet_gain: f32,
}

impl Bank {
    fn empty() -> Self {
        Bank { version: 0, rate: 0, channels: 0, peq: vec![], peq_gain: 1.0, mem: vec![], conv: None, mix: 1.0, wet_gain: 1.0 }
    }

    fn active(&self) -> bool {
        !self.peq.is_empty() || self.peq_gain != 1.0 || self.conv.is_some()
    }

    fn reset(&mut self) {
        self.mem.iter_mut().for_each(|m| *m = (0.0, 0.0));
        if let Some(c) = &mut self.conv {
            c.reset();
        }
    }

    fn peq(&mut self, buf: &mut [f32], ch: usize) {
        if self.peq.is_empty() && self.peq_gain == 1.0 {
            return;
        }
        for (i, x) in buf.iter_mut().enumerate() {
            let c = i % ch;
            let mut v = *x as f64;
            for (b, q) in self.peq.iter().enumerate() {
                let m = &mut self.mem[b * ch + c];
                let y = q.b0 * v + m.0;
                m.0 = q.b1 * v - q.a1 * y + m.1;
                m.1 = q.b2 * v - q.a2 * y;
                v = y;
            }
            let v = v as f32 * self.peq_gain;
            *x = if v.is_finite() { v } else { 0.0 };
        }
    }

    /// Convolves whole blocks of `BLOCK` frames (the last one may be short).
    fn convolve(&mut self, buf: &mut [f32], ch: usize) {
        let Some(conv) = &mut self.conv else { return };
        let frames = buf.len() / ch;
        let mut one = vec![0f32; BLOCK];
        for c in 0..ch {
            for i in 0..BLOCK {
                one[i] = if i < frames { buf[i * ch + c] } else { 0.0 };
            }
            let dry: Vec<f32> = one.clone();
            conv.block(c, &mut one);
            for i in 0..frames {
                let v = dry[i] * (1.0 - self.mix) + one[i] * self.mix * self.wet_gain;
                buf[i * ch + c] = if v.is_finite() { v } else { 0.0 };
            }
        }
    }
}

pub struct Correction {
    settings: Mutex<CorrectionSettings>,
    version: AtomicU64,
    chain: Mutex<Arc<Mutex<Bank>>>,
    /// The loaded impulse response, and its kernel for the last rate asked for.
    ir: Mutex<Option<Arc<Ir>>>,
    kernels: Mutex<Option<(u32, Arc<Kernel>)>>,
    fft: Mutex<FftPlanner<f32>>,
}

impl Correction {
    pub fn new(settings: CorrectionSettings) -> Arc<Self> {
        let c = Arc::new(Correction {
            settings: Mutex::new(CorrectionSettings::default()),
            version: AtomicU64::new(1),
            chain: Mutex::new(Arc::new(Mutex::new(Bank::empty()))),
            ir: Mutex::new(None),
            kernels: Mutex::new(None),
            fft: Mutex::new(FftPlanner::new()),
        });
        if c.set(settings.clone()).is_err() {
            // A missing IR file: keep the rest, with convolution off.
            let _ = c.set(CorrectionSettings { convolution_on: false, ..settings });
        }
        c
    }

    pub fn settings(&self) -> CorrectionSettings {
        self.settings.lock().clone()
    }

    /// Applies new settings; loads the impulse response when it changed.
    pub fn set(&self, s: CorrectionSettings) -> Result<(), String> {
        let s = s.clamped();
        let old_path = self.settings.lock().ir_path.clone();
        let loaded = self.ir.lock().is_some();
        if s.convolution_on && !s.ir_path.is_empty() && (s.ir_path != old_path || !loaded) {
            let ir = load_ir(std::path::Path::new(&s.ir_path))?;
            *self.ir.lock() = Some(Arc::new(ir));
            *self.kernels.lock() = None;
        }
        *self.settings.lock() = s;
        self.version.fetch_add(1, Ordering::Release);
        Ok(())
    }

    fn kernel_for(&self, rate: u32) -> Option<Arc<Kernel>> {
        if let Some((r, k)) = self.kernels.lock().as_ref() {
            if *r == rate {
                return Some(k.clone());
            }
        }
        let ir = self.ir.lock().clone()?;
        let ir = resample_ir(&ir, rate).ok()?;
        let fft = self.fft.lock().plan_fft_forward(BLOCK * 2);
        let k = Arc::new(kernel(&ir, &fft));
        *self.kernels.lock() = Some((rate, k.clone()));
        Some(k)
    }

    fn rebuild(&self, bank: &mut Bank, version: u64, rate: u32, channels: u16) {
        let s = self.settings();
        let peq: Vec<Biquad> = if s.peq_active() { s.filters.iter().filter_map(|f| Biquad::new(f, rate)).collect() } else { vec![] };
        if peq.len() != bank.peq.len() || channels != bank.channels {
            bank.mem = vec![(0.0, 0.0); peq.len() * channels as usize];
        }
        bank.peq = peq;
        bank.peq_gain = if s.peq_active() { 10f32.powf(s.preamp / 20.0) } else { 1.0 };
        let want_conv = s.convolution_on && !s.ir_path.is_empty();
        let kernel = if want_conv { self.kernel_for(rate) } else { None };
        let same = match (&bank.conv, &kernel) {
            (Some(c), Some(k)) => Arc::ptr_eq(&c.kernel, k) && c.chans.len() == channels as usize,
            (None, None) => true,
            _ => false,
        };
        if !same {
            bank.conv = kernel.map(|k| {
                let mut p = self.fft.lock();
                let fwd = p.plan_fft_forward(BLOCK * 2);
                let inv = p.plan_fft_inverse(BLOCK * 2);
                Convolver::new(k, fwd, inv, channels as usize)
            });
        }
        bank.mix = s.ir_mix;
        bank.wet_gain = 10f32.powf(s.ir_gain / 20.0);
        bank.version = version;
        bank.rate = rate;
        bank.channels = channels;
    }

    pub fn wrap<S: Source<Item = f32>>(self: &Arc<Self>, inner: S) -> CorrectionSource<S> {
        let bank = self.chain.lock().clone();
        CorrectionSource { inner, c: self.clone(), bank, buf: Vec::with_capacity(BLOCK * 2), pos: 0, channels: 2, rate: 44_100 }
    }

    pub fn wrap_new_chain<S: Source<Item = f32>>(self: &Arc<Self>, inner: S) -> CorrectionSource<S> {
        *self.chain.lock() = Arc::new(Mutex::new(Bank::empty()));
        self.wrap(inner)
    }
}

pub struct CorrectionSource<S> {
    inner: S,
    c: Arc<Correction>,
    bank: Arc<Mutex<Bank>>,
    buf: Vec<f32>,
    pos: usize,
    channels: u16,
    rate: u32,
}

impl<S: Source<Item = f32>> CorrectionSource<S> {
    fn refill(&mut self) -> bool {
        let channels = self.inner.channels().max(1);
        let rate = self.inner.sample_rate();
        let ch = channels as usize;
        self.channels = channels;
        self.rate = rate;
        self.buf.clear();
        self.pos = 0;
        // One convolution block of whole frames.
        'fill: for _ in 0..BLOCK {
            for _ in 0..ch {
                match self.inner.next() {
                    Some(s) => self.buf.push(s),
                    None => break 'fill,
                }
            }
        }
        self.buf.truncate(self.buf.len() - self.buf.len() % ch);
        if self.buf.is_empty() {
            return false;
        }
        let version = self.c.version.load(Ordering::Acquire);
        let mut bank = self.bank.lock();
        if bank.version != version || bank.rate != rate || bank.channels != channels {
            self.c.rebuild(&mut bank, version, rate, channels);
        }
        if bank.active() {
            bank.peq(&mut self.buf, ch);
            bank.convolve(&mut self.buf, ch);
        }
        true
    }
}

impl<S: Source<Item = f32>> Iterator for CorrectionSource<S> {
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

impl<S: Source<Item = f32>> Source for CorrectionSource<S> {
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
        self.bank.lock().reset();
        self.inner.try_seek(pos)
    }
}

// ------------------------------------------------------------ AutoEQ

const AUTOEQ: &str = "https://raw.githubusercontent.com/jaakkopasanen/AutoEq/master/results/";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Headphone {
    pub name: String,
    /// Who measured them (and on what rig).
    pub source: String,
    /// Folder under AutoEQ's results, as in its index (URL-encoded).
    pub path: String,
}

/// Reads AutoEQ's results/INDEX.md: "- [Name](./source/type/Name) by Source on Rig".
pub fn parse_index(md: &str) -> Vec<Headphone> {
    md.lines()
        .filter_map(|l| {
            let l = l.strip_prefix("- [")?;
            let (name, rest) = l.split_once("](./")?;
            let (path, rest) = rest.split_once(')')?;
            let source = rest.trim().strip_prefix("by ").unwrap_or("").trim();
            if path.contains("..") {
                return None;
            }
            Some(Headphone { name: name.to_string(), source: source.to_string(), path: path.to_string() })
        })
        .collect()
}

/// The list of headphones, from a copy kept for a week.
pub async fn index(cache: &std::path::Path) -> Result<Vec<Headphone>, String> {
    let file = cache.join("autoeq-index.md");
    let fresh = std::fs::metadata(&file)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age < Duration::from_secs(7 * 86_400));
    if !fresh {
        let got = async {
            let r = crate::online::client()?.get(format!("{AUTOEQ}INDEX.md")).send().await.map_err(|e| e.to_string())?;
            if !r.status().is_success() {
                return Err(format!("AutoEQ answered {}", r.status()));
            }
            r.text().await.map_err(|e| e.to_string())
        }
        .await;
        match got {
            Ok(text) => {
                let _ = std::fs::create_dir_all(cache);
                let _ = std::fs::write(&file, &text);
            }
            // Offline: an older copy is better than nothing.
            Err(e) if !file.exists() => return Err(e),
            Err(_) => {}
        }
    }
    let text = std::fs::read_to_string(&file).map_err(|e| e.to_string())?;
    Ok(parse_index(&text))
}

/// The parametric EQ for one pair of headphones.
pub async fn profile(h: &Headphone) -> Result<(f32, Vec<Filter>), String> {
    if h.path.contains("..") || h.path.starts_with('/') {
        return Err("Not an AutoEQ profile.".into());
    }
    let last = h.path.rsplit('/').next().unwrap_or("");
    let url = format!("{AUTOEQ}{}/{last}%20ParametricEQ.txt", h.path);
    let r = crate::online::client()?.get(url).send().await.map_err(|e| e.to_string())?;
    if !r.status().is_success() {
        return Err("AutoEQ has no parametric EQ for these headphones.".into());
    }
    parse_parametric(&r.text().await.map_err(|e| e.to_string())?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::buffer::SamplesBuffer;

    const HD650: &str = "Preamp: -6.1 dB
Filter 1: ON LSC Fc 105 Hz Gain 6.4 dB Q 0.70
Filter 2: ON PK Fc 8800 Hz Gain 5.1 dB Q 1.42
Filter 3: ON PK Fc 118 Hz Gain -3.1 dB Q 0.50
Filter 4: OFF PK Fc 37 Hz Gain 0.7 dB Q 3.96
Filter 6: ON HSC Fc 10000 Hz Gain -2.1 dB Q 0.70
";

    #[test]
    fn reads_equalizer_apo_files() {
        let (pre, f) = parse_parametric(HD650).unwrap();
        assert_eq!(pre, -6.1);
        assert_eq!(f.len(), 4, "the OFF filter is skipped");
        assert_eq!(f[0], Filter { kind: "LSC".into(), freq: 105.0, gain: 6.4, q: 0.7 });
        assert_eq!(f[3].kind, "HSC");
        assert!(parse_parametric("hello").is_err());
    }

    #[test]
    fn reads_the_autoeq_index() {
        let md = "# Index\n\n- [Sennheiser HD 650](./oratory1990/over-ear/Sennheiser%20HD%20650) by oratory1990\n- [1MORE EVO](./HypetheSonics/GRAS%20RA0045%20in-ear/1MORE%20EVO) by HypetheSonics on GRAS RA0045\n- [Bad](./../x) by x\n";
        let h = parse_index(md);
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].name, "Sennheiser HD 650");
        assert_eq!(h[0].path, "oratory1990/over-ear/Sennheiser%20HD%20650");
        assert_eq!(h[1].source, "HypetheSonics on GRAS RA0045");
    }

    #[test]
    fn curve_matches_the_filters() {
        let (pre, f) = parse_parametric(HD650).unwrap();
        let c = curve(pre, &f, &[20.0, 1000.0, 8800.0]);
        // Low shelf +6.4 at 20 Hz, minus the preamp; nothing much at 1 kHz; the peak at 8.8 kHz.
        assert!((c[0] - (-6.1 + 6.4)).abs() < 1.0, "{c:?}");
        assert!((c[1] - -6.1).abs() < 0.6, "{c:?}");
        assert!(c[2] > -3.0, "{c:?}");
    }

    fn tone(freq: f32, rate: u32, secs: f32) -> Vec<f32> {
        let n = (rate as f32 * secs) as usize;
        (0..n)
            .flat_map(|i| {
                let v = (2.0 * std::f32::consts::PI * freq * i as f32 / rate as f32).sin() * 0.5;
                [v, v]
            })
            .collect()
    }

    fn rms(v: &[f32]) -> f32 {
        (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt()
    }

    #[test]
    fn off_is_bit_exact() {
        let input = tone(440.0, 44_100, 0.2);
        let c = Correction::new(CorrectionSettings { filters: parse_parametric(HD650).unwrap().1, ..Default::default() });
        let out: Vec<f32> = c.wrap(SamplesBuffer::new(2, 44_100, input.clone())).collect();
        assert_eq!(out, input);
    }

    #[test]
    fn headphone_eq_changes_the_level() {
        let (pre, filters) = parse_parametric(HD650).unwrap();
        let c = Correction::new(CorrectionSettings { headphone_on: true, preamp: pre, filters, ..Default::default() });
        let input = tone(1000.0, 44_100, 0.5);
        let out: Vec<f32> = c.wrap(SamplesBuffer::new(2, 44_100, input.clone())).collect();
        assert_eq!(out.len(), input.len());
        let db = 20.0 * (rms(&out[20_000..]) / rms(&input[20_000..])).log10();
        assert!((db - -6.1).abs() < 0.8, "{db}");
    }

    /// A mono 32-bit float WAV file.
    fn write_wav(path: &std::path::Path, rate: u32, samples: &[f32]) {
        let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        let mut w = Vec::new();
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&3u16.to_le_bytes()); // IEEE float
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&rate.to_le_bytes());
        w.extend_from_slice(&(rate * 4).to_le_bytes());
        w.extend_from_slice(&4u16.to_le_bytes());
        w.extend_from_slice(&32u16.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&(data.len() as u32).to_le_bytes());
        w.extend_from_slice(&data);
        std::fs::write(path, w).unwrap();
    }

    #[test]
    fn convolution_matches_direct_convolution() {
        let dir = std::env::temp_dir().join(format!("yorify-ir-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("ir.wav");
        // A short IR longer than one block: a click, then an echo 1500 samples later.
        let mut ir = vec![0f32; 3000];
        ir[0] = 0.5;
        ir[1500] = 0.25;
        write_wav(&wav, 44_100, &ir);
        let c = Correction::new(CorrectionSettings {
            convolution_on: true,
            ir_path: wav.to_string_lossy().into(),
            ..Default::default()
        });
        let input: Vec<f32> = (0..5000).flat_map(|i| {
            let v = ((i * 7919) % 200) as f32 / 200.0 - 0.5;
            [v, -v]
        }).collect();
        let out: Vec<f32> = c.wrap(SamplesBuffer::new(2, 44_100, input.clone())).collect();
        assert_eq!(out.len(), input.len());
        // The response peaks at 0.75 (both taps in phase), so it's scaled by 1/0.75.
        let k = 1.0 / 0.75;
        for i in [10usize, 1499, 1500, 1501, 2048, 4999] {
            let x = |j: isize| if j >= 0 { input[j as usize * 2] } else { 0.0 };
            let want = k * (0.5 * x(i as isize) + 0.25 * x(i as isize - 1500));
            assert!((out[i * 2] - want).abs() < 1e-4, "frame {i}: {} vs {want}", out[i * 2]);
            assert!((out[i * 2 + 1] + want).abs() < 1e-4);
        }
        // Half wet: halfway between.
        c.set(CorrectionSettings { ir_mix: 0.5, ..c.settings() }).unwrap();
        let half: Vec<f32> = c.wrap_new_chain(SamplesBuffer::new(2, 44_100, input.clone())).collect();
        let i = 1600;
        let want = 0.5 * input[i * 2] + 0.5 * k * (0.5 * input[i * 2] + 0.25 * input[(i - 1500) * 2]);
        assert!((half[i * 2] - want).abs() < 1e-4);
        // At another rate the IR is resampled, and the stage still runs.
        let r48: Vec<f32> = c.wrap_new_chain(SamplesBuffer::new(2, 48_000, tone(500.0, 48_000, 0.3))).collect();
        assert_eq!(r48.len(), tone(500.0, 48_000, 0.3).len());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
