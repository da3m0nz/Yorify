//! Converts songs to MP3 (LAME), Opus, Ogg Vorbis, FLAC or WAV, or with any
//! command-line encoder, for a phone or another player.
//!
//! Each song is decoded the same way it is played (CUE ranges and DSD
//! included), resampled when the format needs it, written under the chosen
//! folder by the same name pattern as "Rename files", and tagged with the
//! song's information and artwork. The originals are never touched.
//!
//! * MP3: 320 kbps, VBR V0 (best quality, smaller) or 192 kbps. MP3 allows
//!   48 kHz at most, so 88.2 / 176.4 / 352.8 kHz become 44.1 kHz and
//!   96 / 192 / 384 kHz become 48 kHz.
//! * FLAC and WAV keep the sample rate (DSD becomes 88.2 kHz) and the bit
//!   depth (16 or 24 bit); lowering to 16 bit uses triangular dither.
//!
//! * Opus (160 kbps VBR) always runs at 48 kHz; Ogg Vorbis (quality 6) keeps the rate.
//! * Another encoder (ffmpeg, qaac, wavpack, mac…) gets a WAV file and the
//!   output name: the command is written with `{in}` and `{out}`.
//! * Optional: loudness normalization (ReplayGain, measured when the song has
//!   none), and merging all songs into one file with a CUE sheet.
//!
//! AAC isn't built in: the encoders that sound good aren't licensed for a GPL
//! app; an external encoder can be used instead.

use crate::db::{Db, TrackSource};
use crate::organize;
use rayon::prelude::*;
use rodio::Source;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Format {
    Mp3V0,
    Mp3_320,
    Mp3_192,
    Flac,
    Wav,
    Opus,
    Ogg,
    External,
    /// The files as they are (songs inside CUE sheets or archives become FLAC).
    Copy,
}

/// Choices beyond the format.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Options {
    /// Same loudness for every song (ReplayGain track gain, or album gain when merging).
    pub normalize: bool,
    /// All songs in one file, with a CUE sheet next to it.
    pub merge: bool,
    /// External encoder: the command, with {in} (a WAV file) and {out}.
    pub command: String,
    /// External encoder: the extension of the files it makes.
    pub ext: String,
}

impl Format {
    fn ext(self, o: &Options) -> String {
        match self {
            Format::Flac | Format::Copy => "flac".into(),
            Format::Wav => "wav".into(),
            Format::Opus => "opus".into(),
            Format::Ogg => "ogg".into(),
            Format::External => {
                let e = o.ext.trim().trim_start_matches('.');
                if e.is_empty() { "out".into() } else { e.to_lowercase() }
            }
            _ => "mp3".into(),
        }
    }
    fn is_mp3(self) -> bool {
        matches!(self, Format::Mp3V0 | Format::Mp3_320 | Format::Mp3_192)
    }
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Done {
    pub converted: usize,
    /// Already there: not written again.
    pub skipped: usize,
    pub failed: Vec<(String, String)>,
    pub folder: String,
}

// ------------------------------------------------------------ resampling

/// Lowers the sample rate by a whole factor with a windowed-sinc low-pass
/// (Blackman, cut at 90 % of the new Nyquist frequency), one channel at a time.
struct Decimator {
    factor: usize,
    taps: Vec<f32>,
    /// Recent input per channel, newest last.
    hist: Vec<Vec<f32>>,
    phase: usize,
}

impl Decimator {
    fn new(factor: usize, channels: usize) -> Self {
        let n = 48 * factor + 1;
        let cutoff = 0.45 / factor as f64; // of the input rate
        let mid = (n / 2) as f64;
        let mut taps: Vec<f32> = (0..n)
            .map(|i| {
                let x = i as f64 - mid;
                let sinc = if x == 0.0 {
                    2.0 * cutoff
                } else {
                    (2.0 * std::f64::consts::PI * cutoff * x).sin() / (std::f64::consts::PI * x)
                };
                let w = 0.42 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / (n - 1) as f64).cos()
                    + 0.08 * (4.0 * std::f64::consts::PI * i as f64 / (n - 1) as f64).cos();
                (sinc * w) as f32
            })
            .collect();
        let sum: f32 = taps.iter().sum();
        taps.iter_mut().for_each(|t| *t /= sum);
        Decimator {
            factor,
            hist: vec![vec![0.0; n]; channels],
            taps,
            phase: 0,
        }
    }

    /// Takes interleaved frames, returns the interleaved frames at the lower rate.
    fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        let ch = self.hist.len();
        for frame in input.chunks_exact(ch) {
            for (c, s) in frame.iter().enumerate() {
                let h = &mut self.hist[c];
                h.rotate_left(1);
                *h.last_mut().unwrap() = *s;
            }
            self.phase += 1;
            if self.phase == self.factor {
                self.phase = 0;
                for h in &self.hist {
                    out.push(h.iter().zip(&self.taps).map(|(a, b)| a * b).sum());
                }
            }
        }
    }
}

/// Valid MP3 rates are 32, 44.1 and 48 kHz (and lower): the whole factor that gets there.
fn mp3_factor(rate: u32) -> Option<usize> {
    (1..=16)
        .find(|k| {
            rate % k == 0
                && matches!(
                    rate / k,
                    32_000 | 44_100 | 48_000 | 22_050 | 24_000 | 16_000
                )
        })
        .map(|k| k as usize)
}

