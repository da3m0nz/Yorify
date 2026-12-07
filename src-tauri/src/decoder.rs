//! Audio file decoding, exposed as a rodio `Source` of interleaved `f32`.
//!
//! Backends:
//! * symphonia 0.6: FLAC, ALAC, AAC/M4A, MP3, WAV, AIFF, CAF, OGG Vorbis, plus
//!   WavPack (`symphonia-codec-wavpack`) and Opus (`symphonia-opus`).
//! * APE (Monkey's Audio): `ape-decoder`.
//! * DSD: DSF read here (so it can seek by block), DFF through `dsd-file`;
//!   both converted to PCM by `dsd-pcm` (linear-phase FIR, ≥120 dB stopband).
//!
//! Every backend skips corrupt data instead of stopping the track, seeks
//! sample-accurately, and never panics the audio thread.

use rodio::source::SeekError;
use rodio::Source;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

/// One decoding backend. `read` appends one chunk of interleaved samples.
trait Pcm: Send {
    fn channels(&self) -> u16;
    fn rate(&self) -> u32;
    fn total_frames(&self) -> Option<u64>;
    /// Appends samples to `out`; returns false at the end of the stream.
    fn read(&mut self, out: &mut Vec<f32>) -> bool;
    /// Moves near `frame`; returns how many frames must still be skipped.
    fn seek(&mut self, frame: u64) -> Result<u64, String>;
    /// Damaged packets or frames skipped so far.
    fn errors(&self) -> usize {
        0
    }
}

pub struct AudioFile {
    pcm: Box<dyn Pcm>,
    buf: Vec<f32>,
    pos: usize,
    /// Samples to drop after a seek that landed early.
    skip: usize,
    /// A CUE track plays a range of the file: first frame, and frames after it.
    start: u64,
    len: Option<u64>,
    /// Samples left in the range.
    left: Option<u64>,
}

fn ext(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

impl AudioFile {
    pub fn open(path: &Path) -> Result<Self, String> {
        let name = path.to_string_lossy();
        if let Some((device, n)) = crate::cd::split(&name) {
            return Self::from_pcm(Box::new(CdTrack(crate::cd::CdPcm::open(device, n)?)));
        }
        if let Some((file, inner)) = crate::container::split(&name) {
            return match inner {
                crate::container::Inner::Zip(entry) => Self::open(&crate::container::unpack(file, entry)?),
                crate::container::Inner::Sacd(area, n) => match SacdPcm::open(file, area, n) {
                    Ok(p) => Self::from_pcm(Box::new(p)),
                    // DST-compressed: through ffmpeg.
                    Err(e) if e.contains("DST") => Self::open(&crate::container::sacd_dst(file, area, n)?),
                    Err(e) => Err(e),
                },
            };
        }
        let pcm: Box<dyn Pcm> = match ext(path).as_str() {
            "ape" => Box::new(ApePcm::open(path)?),
            "dsf" => Box::new(DsfPcm::open(path)?),
            "dff" => Box::new(DffPcm::open(path)?),
            _ if crate::ffmpeg::handles(path) => Box::new(crate::ffmpeg::Stream::open(path)?),
            _ => Box::new(SymPcm::open(path)?),
        };
        Self::from_pcm(pcm)
    }

    fn from_pcm(pcm: Box<dyn Pcm>) -> Result<Self, String> {
        let mut f = AudioFile {
            pcm,
            buf: Vec::with_capacity(16384),
            pos: 0,
            skip: 0,
            start: 0,
            len: None,
            left: None,
        };
        if !f.refill() {
            return Err("file contains no decodable audio".into());
        }
        Ok(f)
    }

    /// Opens a range of a file, given in CUE frames (1/75 s); `end` 0 means the end of the file.
    pub fn open_range(path: &Path, start: u64, end: u64) -> Result<Self, String> {
        Self::open(path)?.with_range(start, end)
    }

    fn with_range(mut self, start: u64, end: u64) -> Result<Self, String> {
        let f = &mut self;
        let rate = f.pcm.rate() as u64;
        let first = start * rate / crate::cue::FRAMES_PER_SEC;
        let last = if end > 0 {
            end * rate / crate::cue::FRAMES_PER_SEC
        } else {
            f.pcm.total_frames().unwrap_or(u64::MAX)
        };
        f.start = first;
        f.len = Some(last.saturating_sub(first));
        f.seek_frame(0).map_err(|e| e.to_string())?;
        Ok(self)
    }

    /// Opens a song: a whole file, or a range for a CUE track.
    /// Opens an HDCD song through ffmpeg's HDCD decoder.
    pub fn open_hdcd(path: &Path, range: Option<(u64, u64)>) -> Result<Self, String> {
        let f = Self::from_pcm(Box::new(crate::ffmpeg::Stream::open_hdcd(path)?))?;
        match range {
            Some((start, end)) => f.with_range(start, end),
            None => Ok(f),
        }
    }

    pub fn open_track(path: &Path, range: Option<(u64, u64)>) -> Result<Self, String> {
        match range {
            Some((start, end)) => Self::open_range(path, start, end),
            None => Self::open(path),
        }
    }

    /// Damaged packets or frames skipped so far.
    pub fn errors(&self) -> usize {
        self.pcm.errors()
    }

    /// The song's length in frames, when the file says.
    pub fn expected_frames(&self) -> Option<u64> {
        self.len.or_else(|| self.pcm.total_frames())
    }

    /// Seeks to a frame counted from the start of the song.
    fn seek_frame(&mut self, mut frame: u64) -> Result<(), String> {
        if let Some(len) = self.len {
            frame = frame.min(len.saturating_sub(1));
        }
        let mut at = self.start + frame;
        if let Some(total) = self.pcm.total_frames() {
            at = at.min(total.saturating_sub(1));
        }
        let early = self.pcm.seek(at)?;
        let ch = self.pcm.channels() as u64;
        self.skip = (early * ch) as usize;
        self.left = self.len.map(|len| len.saturating_sub(frame) * ch);
        self.buf.clear();
        self.pos = 0;
        Ok(())
    }

    fn refill(&mut self) -> bool {
        loop {
            self.buf.clear();
            self.pos = 0;
            if !self.pcm.read(&mut self.buf) {
                return false;
            }
            if self.skip > 0 {
                let n = self.skip.min(self.buf.len());
                self.pos = n;
                self.skip -= n;
            }
            if self.pos < self.buf.len() {
                return true;
            }
        }
    }
}

impl Iterator for AudioFile {
    type Item = f32;

    #[inline]
    fn next(&mut self) -> Option<f32> {
        if let Some(left) = self.left.as_mut() {
            if *left == 0 {
                return None;
            }
            *left -= 1;
        }
        if self.pos >= self.buf.len() && !self.refill() {
            return None;
        }
        let s = self.buf[self.pos];
        self.pos += 1;
        Some(s)
    }
}

impl Source for AudioFile {
    fn current_frame_len(&self) -> Option<usize> {
        // The format can only change between chunks.
        let n = (self.buf.len() - self.pos).max(1);
        Some(match self.left {
            Some(left) => n.min(left.max(1) as usize),
            None => n,
        })
    }

    fn channels(&self) -> u16 {
        self.pcm.channels()
    }

    fn sample_rate(&self) -> u32 {
        self.pcm.rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.len
            .or_else(|| self.pcm.total_frames())
            .map(|n| Duration::from_secs_f64(n as f64 / self.pcm.rate().max(1) as f64))
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        let frame = (pos.as_secs_f64() * self.pcm.rate() as f64) as u64;
        self.seek_frame(frame)
            .map_err(|e| SeekError::Other(Box::new(std::io::Error::other(e))))
    }
}

// ---------------------------------------------------------------- symphonia

use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::common::Tier;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::{Hint, Probe};
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Time, TimeBase, Timestamp};

