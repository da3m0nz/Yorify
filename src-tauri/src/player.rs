//! Audio engine. Runs on its own thread (audio output handles are not `Send`)
//! and is driven through a command channel.
//!
//! * Gapless: the next track is decoded into the same sink a few seconds before
//!   the current one ends, so albums play without a gap.
//! * Crossfade (optional): between unrelated songs the next one fades in on a
//!   second sink while the current one fades out, sample-accurately. Songs that
//!   follow each other on the same album always stay gapless.
//! * Sample-rate matching: a track that starts fresh reopens the device at the
//!   file's own rate when the device supports it.
//! * ReplayGain (optional), output device choice, WASAPI exclusive mode.
//! * Resume: the queue and position are saved and restored at the next start.
//! * Recovery: if the device stops (unplugged DAC), playback moves to a working
//!   device at the same position.

use crate::db::Db;
use crate::decoder::AudioFile;
use crate::correction::Correction;
use crate::eq::Equalizer;
use crate::fx::{Downmix, Effects, FxSource, Pitch, Resample, TrimSilence};
use crate::output::Output;
use crate::spectrum::{Analyzer, Tap};
use crate::stereo::{Crossfeed, Stereo, StereoCtl};
use crate::tempo::{Clock, Speed, Tempo};
use parking_lot::Mutex;
use rodio::source::SeekError;
use rodio::{Sink, Source};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

const PRELOAD_BEFORE_END: Duration = Duration::from_secs(8);
const TICK: Duration = Duration::from_millis(100);
const EMIT_EVERY: Duration = Duration::from_millis(250);
const SAVE_EVERY: Duration = Duration::from_secs(5);
/// Position not moving for this long while playing means the device stopped.
const STALL: Duration = Duration::from_secs(3);

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum RgMode {
    #[default]
    Off,
    Track,
    Album,
    /// Album gain when playing an album in order, track gain otherwise.
    Auto,
    /// Each song as loud as its peak allows (no ReplayGain needed).
    Peak,
}

/// What shuffle mixes: single songs, or whole albums or folders kept in order.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum ShuffleBy {
    #[default]
    Songs,
    Albums,
    Folders,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct AudioSettings {
    /// Output device name; `None` follows the system default.
    pub device: Option<String>,
    /// WASAPI exclusive mode (Windows only).
    pub exclusive: bool,
    pub replaygain: RgMode,
    /// Gain added to ReplayGain, in dB (-12..12).
    pub rg_preamp: f32,
    /// Crossfade length in seconds; 0 turns it off.
    pub crossfade: f32,
    /// Playback speed, 0.5 to 2 (the pitch stays the same).
    pub speed: f32,
    /// -1 (left) to 1 (right).
    pub balance: f32,
    pub mono: bool,
    pub crossfeed: Crossfeed,
    /// Continue long files (20 minutes or more) where they were left.
    pub remember_long: bool,
    /// Send DSD to the DAC as DoP instead of converting it to PCM.
    pub dop: bool,
    /// Short fades when pausing, resuming and seeking.
    pub fade_transport: bool,
    /// Silence between songs that don't continue an album, in milliseconds.
    pub gap_ms: u32,
    /// Skip long silence at the start and end of songs.
    pub trim_silence: bool,
    /// Mix multichannel (5.1, 7.1) files down to stereo.
    pub downmix: bool,
    /// Play everything at one sample rate (resampled); `None` follows each file.
    pub output_rate: Option<u32>,
    /// Speakers to spread stereo over: 0 (stereo, off), 6 (5.1) or 8 (7.1).
    pub upmix: u16,
    pub shuffle_by: ShuffleBy,
    /// AutoMix: blend analyzed songs on the beat (overrides crossfade for them).
    pub automix: bool,
}

impl Default for AudioSettings {
    fn default() -> Self {
        AudioSettings {
            device: None,
            exclusive: false,
            replaygain: RgMode::Off,
            rg_preamp: 0.0,
            crossfade: 0.0,
            speed: 1.0,
            balance: 0.0,
            mono: false,
            crossfeed: Crossfeed::Off,
            remember_long: true,
            dop: false,
            fade_transport: true,
            gap_ms: 0,
            trim_silence: false,
            downmix: true,
            output_rate: None,
            upmix: 0,
            shuffle_by: ShuffleBy::Songs,
            automix: true,
        }
    }
}

/// What is restored at the next start.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Resume {
    pub queue: Vec<i64>,
    pub original: Vec<i64>,
    pub index: usize,
    pub position_ms: u64,
    pub shuffle: bool,
    pub repeat: Repeat,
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
    /// Moves a queue entry (drag and drop in the queue).
    Move {
        from: usize,
        to: usize,
    },
    ClearUpcoming,
    SetAudio(AudioSettings),
    /// Pauses after this many seconds (fading out over the last ten); `None` cancels.
    Sleep(Option<u64>),
    /// Pauses when the current song ends.
    StopAfter(bool),
    /// The effects changed (the pitch effect also changes the time stretch).
    FxChanged,
    /// Saves the resume state now (the app is closing).
    Save,
    /// Plays on another device (casting) instead of this computer; `None` comes back.
    SetRemote(Option<RemoteCtl>),
}

/// What the player asks of a device it casts to (see cast.rs).
pub enum RemoteCmd {
    Load { track_id: i64, at_ms: u64, play: bool },
    Play,
    Pause,
    Seek(u64),
    Volume(f32),
    Stop,
}

/// What the device last reported.
#[derive(Default, Debug)]
pub struct RemoteStatus {
    pub position_ms: u64,
    pub playing: bool,
    /// The song that was loaded last has finished (or failed: see `error`).
    pub ended: bool,
    pub error: Option<String>,
    pub volume: Option<f32>,
    /// The connection ended (the device went away or another app took it over).
    pub closed: bool,
}

/// A device the player is casting to.
#[derive(Clone)]
pub struct RemoteCtl {
    pub tx: std::sync::mpsc::Sender<RemoteCmd>,
    pub status: Arc<parking_lot::Mutex<RemoteStatus>>,
    pub name: String,
}

impl std::fmt::Debug for RemoteCtl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "RemoteCtl({})", self.name)
    }
}

impl RemoteCtl {
    pub fn send(&self, c: RemoteCmd) {
        let _ = self.tx.send(c);
    }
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
    pub output_device: Option<String>,
    pub exclusive: bool,
    /// ReplayGain applied to the current song, in dB.
    pub gain_db: Option<f32>,
    /// Bumped whenever the queue contents change, so the UI knows to refetch it.
    pub queue_version: u64,
    pub speed: f32,
    /// The current song goes to the DAC as DoP.
    pub dop: bool,
    /// Time left on the sleep timer.
    pub sleep_ms: Option<u64>,
    pub stop_after: bool,
    pub error: Option<String>,
    /// The device Yorify is casting to, if any.
    pub casting: Option<String>,
}