/// FLAC and WAV keep the rate, except DSD's very high PCM rate, which becomes 88.2 kHz.
fn lossless_factor(rate: u32) -> usize {
    if rate > 192_000 && rate % 88_200 == 0 {
        (rate / 88_200) as usize
    } else {
        1
    }
}

// ------------------------------------------------------------ encoders

type Src = Box<dyn Source<Item = f32> + Send>;

/// Pulls interleaved samples from the source in blocks, resampled if needed.
struct Feed {
    dec: Src,
    channels: usize,
    rate: u32,
    dec8: Option<Decimator>,
    block: Vec<f32>,
}

impl Feed {
    fn new(dec: Src, factor_for: impl Fn(u32) -> Option<usize>) -> Result<Self, String> {
        let channels = dec.channels().max(1) as usize;
        let in_rate = dec.sample_rate();
        let factor = factor_for(in_rate)
            .ok_or_else(|| format!("{} Hz can't be converted to this format", in_rate))?;
        Ok(Feed {
            dec,
            channels,
            rate: in_rate / factor as u32,
            dec8: (factor > 1).then(|| Decimator::new(factor, channels)),
            block: Vec::with_capacity(8192),
        })
    }

    /// Next block of interleaved samples; empty at the end.
    fn next(&mut self) -> Vec<f32> {
        self.block.clear();
        let want = 4096 * self.channels;
        self.block.extend((&mut self.dec).take(want));
        let whole = self.block.len() - self.block.len() % self.channels;
        self.block.truncate(whole);
        match self.dec8.as_mut() {
            Some(d) => {
                let mut out = Vec::with_capacity(whole / d.factor + self.channels);
                d.process(&self.block, &mut out);
                if out.is_empty() && !self.block.is_empty() {
                    // Keep going: a decimator can need several blocks for one output frame.
                    return self.next();
                }
                out
            }
            None => self.block.clone(),
        }
    }
}

/// Float to integer, scaled like the decoder (so the same bit depth is lossless),
/// with triangular dither only when the bit depth goes down.
fn quantize(s: f32, bits: u32, dither: bool, rng: &mut u32) -> i32 {
    let scale = (1i64 << (bits - 1)) as f32;
    let mut v = s * scale;
    if dither {
        let mut r = || {
            *rng ^= *rng << 13;
            *rng ^= *rng >> 17;
            *rng ^= *rng << 5;
            (*rng as f32 / u32::MAX as f32) - 0.5
        };
        v += r() + r();
    }
    v.round().clamp(-scale, scale - 1.0) as i32
}

fn encode_mp3(src: Src, format: Format, out: &Path) -> Result<(), String> {
    use mp3lame_encoder::{
        Bitrate, Builder, FlushNoGap, InterleavedPcm, MonoPcm, Quality, VbrMode,
    };
    let mut feed = Feed::new(src, mp3_factor)?;
    // MP3 holds one or two channels: anything more is mixed down to stereo.
    let ch_in = feed.channels;
    let ch = ch_in.min(2);
    let e = |e: mp3lame_encoder::BuildError| format!("MP3 encoder: {e:?}");
    let mut b = Builder::new().ok_or("MP3 encoder can't start")?;
    b.set_num_channels(ch as u8).map_err(e)?;
    b.set_sample_rate(feed.rate).map_err(e)?;
    b.set_quality(Quality::Best).map_err(e)?;
    match format {
        Format::Mp3V0 => {
            b.set_vbr_mode(VbrMode::Mtrh).map_err(e)?;
            b.set_vbr_quality(Quality::Best).map_err(e)?;
        }
        Format::Mp3_192 => b.set_brate(Bitrate::Kbps192).map_err(e)?,
        _ => b.set_brate(Bitrate::Kbps320).map_err(e)?,
    }
    let mut enc = b.build().map_err(e)?;
    let mut mp3 = Vec::new();
    loop {
        let block = feed.next();
        if block.is_empty() {
            break;
        }
        let pcm: Vec<f32> = if ch_in <= 2 {
            block
        } else {
            block
                .chunks_exact(ch_in)
                .flat_map(|f| [f[0], f[1]])
                .collect()
        };
        mp3.reserve(pcm.len() * 5 / 4 + 7200);
        let r = if ch == 2 {
            enc.encode_to_vec(InterleavedPcm(&pcm), &mut mp3)
        } else {
            enc.encode_to_vec(MonoPcm(&pcm), &mut mp3)
        };
        r.map_err(|e| format!("MP3 encoder: {e:?}"))?;
    }
    mp3.reserve(7200);
    enc.flush_to_vec::<FlushNoGap>(&mut mp3)
        .map_err(|e| format!("MP3 encoder: {e:?}"))?;
    // LAME keeps the first frame free for its info tag (length, gapless padding,
    // VBR seek table) and can only fill it in now: put it back at the start.
    let mut info = Vec::with_capacity(enc.lame_tag_size().max(1));
    if enc.lame_tag_encode_to_vec(&mut info).is_some() && info.len() <= mp3.len() {
        mp3[..info.len()].copy_from_slice(&info);
    }
    std::fs::write(out, &mp3).map_err(|e| e.to_string())
}

/// Bit depth for FLAC and WAV, and whether it needs dither (the source had more bits).
/// Lossy sources and DSD have no fixed depth: they become 24 bit.
fn lossless_bits(src_bits: Option<i64>, lossy: bool) -> (u32, bool) {
    match src_bits {
        Some(b) if !lossy && b <= 16 => (16, false),
        Some(b) if !lossy && b <= 24 => (24, false),
        Some(_) if !lossy => (24, true),
        _ => (24, false),
    }
}

