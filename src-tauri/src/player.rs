//! Audio engine. Runs on its own thread (audio output handles are not `Send`)
//! and is driven through a command channel.
//!
//! * Gapless: the next track is decoded into the same sink a few seconds before
//!   the current one ends, so albums play without a gap.
//! * Sample-rate matching: when a track starts fresh, the output device is
//!   reopened at the file's native rate (if the device supports it), so 44.1k
//!   files are not resampled to 48k and back.

use crate::db::Db;
use crate::decoder::AudioFile;
use crate::eq::{EqSource, Equalizer};
use parking_lot::Mutex;
use rodio::cpal::traits::{DeviceTrait, HostTrait};
use rodio::{cpal, OutputStream, OutputStreamHandle, Sink, Source};
use serde::{Deserialize, Serialize};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

const PRELOAD_BEFORE_END: Duration = Duration::from_secs(8);
const TICK: Duration = Duration::from_millis(100);
const EMIT_EVERY: Duration = Duration::from_millis(250);

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Debug)]
pub enum Cmd {
    PlayQueue {
        ids: Vec<i64>,
        start: usize,
        shuffle: bool,
    },
    Toggle,
    Play,
    Pause,
    Next,
    Prev,
    Seek(u64),
    /// Relative seek in milliseconds (media keys, keyboard).
    SeekBy(i64),
    Volume(f32),
    Shuffle(bool),
    Repeat(Repeat),
    JumpTo(usize),
    Enqueue {
        ids: Vec<i64>,
        next: bool,
    },
    Remove(usize),
    ClearUpcoming,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct PlayerState {
    pub track_id: Option<i64>,
    pub playing: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub index: usize,
    pub queue_len: usize,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub volume: f32,
    pub output_rate: Option<u32>,
    /// Bumped whenever the queue contents change, so the UI knows to refetch it.
    pub queue_version: u64,
    pub error: Option<String>,
}

#[derive(Default)]
pub struct Shared {
    pub state: PlayerState,
    pub queue: Vec<i64>,
}

pub struct Player {
    tx: Sender<Cmd>,
    pub shared: Arc<Mutex<Shared>>,
}

impl Player {
    pub fn spawn(
        db: Arc<Db>,
        eq: Arc<Equalizer>,
        volume: f32,
        emit: impl Fn(&PlayerState) + Send + 'static,
    ) -> Player {
        let (tx, rx) = channel::<Cmd>();
        let mut initial = Shared::default();
        initial.state.volume = volume.clamp(0.0, 1.0);
        let shared = Arc::new(Mutex::new(initial));
        let sh = shared.clone();
        std::thread::Builder::new()
            .name("audio".into())
            .spawn(move || {
                let mut e = Engine::new(db, eq, sh, Box::new(emit), volume);
                loop {
                    match rx.recv_timeout(TICK) {
                        Ok(cmd) => e.handle(cmd),
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                    e.tick();
                }
            })
            .expect("spawn audio thread");
        Player { tx, shared }
    }

    pub fn send(&self, cmd: Cmd) {
        let _ = self.tx.send(cmd);
    }

    pub fn sender(&self) -> Sender<Cmd> {
        self.tx.clone()
    }
}

struct Output {
    _stream: OutputStream,
    handle: OutputStreamHandle,
    sink: Sink,
    rate: u32,
}

struct Engine {
    db: Arc<Db>,
    eq: Arc<Equalizer>,
    shared: Arc<Mutex<Shared>>,
    emit: Box<dyn Fn(&PlayerState) + Send>,
    out: Option<Output>,
    queue: Vec<i64>,
    /// Queue in its original order, restored when shuffle is turned off.
    original: Vec<i64>,
    index: usize,
    /// Track already appended to the sink after the current one (gapless).
    preloaded: Option<i64>,
    duration: Duration,
    playing: bool,
    counted: bool,
    shuffle: bool,
    repeat: Repeat,
    volume: f32,
    queue_version: u64,
    error: Option<String>,
    last_emit: Instant,
}

fn open_decoder(eq: &Arc<Equalizer>, path: &str) -> Result<EqSource<AudioFile>, String> {
    // Never let a malformed file take down the audio thread.
    std::panic::catch_unwind(|| AudioFile::open(std::path::Path::new(path)))
        .unwrap_or_else(|_| Err("decoder crashed".into()))
        .map(|f| eq.wrap(f))
        .map_err(|e| format!("{path}: {e}"))
}

/// Opens the default device, at `rate` when the device supports it.
fn open_output(rate: u32) -> Result<Output, String> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or("No audio output device found")?;
    let native = device.supported_output_configs().ok().and_then(|configs| {
        let mut matching: Vec<_> = configs
            .filter(|c| {
                c.channels() >= 2 && c.min_sample_rate().0 <= rate && c.max_sample_rate().0 >= rate
            })
            .collect();
        // Prefer stereo float output.
        matching.sort_by_key(|c| {
            (
                c.channels() != 2,
                c.sample_format() != cpal::SampleFormat::F32,
            )
        });
        matching
            .into_iter()
            .next()
            .map(|c| c.with_sample_rate(cpal::SampleRate(rate)))
    });
    let (stream, handle, actual) = match native {
        Some(cfg) => match OutputStream::try_from_device_config(&device, cfg.clone()) {
            Ok((s, h)) => (s, h, cfg.sample_rate().0),
            Err(_) => fallback_output(&device)?,
        },
        None => fallback_output(&device)?,
    };
    let sink = Sink::try_new(&handle).map_err(|e| e.to_string())?;
    Ok(Output {
        _stream: stream,
        handle,
        sink,
        rate: actual,
    })
}

fn fallback_output(
    device: &cpal::Device,
) -> Result<(OutputStream, OutputStreamHandle, u32), String> {
    let rate = device
        .default_output_config()
        .map(|c| c.sample_rate().0)
        .unwrap_or(0);
    let (s, h) = OutputStream::try_from_device(device).map_err(|e| e.to_string())?;
    Ok((s, h, rate))
}

impl Engine {
    fn new(
        db: Arc<Db>,
        eq: Arc<Equalizer>,
        shared: Arc<Mutex<Shared>>,
        emit: Box<dyn Fn(&PlayerState) + Send>,
        volume: f32,
    ) -> Self {
        Engine {
            db,
            eq,
            shared,
            emit,
            out: None,
            queue: vec![],
            original: vec![],
            index: 0,
            preloaded: None,
            duration: Duration::ZERO,
            playing: false,
            counted: false,
            shuffle: false,
            repeat: Repeat::Off,
            volume: volume.clamp(0.0, 1.0),
            queue_version: 0,
            error: None,
            last_emit: Instant::now(),
        }
    }

