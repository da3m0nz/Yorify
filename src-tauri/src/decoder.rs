//! Audio file decoder built directly on symphonia, exposed as a rodio `Source`.
//!
//! Compared to rodio's built-in decoder this one:
//! * never panics on unusual files (rodio 0.20 panics on many M4A/AAC files),
//! * enables symphonia's gapless mode, which trims MP3/AAC encoder delay and padding,
//! * seeks sample-accurately,
//! * skips over corrupt packets instead of stopping the track.

use rodio::source::SeekError;
use rodio::Source;
use std::fs::File;
use std::path::Path;
use std::time::Duration;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{Decoder, DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::{Time, TimeBase};

pub struct AudioFile {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    time_base: Option<TimeBase>,
    sample_buf: Option<SampleBuffer<f32>>,
    sample_buf_fmt: Option<(u64, usize)>,
    buf: Vec<f32>,
    pos: usize,
    channels: u16,
    rate: u32,
    total: Option<Duration>,
    /// Samples to drop after an accurate seek landed slightly early.
    skip: usize,
}

impl AudioFile {
    pub fn open(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| e.to_string())?;
        let mss = MediaSourceStream::new(
            Box::new(file),
            MediaSourceStreamOptions {
                buffer_len: 256 * 1024,
            },
        );
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }
        let fmt_opts = FormatOptions {
            enable_gapless: true,
            ..Default::default()
        };
        let probed = symphonia::default::get_probe()
            .format(&hint, mss, &fmt_opts, &MetadataOptions::default())
            .map_err(|e| format!("unsupported format: {e}"))?;
        let format = probed.format;
        let track = format
            .tracks()
            .iter()
            .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
            .ok_or("no audio track")?;
        let params = track.codec_params.clone();
        let decoder = symphonia::default::get_codecs()
            .make(&params, &DecoderOptions::default())
            .map_err(|e| format!("unsupported codec: {e}"))?;
        let total = match (params.n_frames, params.time_base) {
            (Some(n), Some(tb)) => {
                let t = tb.calc_time(n);
                Some(Duration::from_secs(t.seconds) + Duration::from_secs_f64(t.frac))
            }
            (Some(n), None) => params
                .sample_rate
                .map(|r| Duration::from_secs_f64(n as f64 / r as f64)),
            _ => None,
        };
        let mut f = AudioFile {
            track_id: track.id,
            time_base: params.time_base,
            format,
            decoder,
            sample_buf: None,
            sample_buf_fmt: None,
            buf: Vec::new(),
            pos: 0,
            channels: params.channels.map(|c| c.count() as u16).unwrap_or(2),
            rate: params.sample_rate.unwrap_or(44_100),
            total,
            skip: 0,
        };
        // Decode the first packet so the real channel layout and rate are known.
        if !f.refill() {
            return Err("file contains no decodable audio".into());
        }
        Ok(f)
    }

    fn refill(&mut self) -> bool {
        for _ in 0..10_000 {
            let packet = match self.format.next_packet() {
                Ok(p) => p,
                Err(SymError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(_) => return false, // end of stream or unrecoverable I/O error
            };
            if packet.track_id() != self.track_id {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(decoded) => {
                    let spec = *decoded.spec();
                    let frames = decoded.capacity() as u64;
                    if frames == 0 || decoded.frames() == 0 {
                        continue;
                    }
                    let fits = self.sample_buf_fmt == Some((frames, spec.channels.count()))
                        || matches!(self.sample_buf_fmt, Some((f, c)) if f >= frames && c == spec.channels.count());
                    if !fits || self.sample_buf.is_none() {
                        self.sample_buf = Some(SampleBuffer::new(frames, spec));
                        self.sample_buf_fmt = Some((frames, spec.channels.count()));
                    }
                    let sb = self.sample_buf.as_mut().unwrap();
                    sb.copy_interleaved_ref(decoded);
                    self.buf.clear();
                    self.buf.extend_from_slice(sb.samples());
                    self.pos = 0;
                    self.channels = spec.channels.count() as u16;
                    self.rate = spec.rate;
                    if self.skip > 0 {
                        let n = self.skip.min(self.buf.len());
                        self.pos = n;
                        self.skip -= n;
                        if self.pos >= self.buf.len() {
                            continue;
                        }
                    }
                    return true;
                }
                // Corrupt packet: skip it and keep playing.
                Err(SymError::DecodeError(_)) => continue,
                Err(SymError::IoError(_)) => continue,
                Err(_) => return false,
            }
        }
        false
    }
}

impl Iterator for AudioFile {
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

impl Source for AudioFile {
    fn current_frame_len(&self) -> Option<usize> {
        // Channel count / rate may only change at packet boundaries.
        Some(self.buf.len().saturating_sub(self.pos).max(1))
    }

    fn channels(&self) -> u16 {
        self.channels
    }

    fn sample_rate(&self) -> u32 {
        self.rate
    }

    fn total_duration(&self) -> Option<Duration> {
        self.total
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        let pos = match self.total {
            Some(t) if pos >= t => t.saturating_sub(Duration::from_millis(1)),
            _ => pos,
        };
        let to = SeekTo::Time {
            time: Time::new(pos.as_secs(), pos.subsec_nanos() as f64 / 1e9),
            track_id: Some(self.track_id),
        };
        let seeked = self
            .format
            .seek(SeekMode::Accurate, to)
            .map_err(|e| SeekError::Other(Box::new(e)))?;
        self.decoder.reset();
        // The demuxer lands on a packet boundary at or before the target; drop the excess.
        let early_ts = seeked.required_ts.saturating_sub(seeked.actual_ts);
        let early_frames = match self.time_base {
            Some(tb) => {
                let t = tb.calc_time(early_ts);
                ((t.seconds as f64 + t.frac) * self.rate as f64).round() as usize
            }
            None => early_ts as usize,
        };
        self.skip = early_frames * self.channels as usize;
        self.buf.clear();
        self.pos = 0;
        Ok(())
    }
}