fn codecs() -> &'static CodecRegistry {
    static R: OnceLock<CodecRegistry> = OnceLock::new();
    R.get_or_init(|| {
        let mut r = CodecRegistry::new();
        symphonia::default::register_enabled_codecs(&mut r);
        r.register_audio_decoder::<symphonia_codec_wavpack::WavPackDecoder>();
        // Fallback tier: a future first-party Symphonia Opus decoder takes over automatically.
        r.register_audio_decoder_at_tier::<symphonia_opus::OpusDecoder>(Tier::Fallback);
        r
    })
}

pub(crate) fn probe() -> &'static Probe {
    static P: OnceLock<Probe> = OnceLock::new();
    P.get_or_init(|| {
        let mut p = Probe::default();
        symphonia::default::register_enabled_formats(&mut p);
        p.register_format::<symphonia_codec_wavpack::WavPackReader<'_>>();
        p
    })
}

struct SymPcm {
    path: std::path::PathBuf,
    /// Set once the reader reports the end of the stream.
    ended: bool,
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    time_base: Option<TimeBase>,
    channels: u16,
    rate: u32,
    total: Option<u64>,
    errors: usize,
}

impl SymPcm {
    fn open(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| e.to_string())?;
        let mss = MediaSourceStream::new(
            Box::new(file),
            MediaSourceStreamOptions {
                buffer_len: 256 * 1024,
            },
        );
        let mut hint = Hint::new();
        hint.with_extension(&ext(path));
        let format = probe()
            .probe(
                &hint,
                mss,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(|e| format!("unsupported format: {e}"))?;
        let track = format
            .default_track(TrackType::Audio)
            .ok_or("no audio track")?;
        let params = track
            .codec_params
            .as_ref()
            .and_then(|p| p.audio())
            .ok_or("no audio track")?
            .clone();
        let decoder = codecs()
            .make_audio_decoder(&params, &AudioDecoderOptions::default().gapless(true))
            .map_err(|e| format!("unsupported codec: {e}"))?;
        let rate = params.sample_rate.unwrap_or(44_100);
        let total = track.num_frames.or_else(|| {
            let d = track.duration?;
            let t = track.time_base?.calc_time(Timestamp::new(d.get() as i64))?;
            Some((t.as_secs_f64() * rate as f64) as u64)
        });
        Ok(SymPcm {
            path: path.to_path_buf(),
            ended: false,
            track_id: track.id,
            time_base: track.time_base,
            channels: params
                .channels
                .as_ref()
                .map(|c| c.count() as u16)
                .unwrap_or(2),
            rate,
            total,
            format,
            decoder,
            errors: 0,
        })
    }
}

impl Pcm for SymPcm {
    fn errors(&self) -> usize {
        self.errors
    }
    fn channels(&self) -> u16 {
        self.channels
    }
    fn rate(&self) -> u32 {
        self.rate
    }
    fn total_frames(&self) -> Option<u64> {
        self.total
    }