#[derive(Default)]
pub struct Shared {
    pub state: PlayerState,
    pub queue: Vec<i64>,
}

pub struct Player {
    tx: Sender<Cmd>,
    pub shared: Arc<Mutex<Shared>>,
    /// What is playing, for the spectrum in Now Playing.
    pub analyzer: Arc<Analyzer>,
    /// Sound effects; after changing them, send `Cmd::FxChanged`.
    pub fx: Arc<Effects>,
    /// Headphone correction and convolution.
    pub correction: Arc<Correction>,
}

impl Player {
    pub fn spawn(
        db: Arc<Db>,
        eq: Arc<Equalizer>,
        volume: f32,
        audio: AudioSettings,
        resume: Option<Resume>,
        emit: impl Fn(&PlayerState) + Send + 'static,
    ) -> Player {
        let (tx, rx) = channel::<Cmd>();
        let mut initial = Shared::default();
        initial.state.volume = volume.clamp(0.0, 1.0);
        // Until the first song, the interface reads this state: never speed 0.
        initial.state.speed = audio.speed;
        let shared = Arc::new(Mutex::new(initial));
        let sh = shared.clone();
        let analyzer = Analyzer::new();
        let an = analyzer.clone();
        let fx = Effects::new(Default::default());
        let fx2 = fx.clone();
        let correction = Correction::new(Default::default());
        let corr2 = correction.clone();
        std::thread::Builder::new()
            .name("audio".into())
            .spawn(move || {
                let mut e = Engine::new(db, eq, sh, Box::new(emit), volume, audio, an, fx2, corr2);
                if let Some(r) = resume {
                    e.restore(r);
                }
                loop {
                    match rx.recv_timeout(TICK) {
                        Ok(cmd) => e.handle(cmd),
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => {
                            e.save();
                            break;
                        }
                    }
                    e.tick();
                }
            })
            .expect("spawn audio thread");
        Player {
            tx,
            shared,
            analyzer,
            fx,
            correction,
        }
    }

    pub fn send(&self, cmd: Cmd) {
        let _ = self.tx.send(cmd);
    }

    pub fn sender(&self) -> Sender<Cmd> {
        self.tx.clone()
    }
}

// ------------------------------------------------------------------ shaping

/// Ask a playing source to fade out over a number of milliseconds (0 = no fade).
/// Each source converts it at its own sample rate.
#[derive(Default)]
pub struct FadeCtl {
    fade_out_ms: AtomicU64,
    /// The song's position, in its own time (playback speed can differ from 1).
    clock: Arc<Clock>,
}

/// Applies ReplayGain and equal-power fades, sample-accurately.
struct Shaped<S> {
    inner: S,
    ctl: Arc<FadeCtl>,
    gain: f32,
    fade_in: u64,
    frame: u64,
    ch_i: u16,
    out_start: u64,
    out_len: u64,
}

fn shaped<S: Source<Item = f32>>(
    inner: S,
    gain: f32,
    fade_in: u64,
    clock: Arc<Clock>,
) -> (Shaped<S>, Arc<FadeCtl>) {
    let ctl = Arc::new(FadeCtl {
        fade_out_ms: AtomicU64::new(0),
        clock,
    });
    (
        Shaped {
            inner,
            ctl: ctl.clone(),
            gain,
            fade_in,
            frame: 0,
            ch_i: 0,
            out_start: u64::MAX,
            out_len: 0,
        },
        ctl,
    )
}

impl<S: Source<Item = f32>> Iterator for Shaped<S> {
    type Item = f32;

    #[inline]
    fn next(&mut self) -> Option<f32> {
        if self.ch_i == 0 && self.out_start == u64::MAX {
            let ms = self.ctl.fade_out_ms.load(Ordering::Relaxed);
            if ms > 0 {
                self.out_start = self.frame;
                self.out_len = (ms * self.inner.sample_rate() as u64 / 1000).max(1);
            }
        }
        let mut g = self.gain;
        if self.frame < self.fade_in {
            g *= (std::f32::consts::FRAC_PI_2 * self.frame as f32 / self.fade_in as f32).sin();
        }
        if self.out_start != u64::MAX {
            let t = (self.frame - self.out_start) as f32 / self.out_len as f32;
            if t >= 1.0 {
                return None; // faded out: this source is done
            }
            g *= (std::f32::consts::FRAC_PI_2 * t).cos();
        }
        let s = self.inner.next()? * g;
        self.ch_i += 1;
        if self.ch_i >= self.inner.channels().max(1) {
            self.ch_i = 0;
            self.frame += 1;
        }
        Some(s)
    }
}

impl<S: Source<Item = f32>> Source for Shaped<S> {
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
        // Before the first sample (AutoMix) the fade-in is kept.
        if self.frame > 0 {
            self.fade_in = 0;
        }
        self.ch_i = 0;
        self.inner.try_seek(pos)
    }
}

// ------------------------------------------------------------------ engine

struct Current {
    sink: Sink,
    ctl: Arc<FadeCtl>,
}

struct Engine {
    db: Arc<Db>,
    eq: Arc<Equalizer>,
    shared: Arc<Mutex<Shared>>,
    emit: Box<dyn Fn(&PlayerState) + Send>,
    audio: AudioSettings,
    out: Option<Output>,
    cur: Option<Current>,
    /// Songs fading out after a crossfade started.
    fading: Vec<Sink>,
    queue: Vec<i64>,
    /// Queue in its original order, restored when shuffle is turned off.
    original: Vec<i64>,
    index: usize,
    /// Track already appended to the current sink after this one (gapless).
    preloaded: Option<(i64, Arc<FadeCtl>)>,
    duration: Duration,
    playing: bool,
    counted: bool,
    shuffle: bool,
    repeat: Repeat,
    volume: f32,
    gain_db: Option<f32>,
    /// Queue length when Autoplay last added songs (so it adds once per end of queue).
    autoplay_at: usize,
    /// The AutoMix plan for (playing song, next song), worked out once.
    mix: Option<(i64, i64, Option<crate::analysis::MixPlan>)>,
    queue_version: u64,
    error: Option<String>,
    last_emit: Instant,
    last_save: Instant,
    /// Position restored from the last session, applied when playback starts.
    pending_pos: Option<Duration>,
    /// Watchdog: last position seen and when it last changed.
    last_pos: Duration,
    last_move: Instant,
    recoveries: u32,
    speed: Arc<Speed>,
    stereo: Arc<StereoCtl>,
    analyzer: Arc<Analyzer>,
    fx: Arc<Effects>,
    correction: Arc<Correction>,
    sleep_at: Option<Instant>,
    stop_after: bool,
    /// The current song plays as DoP: nothing may change its samples.
    dop_now: bool,
    /// Casting: songs play on this device instead (see cast.rs).
    remote: Option<RemoteCtl>,
    /// A song is loaded on the device.
    remote_loaded: bool,
    last_default_check: Instant,
}

