//! Converts songs to MP3 (LAME), FLAC or WAV, for a phone or another player.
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
//! AAC isn't offered: the encoders that sound good aren't licensed for a GPL app.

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
}

impl Format {
    fn ext(self) -> &'static str {
        match self {
            Format::Flac => "flac",
            Format::Wav => "wav",
            _ => "mp3",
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

/// Pulls interleaved samples from the decoder in blocks, resampled if needed.
struct Feed {
    dec: crate::decoder::AudioFile,
    channels: usize,
    rate: u32,
    dec8: Option<Decimator>,
    block: Vec<f32>,
}

impl Feed {
    fn new(src: &TrackSource, factor_for: impl Fn(u32) -> Option<usize>) -> Result<Self, String> {
        let dec = src.open()?;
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

fn encode_mp3(src: &TrackSource, format: Format, out: &Path) -> Result<(), String> {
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

fn encode_flac(src: &TrackSource, bits: u32, dither: bool, out: &Path) -> Result<(), String> {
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

fn encode_wav(src: &TrackSource, bits: u32, dither: bool, out: &Path) -> Result<(), String> {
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

// ------------------------------------------------------------ tags

/// Writes the song's information and artwork into the new file.
fn tag(db: &Db, covers_dir: &Path, id: i64, path: &Path, format: Format) -> Result<(), String> {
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
    let mut tag = Tag::new(match format {
        Format::Flac => TagType::VorbisComments,
        Format::Wav => TagType::RiffInfo,
        _ => TagType::Id3v2,
    });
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
    // Artwork: the full picture from the original file, or the library's thumbnail.
    if format != Format::Wav {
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
) -> rusqlite::Result<Vec<(i64, PathBuf)>> {
    Ok(organize::named(db, ids, pattern)?
        .into_iter()
        .map(|(id, rel)| {
            let mut p = dest.join(rel);
            let name = format!(
                "{}.{}",
                p.file_name().unwrap_or_default().to_string_lossy(),
                format.ext()
            );
            p.set_file_name(name);
            (id, p)
        })
        .collect())
}

pub fn convert(
    db: &Db,
    covers_dir: &Path,
    ids: &[i64],
    format: Format,
    dest: &Path,
    pattern: &str,
    cancel: &AtomicBool,
    progress: &(dyn Fn(Progress) + Sync),
) -> rusqlite::Result<Done> {
    let jobs = targets(db, ids, dest, pattern, format)?;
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
                    let src = db
                        .track_source(*id)
                        .map_err(|e| e.to_string())?
                        .ok_or("song not found")?;
                    let info = db.tracks_by_ids(&[*id]).ok().and_then(|mut t| t.pop());
                    let lossy = info
                        .as_ref()
                        .and_then(|t| t.codec.as_deref())
                        .map(|c| matches!(c, "MP3" | "AAC" | "OGG" | "Opus"))
                        .unwrap_or(false);
                    let dsd = info.as_ref().and_then(|t| t.codec.as_deref()) == Some("DSD");
                    let (bits, dither) = if dsd {
                        (24, false)
                    } else {
                        lossless_bits(info.as_ref().and_then(|t| t.bit_depth), lossy)
                    };
                    if let Some(dir) = out.parent() {
                        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
                    }
                    let part = out.with_extension(format!("{}.part", format.ext()));
                    let written =
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match format {
                            f if f.is_mp3() => encode_mp3(&src, f, &part),
                            Format::Flac => encode_flac(&src, bits, dither, &part),
                            _ => encode_wav(&src, bits, dither, &part),
                        }))
                        .unwrap_or_else(|_| Err("the encoder stopped unexpectedly".into()));
                    if let Err(e) = written {
                        let _ = std::fs::remove_file(&part);
                        return Err(e);
                    }
                    std::fs::rename(&part, out).map_err(|e| e.to_string())?;
                    // Tags are written last, on the finished file; a failure there keeps the audio.
                    if let Err(e) = tag(db, covers_dir, *id, out, format) {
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