fn encode_flac(src: Src, bits: u32, dither: bool, out: &Path) -> Result<(), String> {
    use flacenc::component::BitRepr;
    use flacenc::error::Verify;
    let mut feed = Feed::new(src, |r| Some(lossless_factor(r)))?;
    let ch = feed.channels;
    let mut rng = 0x1234_5678u32;
    let mut samples: Vec<i32> = Vec::new();
    loop {
        let block = feed.next();
        if block.is_empty() {
            break;
        }
        samples.extend(block.iter().map(|s| quantize(*s, bits, dither, &mut rng)));
    }
    let config = flacenc::config::Encoder::default()
        .into_verified()
        .map_err(|e| format!("FLAC encoder: {e:?}"))?;
    let source =
        flacenc::source::MemSource::from_samples(&samples, ch, bits as usize, feed.rate as usize);
    let stream = flacenc::encode_with_fixed_block_size(&config, source, config.block_size)
        .map_err(|e| format!("FLAC encoder: {e:?}"))?;
    let mut sink = flacenc::bitsink::ByteSink::new();
    stream
        .write(&mut sink)
        .map_err(|e| format!("FLAC encoder: {e:?}"))?;
    std::fs::write(out, with_padding(sink.as_slice())?).map_err(|e| e.to_string())
}

/// Encodes integer samples (interleaved) straight to a FLAC file.
pub fn write_flac_samples(samples: &[i32], channels: usize, bits: usize, rate: usize, out: &Path) -> Result<(), String> {
    use flacenc::component::BitRepr;
    use flacenc::error::Verify;
    let config = flacenc::config::Encoder::default()
        .into_verified()
        .map_err(|e| format!("FLAC encoder: {e:?}"))?;
    let source = flacenc::source::MemSource::from_samples(samples, channels, bits, rate);
    let stream = flacenc::encode_with_fixed_block_size(&config, source, config.block_size)
        .map_err(|e| format!("FLAC encoder: {e:?}"))?;
    let mut sink = flacenc::bitsink::ByteSink::new();
    stream.write(&mut sink).map_err(|e| format!("FLAC encoder: {e:?}"))?;
    std::fs::write(out, with_padding(sink.as_slice())?).map_err(|e| e.to_string())
}

/// Fixes flacenc's STREAMINFO for strict readers, and adds padding.
///
/// flacenc writes STREAMINFO as the only (and last) metadata block. Like the reference
/// encoder, add 8 KB of padding after it, so tags and artwork can be written in place
/// (and so tag writers that append blocks don't leave them after the "last" one).
fn with_padding(flac: &[u8]) -> Result<Vec<u8>, String> {
    if flac.len() < 42 || &flac[..4] != b"fLaC" || flac[4] & 0x7f != 0 {
        return Err("FLAC encoder wrote an unexpected header".into());
    }
    const PAD: usize = 8192;
    let mut out = Vec::with_capacity(flac.len() + PAD + 4);
    out.extend_from_slice(&flac[..42]);
    out[4] &= 0x7f; // STREAMINFO is no longer the last block
                    // Fixed-size frames: the minimum block size must equal the maximum (the short last
                    // frame doesn't count). flacenc writes the last frame's size, which makes strict
                    // decoders read the stream as variable-size frames.
    let max_block = [out[10], out[11]];
    out[8..10].copy_from_slice(&max_block);
    out.push(0x80 | 1); // PADDING, last
    out.extend_from_slice(&(PAD as u32).to_be_bytes()[1..]);
    out.resize(out.len() + PAD, 0);
    out.extend_from_slice(&flac[42..]);
    Ok(out)
}

fn encode_wav(src: Src, bits: u32, dither: bool, out: &Path) -> Result<(), String> {
    use std::io::{Seek, SeekFrom, Write};
    let mut feed = Feed::new(src, |r| Some(lossless_factor(r)))?;
    let ch = feed.channels as u16;
    let bytes = (bits / 8) as u16;
    let mut f = std::io::BufWriter::new(std::fs::File::create(out).map_err(|e| e.to_string())?);
    let io = |e: std::io::Error| e.to_string();
    let rate = feed.rate;
    let write_header =
        |f: &mut std::io::BufWriter<std::fs::File>, data: u32| -> std::io::Result<()> {
            f.write_all(b"RIFF")?;
            f.write_all(&(36 + data).to_le_bytes())?;
            f.write_all(b"WAVEfmt ")?;
            f.write_all(&16u32.to_le_bytes())?;
            f.write_all(&1u16.to_le_bytes())?;
            f.write_all(&ch.to_le_bytes())?;
            f.write_all(&rate.to_le_bytes())?;
            f.write_all(&(rate * ch as u32 * bytes as u32).to_le_bytes())?;
            f.write_all(&(ch * bytes).to_le_bytes())?;
            f.write_all(&(bits as u16).to_le_bytes())?;
            f.write_all(b"data")?;
            f.write_all(&data.to_le_bytes())
        };
    write_header(&mut f, 0).map_err(io)?;
    let mut rng = 0x9e37_79b9u32;
    let mut data: u64 = 0;
    loop {
        let block = feed.next();
        if block.is_empty() {
            break;
        }
        for s in block {
            let v = quantize(s, bits, dither, &mut rng);
            f.write_all(&v.to_le_bytes()[..bytes as usize])
                .map_err(io)?;
            data += bytes as u64;
        }
    }
    if data > u32::MAX as u64 - 36 {
        return Err("the file would be bigger than WAV allows (4 GB)".into());
    }
    f.seek(SeekFrom::Start(0)).map_err(io)?;
    write_header(&mut f, data as u32).map_err(io)?;
    f.flush().map_err(io)
}