    fn gain(&self) -> f32 {
        // Perceptual curve: the slider feels linear to the ear.
        self.volume * self.volume
    }

    fn position(&self) -> Duration {
        self.out
            .as_ref()
            .map(|o| o.sink.get_pos())
            .unwrap_or_default()
    }

    fn snapshot(&self) -> PlayerState {
        PlayerState {
            track_id: self.queue.get(self.index).copied(),
            playing: self.playing,
            position_ms: self.position().as_millis() as u64,
            duration_ms: self.duration.as_millis() as u64,
            index: self.index,
            queue_len: self.queue.len(),
            shuffle: self.shuffle,
            repeat: self.repeat,
            volume: self.volume,
            output_rate: self.out.as_ref().map(|o| o.rate),
            queue_version: self.queue_version,
            error: self.error.clone(),
        }
    }

    fn publish(&mut self) {
        let s = self.snapshot();
        {
            let mut sh = self.shared.lock();
            if sh.state.queue_version != s.queue_version || sh.queue.len() != self.queue.len() {
                sh.queue = self.queue.clone();
            }
            sh.state = s.clone();
        }
        (self.emit)(&s);
        self.last_emit = Instant::now();
    }

    fn queue_changed(&mut self) {
        self.queue_version += 1;
    }

    fn shuffle_keep_current(&mut self) {
        if self.queue.is_empty() {
            return;
        }
        let current = self.queue.remove(self.index.min(self.queue.len() - 1));
        fastrand::shuffle(&mut self.queue);
        self.queue.insert(0, current);
        self.index = 0;
    }

    /// Starts playing `queue[index]` from the beginning, replacing whatever is in the sink.
    fn start(&mut self, index: usize) {
        // Skip unreadable files, but never loop forever.
        let mut i = index;
        for _ in 0..self.queue.len().min(50) {
            let Some(&id) = self.queue.get(i) else { break };
            match self.load_fresh(id) {
                Ok(()) => {
                    self.index = i;
                    self.error = None;
                    self.publish();
                    return;
                }
                Err(e) => {
                    log::warn!("cannot play {id}: {e}");
                    self.error = Some(e);
                    i += 1;
                }
            }
        }
        self.stop();
    }