    fn read(&mut self, out: &mut Vec<f32>) -> bool {
        for _ in 0..10_000 {
            let packet = match self.format.next_packet() {
                Ok(Some(p)) => p,
                Ok(None) => {
                    self.ended = true;
                    return false;
                }
                Err(SymError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(SymError::IoError(_)) => return false,
                Err(_) => {
                    // Damaged container data: try the next packet.
                    self.errors += 1;
                    continue;
                }
            };
            if packet.track_id != self.track_id {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(buf) => {
                    let n = buf.samples_interleaved();
                    if n == 0 {
                        continue;
                    }
                    let spec = buf.spec();
                    self.channels = spec.channels().count() as u16;
                    self.rate = spec.rate();
                    let start = out.len();
                    out.resize(start + n, 0.0);
                    buf.copy_to_slice_interleaved(&mut out[start..]);
                    return true;
                }
                // A corrupt packet: skip it and keep playing.
                Err(SymError::DecodeError(_)) | Err(SymError::IoError(_)) => {
                    self.errors += 1;
                    continue;
                }
                Err(_) => return false,
            }
        }
        false
    }

    fn seek(&mut self, frame: u64) -> Result<u64, String> {
        // Some readers (MP4 in symphonia 0.6) produce no packets after a seek once they
        // reached the end of the file, so start from a freshly opened file.
        if self.ended {
            *self = SymPcm::open(&self.path)?;
        }
        let secs = frame as f64 / self.rate.max(1) as f64;
        let time = Time::try_from_secs_f64(secs).ok_or("bad seek position")?;
        let seeked = self
            .format
            .seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time,
                    track_id: Some(self.track_id),
                },
            )
            .map_err(|e| e.to_string())?;
        self.decoder.reset();
        // The demuxer lands on a packet boundary at or before the target.
        let early_ts = seeked
            .required_ts
            .get()
            .saturating_sub(seeked.actual_ts.get())
            .max(0);
        let early = match self
            .time_base
            .and_then(|tb| tb.calc_time(Timestamp::new(early_ts)))
        {
            Some(t) => (t.as_secs_f64() * self.rate as f64).round() as u64,
            None => early_ts as u64,
        };
        Ok(early)
    }
}

// ---------------------------------------------------------------- APE

struct ApePcm {
    dec: ape_decoder::ApeDecoder<BufReader<File>>,
    next_frame: u32,
    channels: u16,
    rate: u32,
    bits: u16,
    float: bool,
    signed8: bool,
    total: u64,
    errors: usize,
}

impl ApePcm {
    fn open(path: &Path) -> Result<Self, String> {
        let f = File::open(path).map_err(|e| e.to_string())?;
        let dec = ape_decoder::ApeDecoder::new(BufReader::with_capacity(256 * 1024, f))
            .map_err(|e| e.to_string())?;
        let i = dec.info().clone();
        if i.is_big_endian {
            return Err("big-endian APE files are not supported".into());
        }
        Ok(ApePcm {
            channels: i.channels,
            rate: i.sample_rate,
            bits: i.bits_per_sample,
            float: i.is_floating_point,
            signed8: i.is_signed_8bit,
            total: i.total_samples,
            next_frame: 0,
            dec,
            errors: 0,
        })
    }
}

impl Pcm for ApePcm {
    fn errors(&self) -> usize {
        self.errors
    }
    fn channels(&self) -> u16 {
        self.channels
    }
    fn rate(&self) -> u32 {
        self.rate
    }
    fn total_frames(&self) -> Option<u64> {
        Some(self.total)
    }

    fn read(&mut self, out: &mut Vec<f32>) -> bool {
        while self.next_frame < self.dec.total_frames() {
            let idx = self.next_frame;
            self.next_frame += 1;
            let Ok(bytes) = self.dec.decode_frame(idx) else {
                // Skip a damaged frame.
                self.errors += 1;
                continue;
            };
            match (self.bits, self.float) {
                (8, _) => out.extend(bytes.iter().map(|&b| {
                    if self.signed8 {
                        b as i8 as f32 / 128.0
                    } else {
                        (b as f32 - 128.0) / 128.0
                    }
                })),
                (16, _) => out.extend(
                    bytes
                        .chunks_exact(2)
                        .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0),
                ),
                (24, _) => out.extend(bytes.chunks_exact(3).map(|c| {
                    (i32::from_le_bytes([0, c[0], c[1], c[2]]) >> 8) as f32 / 8_388_608.0
                })),
                (32, true) => out.extend(
                    bytes
                        .chunks_exact(4)
                        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])),
                ),
                (32, false) => out.extend(bytes.chunks_exact(4).map(|c| {
                    i32::from_le_bytes([c[0], c[1], c[2], c[3]]) as f32 / 2_147_483_648.0
                })),
                _ => return false,
            }
            return true;
        }
        false
    }

    fn seek(&mut self, frame: u64) -> Result<u64, String> {
        let r = self.dec.seek(frame).map_err(|e| e.to_string())?;
        self.next_frame = r.frame_index;
        Ok(r.skip_samples as u64)
    }
}

// ---------------------------------------------------------------- DSD

/// DSD rate → PCM via a decimator. 1 bit = +1.0 / 0 = -1.0, so 0 dB SACD is -6 dBFS;
/// that gain is restored here so DSD plays as loud as the same album on CD.
const DSD_GAIN: f32 = 2.0;