/// Opus in Ogg, 160 kbps VBR, 48 kHz (the only rate Opus runs at), stereo at most.
fn encode_opus(src: Src, out: &Path) -> Result<(), String> {
    use ogg::writing::{PacketWriteEndInfo, PacketWriter};
    let src: Src = if src.channels() > 2 {
        Box::new(crate::fx::Downmix::new(src))
    } else {
        src
    };
    let src: Src = if src.sample_rate() != 48_000 {
        Box::new(crate::fx::Resample::new(src, 48_000)?)
    } else {
        src
    };
    let mut feed = Feed::new(src, |_| Some(1))?;
    let ch = feed.channels;
    let e = |e: opus::Error| format!("Opus encoder: {e}");
    let mut enc = opus::Encoder::new(
        48_000,
        if ch == 1 { opus::Channels::Mono } else { opus::Channels::Stereo },
        opus::Application::Audio,
    )
    .map_err(e)?;
    enc.set_bitrate(opus::Bitrate::Bits(if ch == 1 { 96_000 } else { 160_000 }))
        .map_err(e)?;
    enc.set_vbr(true).map_err(e)?;
    let pre_skip = enc.get_lookahead().map_err(e)?.max(0) as u64;

    let file = std::io::BufWriter::new(std::fs::File::create(out).map_err(|e| e.to_string())?);
    let mut w = PacketWriter::new(file);
    let serial = 0x5946_4f52; // "YFOR"
    let io = |e: std::io::Error| e.to_string();
    let mut head = b"OpusHead".to_vec();
    head.push(1);
    head.push(ch as u8);
    head.extend_from_slice(&(pre_skip as u16).to_le_bytes());
    head.extend_from_slice(&48_000u32.to_le_bytes());
    head.extend_from_slice(&0i16.to_le_bytes());
    head.push(0);
    w.write_packet(head, serial, PacketWriteEndInfo::EndPage, 0).map_err(io)?;
    let vendor = b"Yorify";
    let mut tags = b"OpusTags".to_vec();
    tags.extend_from_slice(&(vendor.len() as u32).to_le_bytes());
    tags.extend_from_slice(vendor);
    tags.extend_from_slice(&0u32.to_le_bytes());
    w.write_packet(tags, serial, PacketWriteEndInfo::EndPage, 0).map_err(io)?;

    const FRAME: usize = 960; // 20 ms
    let mut pending: Vec<f32> = Vec::new();
    let mut total: u64 = 0; // real samples per channel
    let mut packets: Vec<(Vec<u8>, u64)> = Vec::new();
    let mut buf = vec![0u8; 4000];
    let mut ended = false;
    while !ended {
        let block = feed.next();
        if block.is_empty() {
            ended = true;
        } else {
            total += (block.len() / ch) as u64;
            pending.extend_from_slice(&block);
        }
        while pending.len() >= FRAME * ch || (ended && !pending.is_empty()) {
            let take = (FRAME * ch).min(pending.len());
            let mut frame: Vec<f32> = pending.drain(..take).collect();
            frame.resize(FRAME * ch, 0.0);
            let n = enc.encode_float(&frame, &mut buf).map_err(e)?;
            let done = packets.len() as u64 + 1;
            packets.push((buf[..n].to_vec(), (pre_skip + done * FRAME as u64).min(pre_skip + total)));
        }
        // Flush the encoder's lookahead with one more silent frame.
        if ended {
            let silence = vec![0.0f32; FRAME * ch];
            let n = enc.encode_float(&silence, &mut buf).map_err(e)?;
            packets.push((buf[..n].to_vec(), pre_skip + total));
        }
        // Write all but the last packet (which must end the stream).
        let keep = if ended { 0 } else { 1 };
        while packets.len() > keep {
            let (p, gp) = packets.remove(0);
            let end = if ended && packets.is_empty() {
                PacketWriteEndInfo::EndStream
            } else {
                PacketWriteEndInfo::NormalPacket
            };
            w.write_packet(p, serial, end, gp).map_err(io)?;
        }
    }
    Ok(())
}

/// Ogg Vorbis at quality 6 (about 192 kbps), at the song's own rate.
fn encode_vorbis(src: Src, out: &Path) -> Result<(), String> {
    use std::num::{NonZeroU32, NonZeroU8};
    use vorbis_rs::{VorbisBitrateManagementStrategy, VorbisEncoderBuilder};
    let mut feed = Feed::new(src, |_| Some(1))?;
    let ch = feed.channels.min(255);
    let file = std::io::BufWriter::new(std::fs::File::create(out).map_err(|e| e.to_string())?);
    let e = |e: vorbis_rs::VorbisError| format!("Vorbis encoder: {e}");
    let mut enc = VorbisEncoderBuilder::new_with_serial(
        NonZeroU32::new(feed.rate).ok_or("no sample rate")?,
        NonZeroU8::new(ch as u8).ok_or("no channels")?,
        file,
        0x5946_4f52,
    )
    .bitrate_management_strategy(VorbisBitrateManagementStrategy::QualityVbr {
        target_quality: 0.6,
    })
    .build()
    .map_err(e)?;
    loop {
        let block = feed.next();
        if block.is_empty() {
            break;
        }
        let frames = block.len() / ch;
        let planar: Vec<Vec<f32>> = (0..ch)
            .map(|c| (0..frames).map(|i| block[i * ch + c]).collect())
            .collect();
        enc.encode_audio_block(&planar).map_err(e)?;
    }
    enc.finish().map_err(e)?;
    Ok(())
}