    fn load_fresh(&mut self, id: i64) -> Result<(), String> {
        let path = self
            .db
            .track_path(id)
            .map_err(|e| e.to_string())?
            .ok_or("Track not found")?;
        let dec = open_decoder(&self.eq, &path)?;
        let rate = dec.sample_rate();
        self.duration = dec.total_duration().unwrap_or_else(|| self.db_duration(id));

        let need_new = match &self.out {
            Some(o) => o.rate != rate,
            None => true,
        };
        if need_new {
            if let Some(o) = self.out.take() {
                o.sink.stop();
            }
            match open_output(rate) {
                Ok(o) => self.out = Some(o),
                Err(e) => return Err(e),
            }
        }
        let gain = self.gain();
        let out = self.out.as_mut().unwrap();
        // A stopped sink cannot be reused; make a fresh one on the same stream.
        out.sink.stop();
        out.sink = Sink::try_new(&out.handle).map_err(|e| e.to_string())?;
        out.sink.set_volume(gain);
        out.sink.append(dec);
        self.playing = true;
        self.preloaded = None;
        self.counted = false;
        Ok(())
    }

    fn db_duration(&self, id: i64) -> Duration {
        self.db
            .tracks_by_ids(&[id])
            .ok()
            .and_then(|t| {
                t.first()
                    .map(|t| Duration::from_millis(t.duration_ms as u64))
            })
            .unwrap_or_default()
    }

    fn stop(&mut self) {
        if let Some(o) = &self.out {
            o.sink.stop();
        }
        self.playing = false;
        self.preloaded = None;
        self.publish();
    }

    fn next_index(&self, manual: bool) -> Option<usize> {
        if self.queue.is_empty() {
            return None;
        }
        if self.repeat == Repeat::One && !manual {
            return Some(self.index);
        }
        if self.index + 1 < self.queue.len() {
            Some(self.index + 1)
        } else if self.repeat != Repeat::Off {
            Some(0)
        } else {
            None
        }
    }

    fn count_play_if_due(&mut self) {
        if self.counted {
            return;
        }
        let pos = self.position();
        if self.duration > Duration::ZERO
            && (pos * 2 >= self.duration || pos >= Duration::from_secs(240))
        {
            if let Some(&id) = self.queue.get(self.index) {
                let _ = self.db.mark_played(id);
            }
            self.counted = true;
        }
    }