struct DsfPcm {
    file: BufReader<File>,
    dec: dsd_pcm::Decimator,
    channels: usize,
    block: usize,
    data_bytes_per_channel: u64,
    /// Index of the next block group (one block per channel) to read.
    next_block: u64,
    blocks: Vec<Vec<u8>>,
    tmp: Vec<f64>,
    finished: bool,
}

const DSF_DATA_OFFSET: u64 = 92;

impl DsfPcm {
    fn open(path: &Path) -> Result<Self, String> {
        let mut file =
            BufReader::with_capacity(256 * 1024, File::open(path).map_err(|e| e.to_string())?);
        let h = dsd_file::dsf::read_header(&mut file).map_err(|e| e.to_string())?;
        let order = if h.bits_per_sample == 1 {
            dsd_pcm::BitOrder::LsbFirst
        } else {
            dsd_pcm::BitOrder::MsbFirst
        };
        let dec = dsd_pcm::Decimator::new(h.sample_rate, h.channels as usize)
            .map_err(|e| format!("{e:?}"))?
            .with_bit_order(order);
        Ok(DsfPcm {
            file,
            channels: h.channels as usize,
            block: h.block_size as usize,
            data_bytes_per_channel: h.payload_bytes_per_channel(),
            next_block: 0,
            blocks: vec![vec![0; h.block_size as usize]; h.channels as usize],
            tmp: Vec::new(),
            finished: false,
            dec,
        })
    }
}

impl Pcm for DsfPcm {
    fn channels(&self) -> u16 {
        self.channels as u16
    }
    fn rate(&self) -> u32 {
        self.dec.output_rate()
    }
    fn total_frames(&self) -> Option<u64> {
        Some(self.dec.output_frames(self.data_bytes_per_channel * 8))
    }

    fn read(&mut self, out: &mut Vec<f32>) -> bool {
        if self.finished {
            return false;
        }
        let consumed = self.next_block * self.block as u64;
        if consumed >= self.data_bytes_per_channel {
            self.finished = true;
            self.tmp.clear();
            self.dec.finish(&mut self.tmp);
            out.extend(self.tmp.iter().map(|&s| s as f32 * DSD_GAIN));
            return !self.tmp.is_empty();
        }
        // DSF stores one block per channel in turn; the last group may be partly padding.
        let useful = (self.data_bytes_per_channel - consumed).min(self.block as u64) as usize;
        for ch in 0..self.channels {
            if self.file.read_exact(&mut self.blocks[ch]).is_err() {
                self.finished = true;
                return false;
            }
        }
        self.next_block += 1;
        let planar: Vec<&[u8]> = self.blocks.iter().map(|b| &b[..useful]).collect();
        self.tmp.clear();
        if self.dec.process_planar(&planar, &mut self.tmp).is_err() {
            return false;
        }
        out.extend(self.tmp.iter().map(|&s| s as f32 * DSD_GAIN));
        true
    }

    fn seek(&mut self, frame: u64) -> Result<u64, String> {
        // Output frame k corresponds to DSD bit k × factor; blocks hold block × 8 bits.
        let bit = frame * self.dec.factor() as u64;
        let block = bit / (self.block as u64 * 8);
        let offset = DSF_DATA_OFFSET + block * self.block as u64 * self.channels as u64;
        self.file
            .seek(SeekFrom::Start(offset))
            .map_err(|e| e.to_string())?;
        self.next_block = block;
        self.finished = false;
        self.dec.reset();
        let landed = self.dec.output_frames(block * self.block as u64 * 8);
        Ok(frame - landed)
    }
}

impl Pcm for crate::ffmpeg::Stream {
    fn channels(&self) -> u16 {
        self.channels
    }
    fn rate(&self) -> u32 {
        self.rate
    }
    fn total_frames(&self) -> Option<u64> {
        self.total
    }
    fn read(&mut self, out: &mut Vec<f32>) -> bool {
        crate::ffmpeg::Stream::read(self, out)
    }
    fn seek(&mut self, frame: u64) -> Result<u64, String> {
        crate::ffmpeg::Stream::seek(self, frame)
    }
}

/// DSDIFF: read straight through with `dsd-file` (it can't seek, so a seek reopens
/// the file and skips ahead; DFF files are rare compared with DSF).
struct DffPcm {
    path: std::path::PathBuf,
    reader: dsd_file::DsdReader<BufReader<File>>,
    dec: dsd_pcm::Decimator,
    channels: usize,
    sample_count: u64,
    tmp: Vec<f64>,
    finished: bool,
}

impl DffPcm {
    fn open(path: &Path) -> Result<Self, String> {
        let f = BufReader::with_capacity(256 * 1024, File::open(path).map_err(|e| e.to_string())?);
        let reader = dsd_file::DsdReader::new(f).map_err(|e| e.to_string())?;
        if reader.is_dst() {
            return Err("DST-compressed DSDIFF files are not supported".into());
        }
        let dec = dsd_pcm::Decimator::new(reader.sample_rate(), reader.channels())
            .map_err(|e| format!("{e:?}"))?;
        Ok(DffPcm {
            path: path.to_path_buf(),
            channels: reader.channels(),
            sample_count: reader.sample_count(),
            reader,
            dec,
            tmp: Vec::new(),
            finished: false,
        })
    }
}

impl Pcm for DffPcm {
    fn channels(&self) -> u16 {
        self.channels as u16
    }
    fn rate(&self) -> u32 {
        self.dec.output_rate()
    }
    fn total_frames(&self) -> Option<u64> {
        Some(self.dec.output_frames(self.sample_count))
    }