/// Splits a command line into words, keeping "quoted parts" together.
fn split_command(s: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut any = false;
    for c in s.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => cur.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                any = true;
            }
            (None, c) if c.is_whitespace() => {
                if !cur.is_empty() || any {
                    out.push(std::mem::take(&mut cur));
                }
                any = false;
            }
            (None, c) => cur.push(c),
        }
    }
    if !cur.is_empty() || any {
        out.push(cur);
    }
    out
}

/// Writes a WAV and hands it to the listener's own encoder.
fn encode_external(src: Src, bits: u32, dither: bool, out: &Path, command: &str) -> Result<(), String> {
    let wav = out.with_extension("yorify-tmp.wav");
    encode_wav(src, bits, dither, &wav)?;
    let words: Vec<String> = split_command(command)
        .into_iter()
        .map(|w| {
            w.replace("{in}", &wav.to_string_lossy())
                .replace("{out}", &out.to_string_lossy())
        })
        .collect();
    let result = (|| {
        let (prog, args) = words.split_first().ok_or("no encoder command")?;
        let mut cmd = std::process::Command::new(prog);
        cmd.args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let o = cmd.output().map_err(|e| format!("{prog}: {e}"))?;
        if !o.status.success() {
            let err = String::from_utf8_lossy(&o.stderr);
            let last = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("");
            return Err(format!("{prog} failed ({}): {last}", o.status));
        }
        if !out.is_file() {
            return Err(format!("{prog} didn't write the file"));
        }
        Ok(())
    })();
    let _ = std::fs::remove_file(&wav);
    result
}

// ------------------------------------------------------------ sources

/// Plays several sources one after another, noting where each starts (in frames).
struct Concat {
    parts: std::collections::VecDeque<Src>,
    channels: u16,
    rate: u32,
    frames: u64,
    pos: usize,
    starts: std::sync::Arc<parking_lot::Mutex<Vec<u64>>>,
}

impl Concat {
    fn new(parts: Vec<Src>) -> Result<(Self, std::sync::Arc<parking_lot::Mutex<Vec<u64>>>), String> {
        let first = parts.first().ok_or("no songs")?;
        let (channels, rate) = (first.channels(), first.sample_rate());
        let mut fixed = std::collections::VecDeque::new();
        for p in parts {
            if p.channels() != channels {
                return Err("songs with different channel counts can't be merged".into());
            }
            fixed.push_back(if p.sample_rate() != rate {
                Box::new(crate::fx::Resample::new(p, rate)?) as Src
            } else {
                p
            });
        }
        let starts = std::sync::Arc::new(parking_lot::Mutex::new(vec![0]));
        Ok((
            Concat {
                parts: fixed,
                channels,
                rate,
                frames: 0,
                pos: 0,
                starts: starts.clone(),
            },
            starts,
        ))
    }
}

impl Iterator for Concat {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        loop {
            let s = self.parts.front_mut()?.next();
            match s {
                Some(v) => {
                    self.pos += 1;
                    if self.pos == self.channels as usize {
                        self.pos = 0;
                        self.frames += 1;
                    }
                    return Some(v);
                }
                None => {
                    self.parts.pop_front();
                    if !self.parts.is_empty() {
                        self.starts.lock().push(self.frames);
                    }
                }
            }
        }
    }
}

impl Source for Concat {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        self.channels
    }
    fn sample_rate(&self) -> u32 {
        self.rate
    }
    fn total_duration(&self) -> Option<std::time::Duration> {
        None
    }
}

/// The gain that brings a song (or its album) to the ReplayGain level,
/// lowered if needed so the peak stays below full scale.
fn normalize_gain(db: &Db, id: i64, src: &TrackSource, album: bool) -> f32 {
    let rg = db.replaygain(id);
    let (g, p) = match rg {
        Some((_, tp, ag, ap)) if album && ag.is_some() => (ag, ap.or(tp)),
        Some((tg, tp, _, _)) => (tg, tp),
        None => (None, None),
    };
    let (g, p) = match g {
        Some(g) => (g, p),
        None => match crate::loudness::measure(src, &AtomicBool::new(false)) {
            Some((m, peak)) => match m.loudness_global().ok().and_then(crate::loudness::gain) {
                Some(g) => (g, Some(peak)),
                None => return 1.0,
            },
            None => return 1.0,
        },
    };
    let mut lin = 10f64.powf(g / 20.0);
    if let Some(peak) = p.filter(|p| *p > 0.0) {
        lin = lin.min(0.99 / peak);
    }
    lin as f32
}

fn open(db: &Db, id: i64, normalize: bool, album: bool) -> Result<Src, String> {
    let src = db
        .track_source(id)
        .map_err(|e| e.to_string())?
        .ok_or("song not found")?;
    let dec = src.open()?;
    Ok(if normalize {
        let g = normalize_gain(db, id, &src, album);
        Box::new(dec.amplify(g))
    } else {
        Box::new(dec)
    })
}

fn cue_time(frames: u64, rate: u32) -> String {
    let cd = frames * 75 / rate.max(1) as u64; // CD frames, 1/75 s
    format!("{:02}:{:02}:{:02}", cd / 75 / 60, cd / 75 % 60, cd % 75)
}