/// Shuffles whole groups (albums or folders), keeping the songs of each group in
/// their order. The current song's group comes first, from the current song on;
/// the songs before it in that group go to the very end.
fn shuffle_groups(queue: &[i64], at: usize, keys: &std::collections::HashMap<i64, String>) -> Vec<i64> {
    let key = |id: &i64| keys.get(id).cloned().unwrap_or_else(|| format!("#{id}"));
    let mut order: Vec<String> = Vec::new();
    let mut groups: std::collections::HashMap<String, Vec<i64>> = std::collections::HashMap::new();
    for id in queue {
        let k = key(id);
        groups
            .entry(k.clone())
            .or_insert_with(|| {
                order.push(k);
                Vec::new()
            })
            .push(*id);
    }
    let current = queue[at];
    let cur_key = key(&current);
    let own = groups.remove(&cur_key).unwrap_or_default();
    let split = own.iter().position(|&x| x == current).unwrap_or(0);
    order.retain(|k| *k != cur_key);
    fastrand::shuffle(&mut order);
    let mut out = own[split..].to_vec();
    for k in &order {
        out.extend(&groups[k]);
    }
    out.extend(&own[..split]);
    out
}

/// Files this long are continued where they were left (audiobooks, podcasts, DJ mixes).
const LONG_FILE: Duration = Duration::from_secs(20 * 60);
/// How often to look whether the system's output device changed.
const DEFAULT_CHECK: Duration = Duration::from_secs(2);
/// The sleep timer fades out over this long before pausing.
const SLEEP_FADE: Duration = Duration::from_secs(10);

fn open_decoder(src: &crate::db::TrackSource) -> Result<AudioFile, String> {
    // Never let a malformed file take down the audio thread.
    std::panic::catch_unwind(|| src.open())
        .unwrap_or_else(|_| Err("decoder crashed".into()))
        .map_err(|e| format!("{}: {e}", src.file))
}

/// What a sink plays: the normal chain, or the bit-exact DoP path.
type Chain = Box<dyn Source<Item = f32> + Send>;

impl Engine {
    fn new(
        db: Arc<Db>,
        eq: Arc<Equalizer>,
        shared: Arc<Mutex<Shared>>,
        emit: Box<dyn Fn(&PlayerState) + Send>,
        volume: f32,
        audio: AudioSettings,
        analyzer: Arc<Analyzer>,
        fx: Arc<Effects>,
        correction: Arc<Correction>,
    ) -> Self {
        let speed = Arc::new(Speed::default());
        speed.set(audio.speed);
        let stereo = Arc::new(StereoCtl::default());
        stereo.set(audio.balance, audio.mono, audio.crossfeed);
        Engine {
            db,
            eq,
            shared,
            emit,
            audio,
            out: None,
            cur: None,
            fading: vec![],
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
            gain_db: None,
            autoplay_at: 0,
            mix: None,
            queue_version: 0,
            error: None,
            last_emit: Instant::now(),
            last_save: Instant::now(),
            pending_pos: None,
            last_pos: Duration::ZERO,
            last_move: Instant::now(),
            recoveries: 0,
            speed,
            stereo,
            analyzer,
            fx,
            correction,
            sleep_at: None,
            stop_after: false,
            dop_now: false,
            remote: None,
            remote_loaded: false,
            last_default_check: Instant::now(),
        }
    }

    fn gain(&self) -> f32 {
        // Perceptual curve: the slider feels linear to the ear.
        self.volume * self.volume
    }

    /// Sets the output volume, scaled by `factor` (the sleep timer's fade).
    fn apply_volume(&self, factor: f32) {
        let g = if self.dop_now {
            1.0
        } else {
            self.gain() * factor
        };
        if let Some(c) = &self.cur {
            c.sink.set_volume(g);
        }
        for s in &self.fading {
            s.set_volume(g);
        }
    }