    fn read(&mut self, out: &mut Vec<f32>) -> bool {
        if self.finished {
            return false;
        }
        self.tmp.clear();
        match self.reader.next_sound() {
            Ok(Some(dsd_file::Sound::Dsd(bytes))) => {
                if self.dec.process_interleaved(bytes, &mut self.tmp).is_err() {
                    return false;
                }
            }
            Ok(Some(_)) => return false,
            Ok(None) | Err(_) => {
                self.finished = true;
                self.dec.finish(&mut self.tmp);
                if self.tmp.is_empty() {
                    return false;
                }
            }
        }
        out.extend(self.tmp.iter().map(|&s| s as f32 * DSD_GAIN));
        true
    }

    fn seek(&mut self, frame: u64) -> Result<u64, String> {
        let fresh = DffPcm::open(&self.path)?;
        *self = fresh;
        Ok(frame) // skipped by AudioFile, decoding from the start
    }
}


// ---------------------------------------------------------------- SACD

/// A track of an SACD image, frame by frame, that can seek by time code.
pub(crate) struct SacdSrc {
    frames: crate::sacd::Frames,
    pub(crate) channels: usize,
    pub(crate) rate: u32,
    /// Length in frames (1/75 s).
    total: u64,
    /// Time code of the track's first frame.
    tc0: Option<u64>,
    held: Option<Vec<u8>>,
}

impl SacdSrc {
    pub(crate) fn open(file: &str, area: char, n: usize) -> Result<Self, String> {
        let (disc, a, t) = crate::sacd::track(file, area, n)?;
        let area = &disc.areas[a];
        if area.dst {
            return Err("this SACD area is DST-compressed".into());
        }
        let track = &area.tracks[t];
        let mut s = SacdSrc {
            frames: crate::sacd::Frames::open(file, track)?,
            channels: area.channels as usize,
            rate: area.rate,
            total: track.frames,
            tc0: None,
            held: None,
        };
        let (tc, first) = s.frames.next_frame().ok_or("this SACD track has no audio")?;
        s.tc0 = tc;
        s.held = Some(first);
        Ok(s)
    }

    pub(crate) fn bits_per_frame(&self) -> u64 {
        self.rate as u64 / crate::sacd::FRAME_RATE
    }

    pub(crate) fn bytes_per_channel(&self) -> u64 {
        self.total * self.bits_per_frame() / 8
    }

    pub(crate) fn next(&mut self) -> Option<Vec<u8>> {
        self.held.take().or_else(|| self.frames.next_frame().map(|f| f.1))
    }

    /// Moves to frame `d` of the track; returns the frame it landed on (d, or
    /// earlier when the disc has no time codes).
    pub(crate) fn seek(&mut self, d: u64) -> Result<u64, String> {
        let d = d.min(self.total.saturating_sub(1));
        let (start, end) = self.frames.sectors();
        let per = |frames: u64| frames * (end - start) / self.total.max(1);
        let mut lsn = start + per(d);
        for _ in 0..8 {
            self.frames.goto(lsn)?;
            let Some((tc, f)) = self.frames.next_frame() else {
                lsn = lsn.saturating_sub(4).max(start);
                continue;
            };
            let (Some(tc), Some(tc0)) = (tc, self.tc0) else {
                // No time codes: trust the estimate.
                self.held = Some(f);
                return Ok((lsn - start) * self.total / (end - start).max(1));
            };
            let at = tc.saturating_sub(tc0);
            if at > d {
                lsn = lsn.saturating_sub(per(at - d) + 2).max(start);
                if lsn == start {
                    self.frames.goto(start)?;
                    self.held = None;
                    return Ok(0);
                }
                continue;
            }
            // Read forward to the frame itself.
            let mut at = at;
            let mut f = f;
            while at < d {
                match self.frames.next_frame() {
                    Some((_, next)) => {
                        f = next;
                        at += 1;
                    }
                    None => break,
                }
            }
            self.held = Some(f);
            return Ok(at);
        }
        self.frames.goto(start)?;
        self.held = None;
        Ok(0)
    }
}

struct SacdPcm {
    src: SacdSrc,
    dec: dsd_pcm::Decimator,
    tmp: Vec<f64>,
    finished: bool,
}

impl SacdPcm {
    fn open(file: &str, area: char, n: usize) -> Result<Self, String> {
        let src = SacdSrc::open(file, area, n)?;
        let dec = dsd_pcm::Decimator::new(src.rate, src.channels).map_err(|e| format!("{e:?}"))?;
        Ok(SacdPcm { src, dec, tmp: Vec::new(), finished: false })
    }
}

/// A track of an audio CD in a drive.
struct CdTrack(crate::cd::CdPcm);

impl Pcm for CdTrack {
    fn channels(&self) -> u16 {
        2
    }
    fn rate(&self) -> u32 {
        44_100
    }
    fn total_frames(&self) -> Option<u64> {
        Some(self.0.total_frames())
    }
    fn read(&mut self, out: &mut Vec<f32>) -> bool {
        self.0.read(out)
    }
    fn seek(&mut self, frame: u64) -> Result<u64, String> {
        Ok(self.0.seek(frame))
    }
}