    fn handle(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::PlayQueue {
                ids,
                start,
                shuffle,
            } => {
                if ids.is_empty() {
                    return;
                }
                self.original = ids.clone();
                self.queue = ids;
                self.index = start.min(self.queue.len() - 1);
                self.shuffle = shuffle;
                if shuffle {
                    if start >= self.queue.len() {
                        self.index = fastrand::usize(..self.queue.len());
                    }
                    self.shuffle_keep_current();
                }
                self.queue_changed();
                self.start(self.index);
            }
            Cmd::Toggle => {
                if let Some(o) = &self.out {
                    if self.playing {
                        o.sink.pause();
                        self.playing = false;
                    } else if o.sink.empty() {
                        if !self.queue.is_empty() {
                            self.start(self.index);
                            return;
                        }
                    } else {
                        o.sink.play();
                        self.playing = true;
                    }
                } else if !self.queue.is_empty() {
                    self.start(self.index);
                    return;
                }
                self.publish();
            }
            Cmd::Next => {
                self.count_play_if_due();
                match self.next_index(true) {
                    Some(i) => self.start(i),
                    None => self.stop(),
                }
            }
            Cmd::Prev => {
                if self.position() > Duration::from_secs(3) || self.index == 0 {
                    self.seek(Duration::ZERO);
                } else {
                    self.start(self.index - 1);
                }
            }
            Cmd::Seek(ms) => self.seek(Duration::from_millis(ms)),
            Cmd::SeekBy(delta) => {
                let pos = self.position().as_millis() as i64 + delta;
                let max = self.duration.as_millis().saturating_sub(500) as i64;
                self.seek(Duration::from_millis(pos.clamp(0, max.max(0)) as u64));
            }
            Cmd::Play => {
                if !self.playing {
                    self.handle(Cmd::Toggle);
                }
            }
            Cmd::Pause => {
                if self.playing {
                    self.handle(Cmd::Toggle);
                }
            }
            Cmd::Volume(v) => {
                self.volume = v.clamp(0.0, 1.0);
                let g = self.gain();
                if let Some(o) = &self.out {
                    o.sink.set_volume(g);
                }
                let _ = self.db.set_setting("volume", &self.volume.to_string());
                self.publish();
            }
            Cmd::Shuffle(on) => {
                if on == self.shuffle {
                    return;
                }
                self.shuffle = on;
                if on {
                    self.original = self.queue.clone();
                    self.shuffle_keep_current();
                } else if let Some(&cur) = self.queue.get(self.index) {
                    self.queue = std::mem::take(&mut self.original);
                    self.index = self.queue.iter().position(|&x| x == cur).unwrap_or(0);
                    self.original = self.queue.clone();
                }
                self.queue_changed();
                self.publish();
            }
            Cmd::Repeat(r) => {
                self.repeat = r;
                self.publish();
            }
            Cmd::JumpTo(i) => {
                if i < self.queue.len() {
                    self.start(i);
                }
            }
            Cmd::Enqueue { ids, next } => {
                let was_empty = self.queue.is_empty();
                if next && !was_empty {
                    let at = self.index + 1;
                    self.queue.splice(at..at, ids.iter().copied());
                } else {
                    self.queue.extend(ids.iter().copied());
                }
                self.original.extend(ids);
                self.queue_changed();
                if was_empty {
                    self.start(0);
                } else {
                    self.publish();
                }
            }
            Cmd::Remove(i) => {
                if i < self.queue.len() && i != self.index {
                    let id = self.queue.remove(i);
                    if let Some(p) = self.original.iter().position(|&x| x == id) {
                        self.original.remove(p);
                    }
                    if i < self.index {
                        self.index -= 1;
                    }
                    self.queue_changed();
                    self.publish();
                }
            }
            Cmd::ClearUpcoming => {
                self.queue.truncate(self.index + 1);
                self.original = self.queue.clone();
                self.queue_changed();
                self.publish();
            }
        }
    }

    fn seek(&mut self, to: Duration) {
        if let Some(o) = &self.out {
            if o.sink.try_seek(to).is_err() {
                log::warn!("seek failed");
            }
        }
        self.publish();
    }

    fn tick(&mut self) {
        if self.out.is_none() || !self.playing {
            return;
        }

        // Gapless hand-over: the preloaded source is now the current one.
        if let Some(pre) = self.preloaded {
            if self.sink_len() <= 1 {
                self.count_play_if_due();
                let from = (self.index + 1).min(self.queue.len());
                self.index = self.queue[from..]
                    .iter()
                    .position(|&x| x == pre)
                    .map(|p| p + from)
                    .or_else(|| self.queue.iter().position(|&x| x == pre))
                    .unwrap_or(0);
                self.preloaded = None;
                self.counted = false;
                self.duration = self.db_duration(pre);
                self.publish();
                return;
            }
        }

        self.count_play_if_due();

        // Preload the next track shortly before the end.
        if self.preloaded.is_none() && self.sink_len() > 0 {
            let pos = self.position();
            if self.duration > Duration::ZERO && pos + PRELOAD_BEFORE_END >= self.duration {
                self.preload_next();
            }
        }

        // Track ended without a preloaded successor.
        if self.preloaded.is_none() && self.sink_len() == 0 {
            match self.next_index(false) {
                Some(i) => self.start(i),
                None => {
                    self.playing = false;
                    self.publish();
                }
            }
            return;
        }

        if self.last_emit.elapsed() >= EMIT_EVERY {
            self.publish();
        }
    }

    fn sink_len(&self) -> usize {
        self.out.as_ref().map(|o| o.sink.len()).unwrap_or(0)
    }

    fn preload_next(&mut self) {
        let Some(next) = self.next_index(false) else {
            return;
        };
        let id = self.queue[next];
        let Some(path) = self.db.track_path(id).ok().flatten() else {
            return;
        };
        let Ok(dec) = open_decoder(&self.eq, &path) else { return };
        let Some(out) = &self.out else { return };
        // Only gapless when no device reconfiguration is needed; otherwise the
        // next track starts fresh (at its own sample rate) when this one ends.
        if dec.sample_rate() == out.rate {
            out.sink.append(dec);
            self.preloaded = Some(id);
        }
    }
}