fn cue_text(s: &str) -> String {
    s.replace('"', "'")
}

// ------------------------------------------------------------ tags

/// Writes the song's information and artwork into the new file.
fn tag(db: &Db, covers_dir: &Path, id: i64, path: &Path, format: Format, merged: bool) -> Result<(), String> {
    use lofty::config::WriteOptions;
    use lofty::picture::{MimeType, Picture, PictureType};
    use lofty::prelude::*;
    use lofty::tag::{Tag, TagType};
    let t = db
        .tracks_by_ids(&[id])
        .map_err(|e| e.to_string())?
        .pop()
        .ok_or("song not found")?;
    let fields = crate::tags::fields(db, &[id])
        .map_err(|e| e.to_string())?
        .pop()
        .ok_or("song not found")?;
    let kind = match format {
        Format::Flac | Format::Opus | Format::Ogg => TagType::VorbisComments,
        Format::Wav => TagType::RiffInfo,
        Format::External => lofty::probe::Probe::open(path)
            .and_then(|p| Ok(p.guess_file_type()?))
            .ok()
            .and_then(|p| p.file_type())
            .map(|ft| match ft {
                lofty::file::FileType::Mpeg => TagType::Id3v2,
                lofty::file::FileType::Mp4 => TagType::Mp4Ilst,
                lofty::file::FileType::Ape | lofty::file::FileType::WavPack | lofty::file::FileType::Mpc => TagType::Ape,
                lofty::file::FileType::Aiff => TagType::Id3v2,
                lofty::file::FileType::Wav => TagType::RiffInfo,
                _ => TagType::VorbisComments,
            })
            .ok_or("unknown file type")?,
        _ => TagType::Id3v2,
    };
    let mut tag = Tag::new(kind);
    tag.set_title(t.title.clone());
    tag.set_artist(t.artist.clone());
    tag.set_album(t.album.clone());
    if let Some(aa) = fields.album_artist.clone().filter(|s| !s.is_empty()) {
        tag.insert_text(ItemKey::AlbumArtist, aa);
    }
    if let Some(g) = fields.genre.clone().filter(|s| !s.is_empty()) {
        tag.set_genre(g);
    }
    if let Some(y) = t.year {
        tag.set_year(y as u32);
    }
    if let Some(n) = t.track_no {
        tag.set_track(n as u32);
    }
    if let Some(d) = t.disc_no {
        tag.set_disk(d as u32);
    }
    if merged {
        // One file for the whole album: no song title or number.
        tag.remove_key(&ItemKey::TrackTitle);
        tag.set_title(t.album.clone());
        tag.remove_track();
        tag.remove_disk();
    }
    // Artwork: the full picture from the original file, or the library's thumbnail.
    if kind != TagType::RiffInfo {
        let original = (!crate::cue::is_virtual(&t.path))
            .then(|| lofty::read_from_path(&t.path).ok())
            .flatten()
            .and_then(|f| {
                f.primary_tag()
                    .or_else(|| f.first_tag())
                    .and_then(|tg| tg.pictures().first().map(|p| p.data().to_vec()))
            });
        let data = original
            .or_else(|| std::fs::read(crate::scanner::cover_path(covers_dir, t.album_id)).ok());
        if let Some(data) = data {
            let mime = if data.starts_with(b"\x89PNG") {
                MimeType::Png
            } else {
                MimeType::Jpeg
            };
            tag.push_picture(Picture::new_unchecked(
                PictureType::CoverFront,
                Some(mime),
                None,
                data,
            ));
        }
    }
    tag.save_to_path(path, WriteOptions::default())
        .map_err(|e| format!("tags: {e}"))
}

// ------------------------------------------------------------ jobs

/// Where each song goes: `dest` + the name pattern + the format's extension.
pub fn targets(
    db: &Db,
    ids: &[i64],
    dest: &Path,
    pattern: &str,
    format: Format,
    o: &Options,
) -> rusqlite::Result<Vec<(i64, PathBuf)>> {
    // Copies keep each file's own extension.
    let own: std::collections::HashMap<i64, String> = if format == Format::Copy {
        db.tracks_by_ids(ids)?
            .into_iter()
            .filter_map(|t| copy_source(&t.path).map(|p| (t.id, p)))
            .filter_map(|(id, p)| Some((id, p.extension()?.to_string_lossy().to_lowercase())))
            .collect()
    } else {
        Default::default()
    };
    Ok(organize::named(db, ids, pattern)?
        .into_iter()
        .map(|(id, rel)| {
            let mut p = dest.join(rel);
            let name = format!(
                "{}.{}",
                p.file_name().unwrap_or_default().to_string_lossy(),
                own.get(&id).cloned().unwrap_or_else(|| format.ext(o))
            );
            p.set_file_name(name);
            (id, p)
        })
        .collect())
}

/// The file to copy for a song, when it is a whole file of its own (not part
/// of a CUE sheet, a ZIP archive or an SACD image).
fn copy_source(path: &str) -> Option<PathBuf> {
    if crate::cue::is_virtual(path) || crate::container::split(path).is_some() {
        return None;
    }
    let p = PathBuf::from(path);
    p.is_file().then_some(p)
}