impl Pcm for SacdPcm {
    fn channels(&self) -> u16 {
        self.src.channels as u16
    }
    fn rate(&self) -> u32 {
        self.dec.output_rate()
    }
    fn total_frames(&self) -> Option<u64> {
        Some(self.dec.output_frames(self.src.total * self.src.bits_per_frame()))
    }
    fn read(&mut self, out: &mut Vec<f32>) -> bool {
        if self.finished {
            return false;
        }
        self.tmp.clear();
        match self.src.next() {
            Some(bytes) => {
                let whole = bytes.len() - bytes.len() % self.src.channels;
                if self.dec.process_interleaved(&bytes[..whole], &mut self.tmp).is_err() {
                    return false;
                }
            }
            None => {
                self.finished = true;
                self.dec.finish(&mut self.tmp);
                if self.tmp.is_empty() {
                    return false;
                }
            }
        }
        out.extend(self.tmp.iter().map(|&s| s as f32 * DSD_GAIN));
        true
    }
    fn seek(&mut self, frame: u64) -> Result<u64, String> {
        let bits = self.src.bits_per_frame();
        let d = frame * self.dec.factor() as u64 / bits;
        let landed = self.src.seek(d)?;
        self.finished = false;
        self.dec.reset();
        Ok(frame.saturating_sub(self.dec.output_frames(landed * bits)))
    }
}

// ---------------------------------------------------------------- DoP

/// DSD over PCM (DoP 1.1): the 1-bit stream itself, unchanged, packed for a DAC.
/// Each 24-bit PCM sample carries 16 DSD bits of one channel (oldest bits in the
/// middle byte, most significant bit first) under a marker byte that alternates
/// 0x05 / 0xFA every frame. The PCM rate is the DSD rate ÷ 16 (DSD64 → 176.4 kHz).
/// Samples are exact as `f32` (24-bit integers ÷ 2²³), so a 24- or 32-bit output
/// that changes nothing (no volume, EQ or resampling) hands the DAC the original bits.
enum DsdBytes {
    Dsf {
        file: BufReader<File>,
        block: usize,
        bytes_per_channel: u64,
        next_block: u64,
        lsb_first: bool,
    },
    Dff {
        path: std::path::PathBuf,
        reader: dsd_file::DsdReader<BufReader<File>>,
        bytes_per_channel: u64,
    },
    Sacd(SacdSrc),
}

pub(crate) struct DopPcm {
    src: DsdBytes,
    channels: usize,
    dsd_rate: u32,
    /// Bytes not yet packed, per channel, in time order with the oldest bit first.
    pending: Vec<std::collections::VecDeque<u8>>,
    /// True when the next frame's marker is 0x05.
    marker_05: bool,
    finished: bool,
}

pub const DOP_MARKERS: [u8; 2] = [0x05, 0xFA];

impl DopPcm {
    pub(crate) fn open(path: &Path) -> Result<Self, String> {
        let name = path.to_string_lossy();
        if let Some((file, crate::container::Inner::Sacd(area, n))) = crate::container::split(&name) {
            let src = SacdSrc::open(file, area, n)?;
            let (channels, dsd_rate) = (src.channels, src.rate);
            return Ok(DopPcm {
                src: DsdBytes::Sacd(src),
                channels,
                dsd_rate,
                pending: vec![std::collections::VecDeque::new(); channels],
                marker_05: true,
                finished: false,
            });
        }
        let f = BufReader::with_capacity(256 * 1024, File::open(path).map_err(|e| e.to_string())?);
        let (src, channels, dsd_rate) = if ext(path) == "dsf" {
            let mut f = f;
            let h = dsd_file::dsf::read_header(&mut f).map_err(|e| e.to_string())?;
            f.seek(SeekFrom::Start(DSF_DATA_OFFSET))
                .map_err(|e| e.to_string())?;
            (
                DsdBytes::Dsf {
                    file: f,
                    block: h.block_size as usize,
                    bytes_per_channel: h.payload_bytes_per_channel(),
                    next_block: 0,
                    lsb_first: h.bits_per_sample == 1,
                },
                h.channels as usize,
                h.sample_rate,
            )
        } else {
            let reader = dsd_file::DsdReader::new(f).map_err(|e| e.to_string())?;
            if reader.is_dst() {
                return Err("DST-compressed DSDIFF files are not supported".into());
            }
            let (ch, rate) = (reader.channels(), reader.sample_rate());
            let bytes = reader.sample_count() / 8;
            (
                DsdBytes::Dff {
                    path: path.to_path_buf(),
                    reader,
                    bytes_per_channel: bytes,
                },
                ch,
                rate,
            )
        };
        if dsd_rate % 16 != 0 || channels == 0 {
            return Err("this DSD file can't be sent as DoP".into());
        }
        Ok(DopPcm {
            src,
            channels,
            dsd_rate,
            pending: vec![std::collections::VecDeque::new(); channels],
            marker_05: true,
            finished: false,
        })
    }

    fn bytes_per_channel(&self) -> u64 {
        match &self.src {
            DsdBytes::Dsf {
                bytes_per_channel, ..
            }
            | DsdBytes::Dff {
                bytes_per_channel, ..
            } => *bytes_per_channel,
            DsdBytes::Sacd(src) => src.bytes_per_channel(),
        }
    }