    fn position(&self) -> Duration {
        if let Some(r) = &self.remote {
            if !self.remote_loaded {
                return self.pending_pos.unwrap_or_default();
            }
            return Duration::from_millis(r.status.lock().position_ms);
        }
        match &self.cur {
            Some(c) if !c.sink.empty() => c.ctl.clock.position(),
            _ => self.pending_pos.unwrap_or_default(),
        }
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
            output_device: self.out.as_ref().map(|o| o.device.clone()),
            exclusive: self.out.as_ref().map(|o| o.exclusive).unwrap_or(false),
            gain_db: self.gain_db,
            queue_version: self.queue_version,
            speed: self.speed.get(),
            dop: self.dop_now,
            sleep_ms: self
                .sleep_at
                .map(|t| t.saturating_duration_since(Instant::now()).as_millis() as u64),
            stop_after: self.stop_after,
            error: self.error.clone(),
            casting: self.remote.as_ref().map(|r| r.name.clone()),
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

    // ------------------------------------------------------------ resume

    fn restore(&mut self, r: Resume) {
        if r.queue.is_empty() {
            return;
        }
        self.index = r.index.min(r.queue.len() - 1);
        self.original = if r.original.is_empty() {
            r.queue.clone()
        } else {
            r.original
        };
        self.queue = r.queue;
        self.shuffle = r.shuffle;
        self.repeat = r.repeat;
        self.pending_pos = Some(Duration::from_millis(r.position_ms));
        self.duration = self.db_duration(self.queue[self.index]);
        self.queue_version += 1;
        self.publish();
    }

    fn save(&mut self) {
        let r = Resume {
            queue: self.queue.clone(),
            original: self.original.clone(),
            index: self.index,
            position_ms: self.position().as_millis() as u64,
            shuffle: self.shuffle,
            repeat: self.repeat,
        };
        if let Ok(json) = serde_json::to_string(&r) {
            let _ = self.db.set_setting("resume", &json);
        }
        // Remember the place in a long file; forget it near the start or the end.
        if self.audio.remember_long && self.duration >= LONG_FILE {
            if let Some(&id) = self.queue.get(self.index) {
                let pos = self.position();
                let keep =
                    pos > Duration::from_secs(30) && pos + Duration::from_secs(60) < self.duration;
                let _ = self
                    .db
                    .set_bookmark(id, keep.then_some(pos.as_millis() as i64));
            }
        }
        self.last_save = Instant::now();
    }

    fn queue_changed(&mut self) {
        self.queue_version += 1;
        self.save();
    }

    fn shuffle_keep_current(&mut self) {
        if self.queue.is_empty() {
            return;
        }
        let at = self.index.min(self.queue.len() - 1);
        if self.audio.shuffle_by == ShuffleBy::Songs {
            let current = self.queue.remove(at);
            fastrand::shuffle(&mut self.queue);
            self.queue.insert(0, current);
        } else {
            self.queue = shuffle_groups(
                &self.queue,
                at,
                &self.db.group_keys(&self.queue, self.audio.shuffle_by == ShuffleBy::Folders),
            );
        }
        self.index = 0;
    }

    // ------------------------------------------------------------ sources

    /// ReplayGain for `queue[index]`, as a linear factor and in dB.
    fn replaygain(&self, index: usize) -> (f32, Option<f32>) {
        if self.audio.replaygain == RgMode::Off {
            return (1.0, None);
        }
        let Some(&id) = self.queue.get(index) else {
            return (1.0, None);
        };
        let Some((tg, tp, ag, ap)) = self.db.replaygain(id) else {
            return (1.0, None);
        };
        if self.audio.replaygain == RgMode::Peak {
            // Raise the song until its loudest sample is just under full scale (at most +12 dB).
            let Some(p) = tp.filter(|p| *p > 0.0) else { return (1.0, None) };
            let lin = (0.98 / p as f32).min(4.0);
            return (lin, Some(20.0 * lin.log10()));
        }
        let album = match self.audio.replaygain {
            RgMode::Album => true,
            RgMode::Track | RgMode::Off | RgMode::Peak => false,
            RgMode::Auto => {
                // Playing an album in order: a neighbour in the queue is the same album.
                let album_of = |i: usize| {
                    self.queue
                        .get(i)
                        .and_then(|&x| self.db.album_pos(x))
                        .map(|a| a.0)
                };
                let me = album_of(index);
                me.is_some()
                    && !self.shuffle
                    && (index.checked_sub(1).map(album_of) == Some(me) || album_of(index + 1) == me)
            }
        };
        let (g, p) = if album {
            (ag.or(tg), ap.or(tp))
        } else {
            (tg.or(ag), tp.or(ap))
        };
        let Some(g) = g else { return (1.0, None) };
        let db = g as f32 + self.audio.rg_preamp;
        let mut lin = 10f32.powf(db / 20.0);
        // Never let the gain push the loudest sample over full scale.
        if let Some(p) = p.filter(|p| *p > 0.0) {
            lin = lin.min(1.0 / p as f32);
        }
        (lin, Some(20.0 * lin.log10()))
    }

    fn make_source(
        &self,
        index: usize,
        new_chain: bool,
        fade_in_secs: f32,
    ) -> Result<(Chain, Arc<FadeCtl>, Option<f32>, bool), String> {
        let id = *self.queue.get(index).ok_or("no such track")?;
        let src = self
            .db
            .track_source(id)
            .map_err(|e| e.to_string())?
            .ok_or("Track not found")?;
        if self.wants_dop(&src) {
            // Bit-exact: the clock counts frames (speed fixed at 1), the gain is 1,
            // and no EQ, stereo stage, fade or spectrum touches the samples.
            let dec =
                std::panic::catch_unwind(|| AudioFile::open_dop(std::path::Path::new(&src.file)))
                    .unwrap_or_else(|_| Err("decoder crashed".into()))
                    .map_err(|e| format!("{}: {e}", src.file))?;
            let clock = Arc::new(Clock::default());
            let dec = Tempo::new(dec, Arc::new(Speed::default()), clock.clone());
            let (s, ctl) = shaped(dec, 1.0, 0, clock);
            return Ok((Box::new(s), ctl, None, true));
        }
        let dec = open_decoder(&src)?;
        let clock = Arc::new(Clock::default());
        // Optional stages are boxed, so each song gets only the ones it needs.
        type Boxed = Box<dyn Source<Item = f32> + Send>;
        let mut s: Boxed = Box::new(dec);
        if self.audio.downmix && s.channels() > 2 {
            s = Box::new(Downmix::new(s));
        }
        if self.audio.trim_silence {
            s = Box::new(TrimSilence::new(s));
        }
        let mut s: Boxed = Box::new(Pitch::new(Tempo::new(s, self.speed.clone(), clock.clone()), self.fx.clone()));
        if let Some(rate) = self.audio.output_rate.filter(|r| *r != s.sample_rate()) {
            s = Box::new(Resample::new(s, rate)?);
        }
        let rate = s.sample_rate();
        let eqd = if new_chain {
            self.correction.wrap_new_chain(self.eq.wrap_new_chain(s))
        } else {
            self.correction.wrap(self.eq.wrap(s))
        };
        let st = Stereo::new(FxSource::new(eqd, self.fx.clone()), self.stereo.clone());
        let (gain, gain_db) = self.replaygain(index);
        let (s, ctl) = shaped(st, gain, (fade_in_secs * rate as f32) as u64, clock);
        let s = Tap::new(s, self.analyzer.clone());
        let s: Box<dyn Source<Item = f32> + Send> = match self.speakers() {
            n if n > 2 => Box::new(crate::fx::Upmix::new(s, n)),
            _ => Box::new(s),
        };
        Ok((s, ctl, gain_db, false))
    }

    fn playing_dsd(&self) -> bool {
        self.queue
            .get(self.index)
            .and_then(|id| self.db.track_source(*id).ok().flatten())
            .map(|src| crate::decoder::is_dsd(std::path::Path::new(&src.file)))
            .unwrap_or(false)
    }

    /// Channels to open the output with: 6 or 8 when upmixing, else 2.
    /// Exclusive mode stays stereo.
    fn speakers(&self) -> u16 {
        match self.audio.upmix {
            6 | 8 if !self.audio.exclusive => self.audio.upmix,
            _ => 2,
        }
    }

    fn wants_dop(&self, src: &crate::db::TrackSource) -> bool {
        // DoP needs a plain stereo output.
        self.speakers() == 2
            && self.audio.dop
            && src.range.is_none()
            && crate::decoder::is_dsd(std::path::Path::new(&src.file))
    }

    fn is_dop(&self, index: usize) -> bool {
        self.audio.dop
            && self
                .queue
                .get(index)
                .and_then(|id| self.db.track_source(*id).ok().flatten())
                .map(|src| self.wants_dop(&src))
                .unwrap_or(false)
    }

    /// The sink volume: the volume slider, except for DoP, which must reach the DAC unchanged.
    fn sink_gain(&self) -> f32 {
        if self.dop_now {
            1.0
        } else {
            self.gain()
        }
    }

    fn ensure_output(&mut self, rate: u32) -> Result<(), String> {
        let want = if self.dop_now { 2 } else { self.speakers() };
        let ok = matches!(&self.out, Some(o) if o.rate == rate && o.wanted == want && o.alive());
        if !ok {
            self.drop_sinks();
            self.out = None;
            self.out = Some(Output::open(
                self.audio.device.as_deref(),
                rate,
                self.audio.exclusive,
                want,
            )?);
        }
        Ok(())
    }

    fn drop_sinks(&mut self) {
        if let Some(c) = self.cur.take() {
            c.sink.stop();
        }
        for s in self.fading.drain(..) {
            s.stop();
        }
        self.preloaded = None;
    }

    /// Starts playing `queue[index]`, from `at` or the beginning.
    fn start_at(&mut self, index: usize, at: Option<Duration>) {
        // A long file continues where it was left.
        let at = at.or_else(|| {
            let id = *self.queue.get(index)?;
            self.audio
                .remember_long
                .then(|| {
                    self.db
                        .bookmark(id, LONG_FILE.as_millis() as i64)
                        .ok()
                        .flatten()
                })
                .flatten()
                .map(|ms| Duration::from_millis(ms as u64))
        });
        // Skip unreadable files, but never loop forever.
        let mut i = index;
        for _ in 0..self.queue.len().min(50) {
            if i >= self.queue.len() {
                break;
            }
            match self.load(i, at) {
                Ok(()) => {
                    self.index = i;
                    self.error = None;
                    self.pending_pos = None;
                    self.last_pos = at.unwrap_or_default();
                    self.last_move = Instant::now();
                    self.save();
                    self.publish();
                    return;
                }
                Err(e) => {
                    log::warn!("cannot play {}: {e}", self.queue[i]);
                    self.error = Some(e);
                    i += 1;
                }
            }
        }
        self.stop();
    }

    fn start(&mut self, index: usize) {
        self.start_at(index, None);
    }

    fn load(&mut self, index: usize, at: Option<Duration>) -> Result<(), String> {
        if let Some(r) = self.remote.clone() {
            // Casting: the device fetches and plays the song.
            let id = self.queue[index];
            self.drop_sinks();
            self.dop_now = false;
            self.duration = self.db_duration(id);
            {
                let mut st = r.status.lock();
                st.ended = false;
                st.error = None;
                st.position_ms = at.unwrap_or_default().as_millis() as u64;
            }
            r.send(RemoteCmd::Load { track_id: id, at_ms: at.unwrap_or_default().as_millis() as u64, play: true });
            self.remote_loaded = true;
            self.gain_db = None;
            self.playing = true;
            self.counted = false;
            return Ok(());
        }
        let (src, ctl, gain_db, dop) = self.make_source(index, true, 0.0)?;
        self.dop_now = dop;
        self.duration = src
            .total_duration()
            .unwrap_or_else(|| self.db_duration(self.queue[index]));
        self.ensure_output(src.sample_rate())?;
        self.drop_sinks();
        let sink = self.out.as_ref().ok_or("no output")?.new_sink()?;
        sink.set_volume(self.sink_gain());
        sink.append(src);
        if let Some(at) = at.filter(|t| !t.is_zero()) {
            // Seek through the sink so its position reports the new place.
            if sink.try_seek(at).is_err() {
                log::warn!("couldn't continue at {at:?}");
            }
        }
        self.cur = Some(Current { sink, ctl });
        self.gain_db = gain_db;
        self.playing = true;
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
        if let Some(r) = &self.remote {
            r.send(RemoteCmd::Pause);
            self.remote_loaded = false;
        }
        self.drop_sinks();
        self.playing = false;
        self.publish();
    }

    /// Autoplay: when the last song in the queue plays, adds similar ones (radio.rs).
    fn top_up(&mut self) {
        if !crate::radio::AUTOPLAY.load(std::sync::atomic::Ordering::Relaxed)
            || self.repeat != Repeat::Off
            || self.queue.is_empty()
            || self.index + 1 < self.queue.len()
            || self.autoplay_at == self.queue.len()
        {
            return;
        }
        self.autoplay_at = self.queue.len();
        let more = crate::radio::autoplay(&self.db, &self.queue, 10);
        if more.is_empty() {
            return;
        }
        log::info!("autoplay: {} similar songs added", more.len());
        self.queue.extend(&more);
        self.original.extend(&more);
        self.autoplay_at = self.queue.len();
        self.queue_changed();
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

    /// The next song continues this one on its album (next track number), so it
    /// must stay gapless even with crossfade on.
    fn continues_album(&self, next: usize) -> bool {
        let (Some(&a), Some(&b)) = (self.queue.get(self.index), self.queue.get(next)) else {
            return false;
        };
        if a == b {
            return true; // repeat one
        }
        match (self.db.album_pos(a), self.db.album_pos(b)) {
            (Some((aa, ad, at)), Some((ba, bd, bt))) if aa == ba => match (at, bt) {
                (Some(at), Some(bt)) => {
                    (ad == bd && bt == at + 1)
                        || (bd.unwrap_or(1) == ad.unwrap_or(1) + 1 && bt == 1)
                }
                _ => true,
            },
            _ => false,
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

    /// Short fades around pause, resume and seek (not for DoP, which must stay untouched).
    fn fades(&self) -> bool {
        self.audio.fade_transport && !self.dop_now
    }

    /// Moves the current song's volume from one level to another over `ms`.
    fn ramp(&self, from: f32, to: f32, ms: u64) {
        let Some(c) = &self.cur else { return };
        let steps = (ms / 10).max(1);
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            c.sink.set_volume(from + (to - from) * t);
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn set_playing(&mut self, on: bool) {
        if let Some(r) = &self.remote {
            r.send(if on { RemoteCmd::Play } else { RemoteCmd::Pause });
            r.status.lock().playing = on;
            self.playing = on;
            return;
        }
        let fade = self.fades() && self.cur.as_ref().map(|c| !c.sink.empty()).unwrap_or(false);
        let g = self.sink_gain();
        if let Some(c) = &self.cur {
            if on {
                if fade {
                    c.sink.set_volume(0.0);
                    c.sink.play();
                    self.ramp(0.0, g, 120);
                } else {
                    c.sink.play();
                }
            } else {
                if fade {
                    self.ramp(g, 0.0, 120);
                }
                c.sink.pause();
                c.sink.set_volume(g);
            }
        }
        for s in &self.fading {
            if on {
                s.play();
            } else {
                s.pause();
            }
        }
        self.playing = on;
        self.last_move = Instant::now();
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
                self.pending_pos = None;
                self.queue_changed();
                self.start(self.index);
            }
            Cmd::Toggle => {
                let has_audio = if self.remote.is_some() {
                    self.remote_loaded
                } else {
                    self.cur.as_ref().map(|c| !c.sink.empty()).unwrap_or(false)
                };
                if self.playing {
                    self.set_playing(false);
                    self.save();
                } else if has_audio {
                    self.set_playing(true);
                } else if !self.queue.is_empty() {
                    let at = self.pending_pos.take();
                    self.start_at(self.index, at);
                    return;
                }
                self.publish();
            }
            Cmd::Next => {
                self.count_play_if_due();
                self.top_up();
                self.pending_pos = None;
                match self.next_index(true) {
                    Some(i) => self.start(i),
                    None => self.stop(),
                }
            }
            Cmd::Prev => {
                if self.position() > Duration::from_secs(3) || self.index == 0 {
                    self.seek(Duration::ZERO);
                } else {
                    self.pending_pos = None;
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
                if let Some(r) = &self.remote {
                    r.send(RemoteCmd::Volume(self.volume));
                }
                let g = self.sink_gain();
                if let Some(c) = &self.cur {
                    c.sink.set_volume(g);
                }
                for s in &self.fading {
                    s.set_volume(g);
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
                self.save();
                self.publish();
            }
            Cmd::JumpTo(i) => {
                if i < self.queue.len() {
                    self.pending_pos = None;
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
            Cmd::Move { from, to } => {
                if from < self.queue.len()
                    && to < self.queue.len()
                    && from != to
                    && from != self.index
                {
                    let id = self.queue.remove(from);
                    self.queue.insert(to, id);
                    // Keep pointing at the song that is playing.
                    if from < self.index && to >= self.index {
                        self.index -= 1;
                    } else if from > self.index && to <= self.index {
                        self.index += 1;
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
            Cmd::SetAudio(a) => {
                let reopen = a.device != self.audio.device
                    || a.exclusive != self.audio.exclusive
                    || a.upmix != self.audio.upmix
                    || (a.dop != self.audio.dop && self.playing_dsd());
                self.speed.set(a.speed);
                self.stereo.set(a.balance, a.mono, a.crossfeed);
                self.audio = a;
                if reopen {
                    self.reopen_here();
                }
                self.publish();
            }
            Cmd::Save => self.save(),
            Cmd::SetRemote(remote) => self.set_remote(remote),
            Cmd::Sleep(secs) => {
                self.sleep_at = secs.map(|s| Instant::now() + Duration::from_secs(s));
                if secs.is_none() {
                    self.apply_volume(1.0);
                }
                self.publish();
            }
            Cmd::FxChanged => {
                self.speed.set_pitch(self.fx.settings().pitch_ratio());
            }
            Cmd::StopAfter(on) => {
                self.stop_after = on;
                // The next song may already be queued up for a gapless start: take it back.
                if on && self.preloaded.is_some() && self.playing {
                    let pos = self.position();
                    self.start_at(self.index, Some(pos));
                }
                self.publish();
            }
        }
    }

    /// Reopens the output (new device or mode, or the old one failed) and continues
    /// the current song from the same position.
    /// Starts or ends casting, carrying on from the same place.
    fn set_remote(&mut self, remote: Option<RemoteCtl>) {
        let pos = self.position();
        let was_playing = self.playing;
        if let Some(old) = self.remote.take() {
            old.send(RemoteCmd::Stop);
        }
        self.drop_sinks();
        self.remote_loaded = false;
        if let Some(r) = &remote {
            r.send(RemoteCmd::Volume(self.volume));
        }
        self.remote = remote;
        self.error = None;
        if !self.queue.is_empty() && was_playing {
            self.start_at(self.index, Some(pos));
        } else {
            self.playing = false;
            self.pending_pos = Some(pos);
            self.publish();
        }
    }

    /// While casting: follow the device, and go on to the next song when one ends.
    fn remote_tick(&mut self) {
        let Some(r) = self.remote.clone() else { return };
        let (ended, error, playing, closed) = {
            let mut st = r.status.lock();
            let e = (st.ended, st.error.take(), st.playing, st.closed);
            st.ended = false;
            e
        };
        if let Some(e) = error {
            self.error = Some(e);
        }
        if closed {
            // Back to this computer, paused where the device was.
            let pos = self.position();
            self.remote = None;
            self.remote_loaded = false;
            self.playing = false;
            self.pending_pos = Some(pos);
            self.save();
            self.publish();
            return;
        }
        if !self.remote_loaded {
            return;
        }
        // Paused or played from the device itself (or a phone).
        if playing != self.playing && !ended {
            self.playing = playing;
            self.publish();
        }
        if !self.playing && !ended {
            return;
        }
        self.count_play_if_due();
        if ended {
            self.remote_loaded = false;
            if self.stop_after {
                self.stop_after = false;
                self.playing = false;
                if let Some(next) = self.next_index(false) {
                    self.index = next;
                    self.duration = self.db_duration(self.queue[next]);
                }
                self.pending_pos = Some(Duration::ZERO);
                self.save();
                self.publish();
                return;
            }
            match self.next_index(false) {
                Some(i) => self.start(i),
                None => {
                    self.playing = false;
                    self.pending_pos = None;
                    self.save();
                    self.publish();
                }
            }
            return;
        }
        if self.last_save.elapsed() >= SAVE_EVERY {
            self.save();
        }
        if self.last_emit.elapsed() >= EMIT_EVERY {
            self.publish();
        }
    }

    fn reopen_here(&mut self) {
        if self.remote.is_some() {
            return;
        }
        let pos = self.position();
        let was_playing = self.playing;
        self.drop_sinks();
        self.out = None;
        if self.queue.is_empty() {
            return;
        }
        if was_playing {
            self.start_at(self.index, Some(pos));
        } else {
            self.pending_pos = Some(pos);
        }
    }

    fn seek(&mut self, to: Duration) {
        if let Some(r) = &self.remote {
            if self.remote_loaded {
                r.send(RemoteCmd::Seek(to.as_millis() as u64));
                r.status.lock().position_ms = to.as_millis() as u64;
            } else {
                self.pending_pos = Some(to);
            }
            self.publish();
            return;
        }
        // A seek ends any crossfade still in progress.
        for s in self.fading.drain(..) {
            s.stop();
        }
        let fade = self.fades() && self.playing;
        let g = self.sink_gain();
        if fade {
            self.ramp(g, 0.0, 60);
        }
        match &self.cur {
            Some(c) if !c.sink.empty() => {
                if c.sink.try_seek(to).is_err() {
                    log::warn!("seek failed");
                }
            }
            _ => self.pending_pos = Some(to),
        }
        if fade {
            self.ramp(0.0, g, 60);
        }
        self.last_pos = to;
        self.last_move = Instant::now();
        self.publish();
    }

    fn sink_len(&self) -> usize {
        self.cur.as_ref().map(|c| c.sink.len()).unwrap_or(0)
    }

    fn tick(&mut self) {
        // Drop songs that finished fading out.
        self.fading.retain(|s| !s.empty());
        // Autoplay waits for the second half of the last song (an AutoMix
        // transition can start no earlier), so "Clear" really empties Up next.
        if self.playing {
            let pos = self.position();
            if self.duration.is_zero() || pos * 2 >= self.duration || pos + Duration::from_secs(60) >= self.duration {
                self.top_up();
            }
        }

        // Sleep timer: fade out over the last seconds, then pause.
        if let Some(at) = self.sleep_at {
            let left = at.saturating_duration_since(Instant::now());
            if left.is_zero() {
                self.sleep_at = None;
                if self.playing {
                    self.set_playing(false);
                }
                self.apply_volume(1.0);
                self.save();
                self.publish();
                return;
            }
            if left < SLEEP_FADE && self.playing {
                self.apply_volume(left.as_secs_f32() / SLEEP_FADE.as_secs_f32());
            }
        }

        if self.remote.is_some() {
            self.remote_tick();
            return;
        }
        if self.cur.is_none() || !self.playing {
            return;
        }

        // Gapless hand-over: the preloaded source is now the current one.
        if let Some((pre, ctl)) = self.preloaded.clone() {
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
                if let Some(c) = &mut self.cur {
                    c.ctl = ctl;
                }
                self.counted = false;
                self.duration = self.db_duration(pre);
                self.gain_db = self.replaygain(self.index).1;
                self.save();
                self.publish();
                return;
            }
        }

        self.count_play_if_due();
        let pos = self.position();

        // Near the end: crossfade to an unrelated song, or preload for gapless.
        if self.preloaded.is_none()
            && !self.stop_after
            && self.sink_len() > 0
            && self.duration > Duration::ZERO
        {
            if let Some(next) = self.next_index(false) {
                if let Some(plan) = self.automix(next) {
                    if pos >= Duration::from_secs_f32(plan.at_ms / 1000.0) {
                        let from = Duration::from_secs_f32(plan.next_from_ms / 1000.0);
                        self.crossfade_to(next, plan.secs, from);
                        return;
                    }
                } else {
                    let cf = self
                        .audio
                        .crossfade
                        .clamp(0.0, 12.0)
                        .min(self.duration.as_secs_f32() / 3.0);
                    // DoP can't be faded: those songs change over without crossfade.
                    if cf > 0.5 && !self.continues_album(next) && !self.dop_now && !self.is_dop(next) {
                        if pos + Duration::from_secs_f32(cf) >= self.duration {
                            self.crossfade_to(next, cf, Duration::ZERO);
                            return;
                        }
                    } else if pos + PRELOAD_BEFORE_END >= self.duration {
                        self.preload(next);
                    }
                }
            }
        }

        // Track ended without a preloaded successor.
        if self.preloaded.is_none() && self.sink_len() == 0 {
            if self.stop_after {
                // Stop after this song: wait, paused, at the start of the next one.
                self.count_play_if_due();
                self.stop_after = false;
                self.drop_sinks();
                self.playing = false;
                if let Some(next) = self.next_index(false) {
                    self.index = next;
                    self.duration = self.db_duration(self.queue[next]);
                }
                self.pending_pos = Some(Duration::ZERO);
                self.save();
                self.publish();
                return;
            }
            match self.next_index(false) {
                Some(i) => self.start(i),
                None => {
                    self.playing = false;
                    self.pending_pos = None;
                    self.save();
                    self.publish();
                }
            }
            return;
        }

        // Following the system output: when it changes (AirPlay speakers chosen in
        // Control Center, headphones plugged in or connected), move there.
        if self.audio.device.is_none() && self.last_default_check.elapsed() >= DEFAULT_CHECK {
            self.last_default_check = Instant::now();
            if let (Some(out), Some(now)) = (&self.out, crate::output::default_device_name()) {
                if !out.exclusive && out.device != now {
                    log::info!("system output changed to {now}");
                    self.reopen_here();
                    return;
                }
            }
        }

        // Watchdog: the device stopped (unplugged, taken over by another app).
        let dead = self.out.as_ref().map(|o| !o.alive()).unwrap_or(false);
        if pos != self.last_pos {
            self.last_pos = pos;
            self.last_move = Instant::now();
            self.recoveries = 0;
        } else if (dead || self.last_move.elapsed() > STALL) && self.recoveries < 3 {
            log::warn!("audio output stalled, reopening it");
            self.recoveries += 1;
            self.last_move = Instant::now();
            self.reopen_here();
            return;
        }

        if self.last_save.elapsed() >= SAVE_EVERY {
            self.save();
        }
        if self.last_emit.elapsed() >= EMIT_EVERY {
            self.publish();
        }
    }

    fn preload(&mut self, next: usize) {
        let Ok((src, ctl, _, dop)) = self.make_source(next, false, 0.0) else {
            return;
        };
        // DoP and PCM never share a sink: their volumes differ.
        if dop != self.dop_now {
            return;
        }
        let (Some(out), Some(cur)) = (&self.out, &self.cur) else {
            return;
        };
        // Only gapless when no device reconfiguration is needed; otherwise the
        // next track starts fresh (at its own sample rate) when this one ends.
        if src.sample_rate() == out.rate {
            // A pause between songs, except where an album continues.
            if self.audio.gap_ms > 0 && !self.continues_album(next) {
                let gap = rodio::source::Zero::<f32>::new(src.channels(), src.sample_rate())
                    .take_duration(Duration::from_millis(self.audio.gap_ms as u64));
                cur.sink.append(gap);
            }
            cur.sink.append(src);
            self.preloaded = Some((self.queue[next], ctl));
        }
    }

    /// The AutoMix plan into `queue[next]`, when AutoMix is on, both songs
    /// were analyzed, and they don't simply continue an album.
    fn automix(&mut self, next: usize) -> Option<crate::analysis::MixPlan> {
        if !self.audio.automix || self.dop_now || self.remote.is_some() {
            return None;
        }
        let (a, b) = (*self.queue.get(self.index)?, *self.queue.get(next)?);
        if let Some((x, y, plan)) = self.mix {
            if (x, y) == (a, b) {
                return plan;
            }
        }
        let plan = (!self.continues_album(next) && !self.is_dop(next))
            .then(|| {
                let (sa, sb) = (crate::analysis::load(&self.db, a)?, crate::analysis::load(&self.db, b)?);
                let lb = self.db_duration(b).as_millis() as f32;
                crate::analysis::mix_plan(&sa, self.duration.as_millis() as f32, &sb, lb)
            })
            .flatten();
        self.mix = Some((a, b, plan));
        plan
    }

    fn crossfade_to(&mut self, next: usize, secs: f32, from: Duration) {
        let Ok((mut src, ctl, gain_db, _)) = self.make_source(next, true, secs) else {
            // Unreadable: let the normal end-of-track path skip it.
            self.preload(next);
            return;
        };
        let Some(out) = &self.out else { return };
        let Ok(sink) = out.new_sink() else { return };
        sink.set_volume(self.gain());
        // AutoMix starts the next song on a beat, past its silence; the fade-in stays.
        if !from.is_zero() && src.try_seek(from).is_err() {
            log::warn!("couldn't start the next song at {from:?}");
        }
        sink.append(src);
        self.count_play_if_due();
        if let Some(old) = self.cur.take() {
            old.ctl
                .fade_out_ms
                .store((secs * 1000.0) as u64, Ordering::Relaxed);
            self.fading.push(old.sink);
        }
        self.cur = Some(Current { sink, ctl });
        self.index = next;
        self.counted = false;
        self.duration = self.db_duration(self.queue[next]);
        self.gain_db = gain_db;
        self.last_pos = from;
        self.last_move = Instant::now();
        self.save();
        self.publish();
    }
}

#[cfg(test)]
mod dop_tests {
    use super::*;
    use rodio::buffer::SamplesBuffer;

    /// The DoP path (clock at speed 1, gain 1, no fades) must not change a single bit.
    #[test]
    fn dop_path_is_bit_exact() {
        // Words with DoP markers, as the decoder makes them (24-bit integers ÷ 2²³).
        let words: Vec<f32> = (0..20_000u32)
            .map(|i| {
                let marker: i32 = if (i / 2) % 2 == 0 { 0x05 } else { 0xFA };
                let raw = marker << 16 | (i.wrapping_mul(2_654_435_761) & 0xFFFF) as i32;
                let v = if raw & 0x80_0000 != 0 {
                    raw - 0x100_0000
                } else {
                    raw
                };
                v as f32 / 8_388_608.0
            })
            .collect();
        let clock = Arc::new(Clock::default());
        let tempo = Tempo::new(
            SamplesBuffer::new(2, 176_400, words.clone()),
            Arc::new(Speed::default()),
            clock.clone(),
        );
        let (s, _) = shaped(tempo, 1.0, 0, clock);
        let out: Vec<f32> = s.collect();
        assert!(out == words);
    }
}

#[cfg(test)]
mod shuffle_tests {
    use super::*;

    #[test]
    fn albums_stay_in_order() {
        // Albums a (1,2,3), b (4,5), c (6); playing 2.
        let keys = [(1, "a"), (2, "a"), (3, "a"), (4, "b"), (5, "b"), (6, "c")]
            .into_iter()
            .map(|(i, k)| (i, k.to_string()))
            .collect();
        for _ in 0..20 {
            let q = shuffle_groups(&[1, 2, 3, 4, 5, 6], 1, &keys);
            assert_eq!(q.len(), 6);
            assert_eq!(&q[..2], &[2, 3]);
            assert_eq!(q[5], 1);
            let b = q.iter().position(|&x| x == 4).unwrap();
            assert_eq!(q[b + 1], 5);
        }
    }

    #[test]
    fn casting_follows_the_queue() {
        let dir = std::env::temp_dir().join(format!("yorify-remote-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = Arc::new(Db::open(&dir.join("t.db")).unwrap());
        {
            let c = db.conn.lock();
            for id in 1..=3 {
                c.execute(
                    "INSERT INTO tracks (id, path, mtime, size, title, artist, album, duration_ms, album_id, added_at)
                     VALUES (?1, ?2, 0, 0, 'T', 'A', 'Al', 60000, 1, 0)",
                    rusqlite::params![id, format!("/nowhere/{id}.flac")],
                )
                .unwrap();
            }
        }
        let player = Player::spawn(db.clone(), crate::eq::Equalizer::new(Default::default()), 0.5, AudioSettings::default(), None, |_| {});
        let (tx, rx) = std::sync::mpsc::channel();
        let status = Arc::new(parking_lot::Mutex::new(RemoteStatus::default()));
        player.send(Cmd::SetRemote(Some(RemoteCtl { tx, status: status.clone(), name: "TV".into() })));
        let next = || rx.recv_timeout(Duration::from_secs(5)).expect("a command for the device");
        assert!(matches!(next(), RemoteCmd::Volume(v) if (v - 0.5).abs() < 1e-6));

        // The files don't exist here: the device fetches them, so nothing is decoded.
        player.send(Cmd::PlayQueue { ids: vec![1, 2, 3], start: 0, shuffle: false });
        assert!(matches!(next(), RemoteCmd::Load { track_id: 1, at_ms: 0, play: true }));
        // The device played most of the song, then reported it finished.
        status.lock().position_ms = 40_000;
        status.lock().playing = true;
        std::thread::sleep(Duration::from_millis(300));
        status.lock().ended = true;
        assert!(matches!(next(), RemoteCmd::Load { track_id: 2, .. }));
        let shared = player.shared.clone();
        let until = Instant::now() + Duration::from_secs(5);
        while shared.lock().state.track_id != Some(2) {
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(shared.lock().state.casting.as_deref(), Some("TV"));
        // Song 1 counts as played.
        let plays: i64 = db.conn.lock().query_row("SELECT COUNT(*) FROM plays WHERE track_id = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(plays, 1);

        player.send(Cmd::Next);
        assert!(matches!(next(), RemoteCmd::Load { track_id: 3, .. }));
        status.lock().playing = true;
        player.send(Cmd::Toggle);
        assert!(matches!(next(), RemoteCmd::Pause));
        player.send(Cmd::Seek(12_000));
        assert!(matches!(next(), RemoteCmd::Seek(12_000)));
        player.send(Cmd::Volume(0.25));
        assert!(matches!(next(), RemoteCmd::Volume(v) if (v - 0.25).abs() < 1e-6));

        // Back to this computer: the device is let go, the place is kept.
        player.send(Cmd::SetRemote(None));
        assert!(matches!(next(), RemoteCmd::Stop));
        let until = Instant::now() + Duration::from_secs(5);
        while shared.lock().state.casting.is_some() {
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(20));
        }
        let st = shared.lock().state.clone();
        assert_eq!((st.track_id, st.playing, st.position_ms), (Some(3), false, 12_000));
        drop(player);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