/// Copies a song file, and its `.lrc` lyrics if it has them.
fn copy_song(from: &Path, out: &Path) -> Result<(), String> {
    let ext = out.extension().unwrap_or_default().to_string_lossy().to_string();
    let part = out.with_extension(format!("part.{ext}"));
    std::fs::copy(from, &part).map_err(|e| e.to_string())?;
    std::fs::rename(&part, out).map_err(|e| e.to_string())?;
    let lrc = from.with_extension("lrc");
    if lrc.is_file() {
        let _ = std::fs::copy(&lrc, out.with_extension("lrc"));
    }
    Ok(())
}

pub fn convert(
    db: &Db,
    covers_dir: &Path,
    ids: &[i64],
    format: Format,
    dest: &Path,
    pattern: &str,
    o: &Options,
    cancel: &AtomicBool,
    progress: &(dyn Fn(Progress) + Sync),
) -> rusqlite::Result<Done> {
    if o.merge && ids.len() > 1 {
        let format = if format == Format::Copy { Format::Flac } else { format };
        return Ok(merge(db, covers_dir, ids, format, dest, o, progress));
    }
    let jobs = targets(db, ids, dest, pattern, format, o)?;
    let total = jobs.len();
    let done = AtomicUsize::new(0);
    progress(Progress { done: 0, total });
    // A few songs at a time: each FLAC is built in memory before it is written.
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(
            std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(2)
                .clamp(1, 4),
        )
        .build()
        .expect("thread pool");
    let results: Vec<(String, Result<bool, String>)> = pool.install(|| {
        jobs.par_iter()
            .map(|(id, out)| {
                let name = out
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string();
                if cancel.load(Ordering::Relaxed) {
                    return (name, Ok(false));
                }
                let r = (|| -> Result<bool, String> {
                    if out.exists() {
                        return Ok(false);
                    }
                    if let Some(dir) = out.parent() {
                        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
                    }
                    let format = if format == Format::Copy {
                        let path = db.tracks_by_ids(&[*id]).ok().and_then(|mut t| t.pop()).map(|t| t.path);
                        if let Some(from) = path.as_deref().and_then(copy_source) {
                            copy_song(&from, out)?;
                            return Ok(true);
                        }
                        Format::Flac
                    } else {
                        format
                    };
                    let src = open(db, *id, o.normalize, false)?;
                    let (bits, dither) = depth(db, *id);
                    let ext = format.ext(o);
                    // External encoders pick the format from the name: keep the extension last.
                    let part = out.with_extension(format!("part.{ext}"));
                    let written =
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            encode(src, format, bits, dither, &part, o)
                        }))
                        .unwrap_or_else(|_| Err("the encoder stopped unexpectedly".into()));
                    if let Err(e) = written {
                        let _ = std::fs::remove_file(&part);
                        return Err(e);
                    }
                    std::fs::rename(&part, out).map_err(|e| e.to_string())?;
                    // Tags are written last, on the finished file; a failure there keeps the audio.
                    if let Err(e) = tag(db, covers_dir, *id, out, format, false) {
                        log::warn!("{}: {e}", out.display());
                    }
                    Ok(true)
                })();
                let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                progress(Progress { done: n, total });
                (name, r)
            })
            .collect()
    });
    let mut d = Done {
        folder: dest.to_string_lossy().to_string(),
        ..Default::default()
    };
    for (name, r) in results {
        match r {
            Ok(true) => d.converted += 1,
            Ok(false) => d.skipped += 1,
            Err(e) => d.failed.push((name, e)),
        }
    }
    Ok(d)
}

fn encode(src: Src, format: Format, bits: u32, dither: bool, out: &Path, o: &Options) -> Result<(), String> {
    match format {
        f if f.is_mp3() => encode_mp3(src, f, out),
        Format::Flac => encode_flac(src, bits, dither, out),
        Format::Opus => encode_opus(src, out),
        Format::Ogg => encode_vorbis(src, out),
        Format::External => encode_external(src, bits, dither, out, &o.command),
        _ => encode_wav(src, bits, dither, out),
    }
}

/// Bit depth for a song: DSD and lossy sources become 24 bit, others keep theirs.
fn depth(db: &Db, id: i64) -> (u32, bool) {
    let info = db.tracks_by_ids(&[id]).ok().and_then(|mut t| t.pop());
    let codec = info.as_ref().and_then(|t| t.codec.clone());
    let lossy = codec
        .as_deref()
        .map(|c| matches!(c, "MP3" | "AAC" | "OGG" | "Opus"))
        .unwrap_or(false);
    if codec.as_deref() == Some("DSD") {
        (24, false)
    } else {
        lossless_bits(info.as_ref().and_then(|t| t.bit_depth), lossy)
    }
}