    /// Reads more raw DSD; false at the end of the file.
    fn fill(&mut self) -> bool {
        let channels = self.channels;
        match &mut self.src {
            DsdBytes::Dsf {
                file,
                block,
                bytes_per_channel,
                next_block,
                lsb_first,
            } => {
                let consumed = *next_block * *block as u64;
                if consumed >= *bytes_per_channel {
                    return false;
                }
                let useful = (*bytes_per_channel - consumed).min(*block as u64) as usize;
                let mut buf = vec![0u8; *block];
                for ch in 0..channels {
                    if file.read_exact(&mut buf).is_err() {
                        return false;
                    }
                    let q = &mut self.pending[ch];
                    // DSF usually stores the oldest bit in the lowest place: DoP wants it highest.
                    q.extend(buf[..useful].iter().map(|b| {
                        if *lsb_first {
                            b.reverse_bits()
                        } else {
                            *b
                        }
                    }));
                }
                *next_block += 1;
                true
            }
            DsdBytes::Dff { reader, .. } => match reader.next_sound() {
                // DSDIFF interleaves one byte per channel, most significant bit first.
                Ok(Some(dsd_file::Sound::Dsd(bytes))) => {
                    for (i, b) in bytes.iter().enumerate() {
                        self.pending[i % channels].push_back(*b);
                    }
                    true
                }
                _ => false,
            },
            DsdBytes::Sacd(src) => match src.next() {
                // SACD interleaves like DSDIFF.
                Some(bytes) => {
                    for (i, b) in bytes.iter().enumerate() {
                        self.pending[i % channels].push_back(*b);
                    }
                    true
                }
                None => false,
            },
        }
    }
}

impl Pcm for DopPcm {
    fn channels(&self) -> u16 {
        self.channels as u16
    }
    fn rate(&self) -> u32 {
        self.dsd_rate / 16
    }
    fn total_frames(&self) -> Option<u64> {
        Some(self.bytes_per_channel() / 2)
    }

    fn read(&mut self, out: &mut Vec<f32>) -> bool {
        while !self.finished && self.pending[0].len() < 4096 {
            if !self.fill() {
                self.finished = true;
            }
        }
        let frames = self.pending.iter().map(|q| q.len()).min().unwrap_or(0) / 2;
        if frames == 0 {
            return false;
        }
        out.reserve(frames * self.channels);
        for _ in 0..frames {
            let marker = if self.marker_05 {
                DOP_MARKERS[0]
            } else {
                DOP_MARKERS[1]
            };
            self.marker_05 = !self.marker_05;
            for q in &mut self.pending {
                let (b0, b1) = (q.pop_front().unwrap(), q.pop_front().unwrap());
                let raw = (marker as i32) << 16 | (b0 as i32) << 8 | b1 as i32;
                // As a signed 24-bit sample, scaled like every other decoder.
                let v = if raw & 0x80_0000 != 0 {
                    raw - 0x100_0000
                } else {
                    raw
                };
                out.push(v as f32 / 8_388_608.0);
            }
        }
        true
    }

    fn seek(&mut self, frame: u64) -> Result<u64, String> {
        for q in &mut self.pending {
            q.clear();
        }
        self.finished = false;
        match &mut self.src {
            DsdBytes::Dsf {
                file,
                block,
                next_block,
                ..
            } => {
                let byte = frame * 2;
                let b = byte / *block as u64;
                file.seek(SeekFrom::Start(
                    DSF_DATA_OFFSET + b * *block as u64 * self.channels as u64,
                ))
                .map_err(|e| e.to_string())?;
                *next_block = b;
                Ok(frame - b * *block as u64 / 2)
            }
            DsdBytes::Dff { path, .. } => {
                let p = path.clone();
                *self = DopPcm::open(&p)?;
                Ok(frame)
            }
            DsdBytes::Sacd(src) => {
                // A DoP frame carries 16 bits of each channel.
                let bits = src.bits_per_frame();
                let landed = src.seek(frame * 16 / bits)?;
                Ok(frame.saturating_sub(landed * bits / 16))
            }
        }
    }
}

/// True for DSD files (DSF, DFF) and plain-DSD SACD tracks.
pub fn is_dsd(path: &Path) -> bool {
    let name = path.to_string_lossy();
    match crate::container::split(&name) {
        Some((file, crate::container::Inner::Sacd(area, n))) => crate::sacd::track(file, area, n)
            .map(|(d, a, _)| !d.areas[a].dst)
            .unwrap_or(false),
        Some(_) => false,
        None => matches!(ext(path).as_str(), "dsf" | "dff"),
    }
}

impl AudioFile {
    /// Opens a DSD file as DoP instead of converting it to PCM.
    pub fn open_dop(path: &Path) -> Result<Self, String> {
        let mut f = AudioFile {
            pcm: Box::new(DopPcm::open(path)?),
            buf: Vec::with_capacity(16384),
            pos: 0,
            skip: 0,
            start: 0,
            len: None,
            left: None,
        };
        if !f.refill() {
            return Err("file contains no DSD audio".into());
        }
        Ok(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A first-order sigma-delta modulator: turns a sine into 1-bit DSD.
    fn dsd_sine(rate: u32, secs: f64, freq: f64, amp: f64) -> Vec<u8> {
        let n = (rate as f64 * secs) as usize / 8 * 8;
        let mut out = vec![0u8; n / 8];
        let mut acc = 0.0f64;
        for i in 0..n {
            let x = amp * (2.0 * std::f64::consts::PI * freq * i as f64 / rate as f64).sin();
            let y = if acc >= 0.0 { 1.0 } else { -1.0 };
            acc += x - y;
            if y > 0.0 {
                out[i / 8] |= 1 << (i % 8); // DSF: least significant bit first
            }
        }
        out
    }

    fn write_dsf(path: &Path, rate: u32, channels: &[Vec<u8>]) {
        // Minimal DSF writer: DSD chunk, fmt chunk, data chunk with 4096-byte blocks.
        let block = 4096usize;
        let per_ch = channels[0].len();
        let groups = per_ch.div_ceil(block);
        let mut data = Vec::new();
        for g in 0..groups {
            for ch in channels {
                let mut b = vec![0u8; block];
                let end = ((g + 1) * block).min(per_ch);
                b[..end - g * block].copy_from_slice(&ch[g * block..end]);
                data.extend(b);
            }
        }
        let mut f = Vec::new();
        let total = 28 + 52 + 12 + data.len() as u64;
        f.extend(b"DSD ");
        f.extend(28u64.to_le_bytes());
        f.extend(total.to_le_bytes());
        f.extend(0u64.to_le_bytes());
        f.extend(b"fmt ");
        f.extend(52u64.to_le_bytes());
        f.extend(1u32.to_le_bytes()); // version
        f.extend(0u32.to_le_bytes()); // DSD raw
        f.extend(2u32.to_le_bytes()); // stereo
        f.extend((channels.len() as u32).to_le_bytes());
        f.extend(rate.to_le_bytes());
        f.extend(1u32.to_le_bytes()); // LSB first
        f.extend(((per_ch * 8) as u64).to_le_bytes());
        f.extend((block as u32).to_le_bytes());
        f.extend(0u32.to_le_bytes());
        f.extend(b"data");
        f.extend((12 + data.len() as u64).to_le_bytes());
        f.extend(data);
        std::fs::write(path, f).unwrap();
    }

    #[test]
    fn dop_carries_the_dsd_bits_unchanged() {
        let rate = 2_822_400;
        let l = dsd_sine(rate, 0.5, 1000.0, 0.5);
        let r: Vec<u8> = l.iter().map(|b| !b).collect();
        let dir = std::env::temp_dir().join(format!("yorify-dop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("tone.dsf");
        write_dsf(&p, rate, &[l.clone(), r.clone()]);

        let mut f = AudioFile::open_dop(&p).unwrap();
        assert_eq!((f.channels(), f.sample_rate()), (2, 176_400));
        let s: Vec<f32> = (&mut f).collect();
        assert_eq!(s.len(), l.len(), "two bytes per channel per frame");
        let mut markers = vec![];
        for (i, frame) in s.chunks_exact(2).enumerate() {
            for (c, v) in frame.iter().enumerate() {
                // The f32 sample holds the 24-bit word exactly.
                let word = (*v * 8_388_608.0) as i32 & 0xFF_FFFF;
                assert_eq!((*v * 8_388_608.0).fract(), 0.0);
                let marker = (word >> 16) as u8;
                if c == 0 {
                    markers.push(marker);
                } else {
                    assert_eq!(marker, markers[i], "both channels share the marker");
                }
                let src = if c == 0 { &l } else { &r };
                let want = [src[i * 2].reverse_bits(), src[i * 2 + 1].reverse_bits()];
                assert_eq!(
                    [(word >> 8) as u8, word as u8],
                    want,
                    "frame {i} channel {c}"
                );
            }
        }
        assert!(markers
            .iter()
            .enumerate()
            .all(|(i, m)| *m == DOP_MARKERS[i % 2]));

        // Seeking lands on the right frame, and markers still alternate.
        f.try_seek(std::time::Duration::from_millis(250)).unwrap();
        let rest: Vec<f32> = (&mut f).collect();
        assert_eq!(rest.len() / 2, l.len() / 2 - 44_100);
        let first = ((rest[0] * 8_388_608.0) as i32 & 0xFF_FFFF) as u32;
        assert_eq!(
            [(first >> 8) as u8, first as u8],
            [l[88_200].reverse_bits(), l[88_201].reverse_bits()]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dsf_decodes_and_seeks() {
        let rate = 2_822_400;
        let ch = dsd_sine(rate, 2.0, 1000.0, 0.5);
        let dir = std::env::temp_dir().join(format!("yorify-dsd-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("tone.dsf");
        write_dsf(&p, rate, &[ch.clone(), ch]);

        let mut f = AudioFile::open(&p).unwrap();
        assert_eq!(f.channels(), 2);
        assert_eq!(f.sample_rate(), 88_200);
        let total = f.total_duration().unwrap().as_secs_f64();
        assert!((total - 2.0).abs() < 0.01, "{total}");
        let s: Vec<f32> = (&mut f).collect();
        let frames = s.len() / 2;
        assert!((frames as f64 / 88_200.0 - 2.0).abs() < 0.01, "{frames}");
        // A 0.5-amplitude sine is about 0.5 × DSD_GAIN / √2 RMS after conversion.
        let mid = &s[s.len() / 4..s.len() * 3 / 4];
        let rms = (mid.iter().map(|x| x * x).sum::<f32>() / mid.len() as f32).sqrt();
        assert!(
            (rms - 0.5 * DSD_GAIN / 2f32.sqrt()).abs() < 0.08,
            "rms {rms}"
        );

        f.try_seek(Duration::from_millis(1500)).unwrap();
        let rest = (&mut f).count() / 2;
        assert!(
            (rest as f64 / 88_200.0 - 0.5).abs() < 0.01,
            "after seek {rest}"
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}