/// All songs into one file named after the album, with a CUE sheet beside it.
fn merge(
    db: &Db,
    covers_dir: &Path,
    ids: &[i64],
    format: Format,
    dest: &Path,
    o: &Options,
    progress: &(dyn Fn(Progress) + Sync),
) -> Done {
    let mut d = Done {
        folder: dest.to_string_lossy().to_string(),
        ..Default::default()
    };
    progress(Progress { done: 0, total: 1 });
    let r = (|| -> Result<bool, String> {
        let tracks = db.tracks_by_ids(ids).map_err(|e| e.to_string())?;
        let first = tracks.first().ok_or("no songs")?;
        let base = organize::named(db, &[first.id], "{albumartist} - {album}")
            .map_err(|e| e.to_string())?
            .pop()
            .map(|(_, p)| p)
            .unwrap_or_else(|| PathBuf::from("Merged"));
        let ext = format.ext(o);
        let out = dest.join(format!("{}.{ext}", base.to_string_lossy()));
        if out.exists() {
            return Ok(false);
        }
        std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
        // The order the songs were chosen in (tracks_by_ids may sort).
        let ordered: Vec<_> = ids
            .iter()
            .filter_map(|id| tracks.iter().find(|t| t.id == *id))
            .collect();
        let mut sources = vec![];
        let mut bits = (16, false);
        for t in &ordered {
            sources.push(open(db, t.id, o.normalize, true)?);
            let b = depth(db, t.id);
            if b.0 > bits.0 {
                bits = b;
            }
        }
        let (concat, starts) = Concat::new(sources)?;
        let rate = concat.sample_rate();
        let part = out.with_extension(format!("part.{ext}"));
        let written = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            encode(Box::new(concat), format, bits.0, bits.1, &part, o)
        }))
        .unwrap_or_else(|_| Err("the encoder stopped unexpectedly".into()));
        if let Err(e) = written {
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
        std::fs::rename(&part, &out).map_err(|e| e.to_string())?;
        // Opus always plays at 48 kHz: its CUE times count 48 kHz frames.
        let cue_rate = if format == Format::Opus { 48_000 } else { rate };
        let scale = cue_rate as f64 / rate as f64;
        let starts = starts.lock().clone();
        let album_artist = crate::tags::fields(db, &[first.id])
            .ok()
            .and_then(|mut f| f.pop())
            .and_then(|f| f.album_artist)
            .unwrap_or_else(|| first.artist.clone());
        let mut cue = format!(
            "PERFORMER \"{}\"\nTITLE \"{}\"\n",
            cue_text(&album_artist),
            cue_text(&first.album)
        );
        if let Some(y) = first.year {
            cue = format!("REM DATE {y}\n{cue}");
        }
        cue.push_str(&format!(
            "FILE \"{}\" {}\n",
            cue_text(&out.file_name().unwrap_or_default().to_string_lossy()),
            if matches!(format, Format::Wav) { "WAVE" } else if format.is_mp3() { "MP3" } else { "WAVE" }
        ));
        for (i, t) in ordered.iter().enumerate() {
            let at = starts.get(i).copied().unwrap_or(0);
            cue.push_str(&format!(
                "  TRACK {:02} AUDIO\n    TITLE \"{}\"\n    PERFORMER \"{}\"\n    INDEX 01 {}\n",
                i + 1,
                cue_text(&t.title),
                cue_text(&t.artist),
                cue_time((at as f64 * scale) as u64, cue_rate)
            ));
        }
        std::fs::write(out.with_extension("cue"), cue).map_err(|e| e.to_string())?;
        if let Err(e) = tag(db, covers_dir, first.id, &out, format, true) {
            log::warn!("{}: {e}", out.display());
        }
        Ok(true)
    })();
    match r {
        Ok(true) => d.converted = 1,
        Ok(false) => d.skipped = 1,
        Err(e) => d.failed.push(("merge".into(), e)),
    }
    progress(Progress { done: 1, total: 1 });
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimator_keeps_the_band_and_removes_aliases() {
        // 96 kHz → 48 kHz: 1 kHz passes, 30 kHz (above the new Nyquist) is removed.
        let rate = 96_000.0;
        let tone = |hz: f64| -> Vec<f32> {
            (0..96_000)
                .map(|i| (2.0 * std::f64::consts::PI * hz * i as f64 / rate).sin() as f32 * 0.5)
                .collect()
        };
        let rms = |v: &[f32]| {
            (v[2000..].iter().map(|s| s * s).sum::<f32>() / (v.len() - 2000) as f32).sqrt()
        };
        for (hz, want) in [(1000.0, 0.5 / 2f32.sqrt()), (30_000.0, 0.0)] {
            let mut d = Decimator::new(2, 1);
            let mut out = vec![];
            d.process(&tone(hz), &mut out);
            assert_eq!(out.len(), 48_000);
            assert!(
                (rms(&out) - want).abs() < 0.005,
                "{hz} Hz: rms {}",
                rms(&out)
            );
        }
    }

    #[test]
    fn splits_commands_and_cue_times() {
        assert_eq!(
            split_command(r#"ffmpeg -i {in} -c:a "aac at" '' {out}"#),
            ["ffmpeg", "-i", "{in}", "-c:a", "aac at", "", "{out}"]
        );
        assert_eq!(cue_time(44_100 * 61 + 44_100 / 2, 44_100), "01:01:37");
    }

    #[test]
    fn mp3_rates() {
        assert_eq!(mp3_factor(44_100), Some(1));
        assert_eq!(mp3_factor(96_000), Some(2));
        assert_eq!(mp3_factor(176_400), Some(4));
        assert_eq!(mp3_factor(352_800), Some(8));
        assert_eq!(lossless_factor(352_800), 4);
        assert_eq!(lossless_factor(96_000), 1);
    }

    #[test]
    fn dither_stays_in_range() {
        let mut rng = 1;
        assert_eq!(quantize(1.0, 24, false, &mut rng), 8_388_607);
        assert_eq!(quantize(-1.0, 24, false, &mut rng), -8_388_608);
        // The decoder's scaling, undone exactly: 16 bit stays 16 bit.
        for i in [-32768i32, -1, 0, 1, 12345, 32767] {
            assert_eq!(quantize(i as f32 / 32768.0, 16, false, &mut rng), i);
        }
        let v = quantize(0.0, 16, true, &mut rng);
        assert!(v.abs() <= 1);
    }
}
