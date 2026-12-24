//! Audio output: device selection, sample-rate matching and, on Windows, WASAPI
//! exclusive mode.
//!
//! Every output exposes the same thing: sinks that play into one mixer, so a
//! crossfade can play two tracks at once on any backend.

use rodio::cpal::traits::{DeviceTrait, HostTrait};
use rodio::{cpal, OutputStream, OutputStreamHandle, Sink};

pub struct Output {
    backend: Backend,
    /// Sample rate the device runs at.
    pub rate: u32,
    /// Name of the device actually opened.
    pub device: String,
    pub exclusive: bool,
    /// Channels asked for (2, or 6/8 to upmix); the device may have fewer.
    pub wanted: u16,
}

enum Backend {
    Shared {
        _stream: OutputStream,
        handle: OutputStreamHandle,
    },
    #[cfg(target_os = "windows")]
    Exclusive(exclusive::Exclusive),
}

/// Names of the output devices, as the system shows them.
pub fn list_devices() -> Vec<String> {
    let host = cpal::default_host();
    let mut names: Vec<String> = host
        .output_devices()
        .map(|it| it.filter_map(|d| d.name().ok()).collect())
        .unwrap_or_default();
    names.dedup();
    names
}

pub fn default_device_name() -> Option<String> {
    cpal::default_host()
        .default_output_device()
        .and_then(|d| d.name().ok())
}

fn find_device(name: Option<&str>) -> Option<cpal::Device> {
    let host = cpal::default_host();
    if let Some(name) = name {
        if let Some(d) = host
            .output_devices()
            .ok()
            .and_then(|mut it| it.find(|d| d.name().map(|n| n == name).unwrap_or(false)))
        {
            return Some(d);
        }
        log::warn!("output device {name:?} not found, using the default device");
    }
    host.default_output_device()
}

impl Output {
    /// Opens `device` (or the system default) at `rate` when the device supports it.
    /// With `exclusive` (Windows only) Yorify takes the device for itself; if that
    /// fails, it falls back to shared mode.
    pub fn open(device: Option<&str>, rate: u32, exclusive: bool, wanted: u16) -> Result<Output, String> {
        #[cfg(target_os = "windows")]
        if exclusive {
            match exclusive::Exclusive::open(device, rate) {
                Ok((ex, name)) => {
                    return Ok(Output {
                        backend: Backend::Exclusive(ex),
                        rate,
                        device: name,
                        exclusive: true,
                        wanted,
                    });
                }
                Err(e) => log::warn!("exclusive mode unavailable ({e}), using shared mode"),
            }
        }
        #[cfg(not(target_os = "windows"))]
        let _ = exclusive;

        let dev = find_device(device).ok_or("No audio output device found")?;
        let name = dev.name().unwrap_or_default();
        let native = dev.supported_output_configs().ok().and_then(|configs| {
            let mut matching: Vec<_> = configs
                .filter(|c| {
                    c.channels() >= 2
                        && c.min_sample_rate().0 <= rate
                        && c.max_sample_rate().0 >= rate
                })
                .collect();
            // Prefer the channels asked for (stereo unless upmixing), then float output.
            matching.sort_by_key(|c| {
                (
                    c.channels() != wanted,
                    // Upmixing: more speakers than asked beats stereo.
                    c.channels() < wanted,
                    c.sample_format() != cpal::SampleFormat::F32,
                )
            });
            matching
                .into_iter()
                .next()
                .map(|c| c.with_sample_rate(cpal::SampleRate(rate)))
        });
        let (stream, handle, actual) = match native {
            Some(cfg) => match OutputStream::try_from_device_config(&dev, cfg.clone()) {
                Ok((s, h)) => (s, h, cfg.sample_rate().0),
                Err(_) => fallback(&dev)?,
            },
            None => fallback(&dev)?,
        };
        Ok(Output {
            backend: Backend::Shared {
                _stream: stream,
                handle,
            },
            rate: actual,
            device: name,
            exclusive: false,
            wanted,
        })
    }

    pub fn new_sink(&self) -> Result<Sink, String> {
        match &self.backend {
            Backend::Shared { handle, .. } if self.wanted > 2 => {
                // Upmixing: keep every song on a frame boundary (see `Aligned`).
                let (sink, queue) = Sink::new_idle();
                handle
                    .play_raw(Aligned::new(queue, self.wanted))
                    .map_err(|e| e.to_string())?;
                Ok(sink)
            }
            Backend::Shared { handle, .. } => Sink::try_new(handle).map_err(|e| e.to_string()),
            #[cfg(target_os = "windows")]
            Backend::Exclusive(ex) => {
                let (sink, queue) = Sink::new_idle();
                ex.controller.add(queue);
                Ok(sink)
            }
        }
    }

    /// False once the device has stopped working (unplugged, taken by another app).
    pub fn alive(&self) -> bool {
        match &self.backend {
            Backend::Shared { .. } => true,
            #[cfg(target_os = "windows")]
            Backend::Exclusive(ex) => ex.alive(),
        }
    }
}

/// A sink's queue fills gaps with mono silence, and rodio's mixer counts those
/// samples as if they had the next song's channels. With stereo that never
/// shows, but with 5.1 or 7.1 a song could start partway through a frame, and
/// every channel would then land on the wrong speaker. This holds back the
/// first sample of each new song and pads with silence until a frame starts.
struct Aligned<S> {
    inner: S,
    channels: u16,
    pos: u16,
    last: u16,
    held: Option<f32>,
}

impl<S: rodio::Source<Item = f32>> Aligned<S> {
    fn new(inner: S, channels: u16) -> Self {
        Aligned {
            last: inner.channels(),
            inner,
            channels: channels.max(1),
            pos: 0,
            held: None,
        }
    }

    fn step(&mut self, v: f32) -> Option<f32> {
        self.pos = (self.pos + 1) % self.channels;
        Some(v)
    }
}

impl<S: rodio::Source<Item = f32>> Iterator for Aligned<S> {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if let Some(v) = self.held {
            if self.pos != 0 {
                return self.step(0.0);
            }
            self.held = None;
            return self.step(v);
        }
        let v = self.inner.next()?;
        let ch = self.inner.channels();
        if ch != self.last {
            self.last = ch;
            if ch == self.channels && self.pos != 0 {
                self.held = Some(v);
                return self.step(0.0);
            }
        }
        self.step(v)
    }
}

impl<S: rodio::Source<Item = f32>> rodio::Source for Aligned<S> {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        self.channels
    }
    fn sample_rate(&self) -> u32 {
        self.inner.sample_rate()
    }
    fn total_duration(&self) -> Option<std::time::Duration> {
        None
    }
}

fn fallback(device: &cpal::Device) -> Result<(OutputStream, OutputStreamHandle, u32), String> {
    let rate = device
        .default_output_config()
        .map(|c| c.sample_rate().0)
        .unwrap_or(0);
    let (s, h) = OutputStream::try_from_device(device).map_err(|e| e.to_string())?;
    Ok((s, h, rate))
}

/// WASAPI exclusive mode: Yorify owns the device, so the Windows mixer never
/// resamples or touches the audio. Samples come from a rodio mixer on a
/// dedicated render thread driven by the device's buffer events.
#[cfg(target_os = "windows")]
mod exclusive {
    use rodio::dynamic_mixer::{mixer, DynamicMixerController};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::sync_channel;
    use std::sync::Arc;
    use std::thread::JoinHandle;
    use std::time::Duration;
    use wasapi::{
        calculate_period_100ns, initialize_mta, DeviceEnumerator, Direction, SampleType,
        StreamMode, WaveFormat,
    };

    const CHANNELS: usize = 2;

    pub struct Exclusive {
        pub controller: Arc<DynamicMixerController<f32>>,
        stop: Arc<AtomicBool>,
        dead: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    #[derive(Clone, Copy)]
    enum Fmt {
        I32in24,
        I24,
        F32,
        I16,
    }

    impl Exclusive {
        pub fn open(device: Option<&str>, rate: u32) -> Result<(Exclusive, String), String> {
            let (controller, mut mix) = mixer::<f32>(CHANNELS as u16, rate);
            let stop = Arc::new(AtomicBool::new(false));
            let dead = Arc::new(AtomicBool::new(false));
            let (ready_tx, ready_rx) = sync_channel::<Result<String, String>>(1);
            let device = device.map(str::to_owned);
            let (stop2, dead2) = (stop.clone(), dead.clone());

            let thread = std::thread::Builder::new()
                .name("wasapi-exclusive".into())
                .spawn(move || {
                    let _ = initialize_mta();
                    let setup = (|| -> Result<_, String> {
                        let e = |x: wasapi::WasapiError| x.to_string();
                        let enumerator = DeviceEnumerator::new().map_err(e)?;
                        let dev = match &device {
                            Some(name) => enumerator
                                .get_device_collection(Direction::Render)
                                .and_then(|c| c.get_device_with_name(name))
                                .or_else(|_| enumerator.get_default_device(Direction::Render))
                                .map_err(e)?,
                            None => enumerator
                                .get_default_device(Direction::Render)
                                .map_err(e)?,
                        };
                        let name = dev.get_friendlyname().unwrap_or_default();
                        let mut client = dev.get_iaudioclient().map_err(e)?;
                        // Highest resolution first.
                        let candidates = [
                            (
                                Fmt::I32in24,
                                WaveFormat::new(
                                    32,
                                    24,
                                    SampleType::Int,
                                    rate as usize,
                                    CHANNELS,
                                    None,
                                ),
                            ),
                            (
                                Fmt::I24,
                                WaveFormat::new(
                                    24,
                                    24,
                                    SampleType::Int,
                                    rate as usize,
                                    CHANNELS,
                                    None,
                                ),
                            ),
                            (
                                Fmt::F32,
                                WaveFormat::new(
                                    32,
                                    32,
                                    SampleType::Float,
                                    rate as usize,
                                    CHANNELS,
                                    None,
                                ),
                            ),
                            (
                                Fmt::I16,
                                WaveFormat::new(
                                    16,
                                    16,
                                    SampleType::Int,
                                    rate as usize,
                                    CHANNELS,
                                    None,
                                ),
                            ),
                        ];
                        let (kind, format) = candidates
                            .into_iter()
                            .find_map(|(k, f)| {
                                client
                                    .is_supported_exclusive_with_quirks(&f)
                                    .ok()
                                    .map(|f| (k, f))
                            })
                            .ok_or_else(|| {
                                format!("the device can't play {rate} Hz in exclusive mode")
                            })?;
                        let (default_period, _) = client.get_device_period().map_err(e)?;
                        let period = client
                            .calculate_aligned_period_near(default_period, Some(128), &format)
                            .unwrap_or(default_period);
                        let mode = StreamMode::EventsExclusive { period_hns: period };
                        if client
                            .initialize_client(&format, Direction::Render, mode, None)
                            .is_err()
                        {
                            // Some drivers want a period aligned to their buffer size.
                            let frames = client.get_buffer_size().map_err(e)?;
                            let aligned = calculate_period_100ns(frames as i64, rate as i64);
                            client = dev.get_iaudioclient().map_err(e)?;
                            client
                                .initialize_client(
                                    &format,
                                    Direction::Render,
                                    StreamMode::EventsExclusive {
                                        period_hns: aligned,
                                    },
                                    None,
                                )
                                .map_err(e)?;
                        }
                        let event = client.set_get_eventhandle().map_err(e)?;
                        let render = client.get_audiorenderclient().map_err(e)?;
                        Ok((
                            name,
                            kind,
                            format.get_blockalign() as usize,
                            client,
                            event,
                            render,
                        ))
                    })();
                    let (name, kind, align, client, event, render) = match setup {
                        Ok(v) => v,
                        Err(err) => {
                            let _ = ready_tx.send(Err(err));
                            return;
                        }
                    };

                    let mut data = Vec::new();
                    let mut fill = |frames: usize, data: &mut Vec<u8>| {
                        data.clear();
                        data.reserve(frames * align);
                        for _ in 0..frames * CHANNELS {
                            let s = mix.next().unwrap_or(0.0).clamp(-1.0, 1.0);
                            match kind {
                                Fmt::I32in24 => {
                                    data.extend((((s * 8_388_607.0) as i32) << 8).to_le_bytes())
                                }
                                Fmt::I24 => {
                                    data.extend(&((s * 8_388_607.0) as i32).to_le_bytes()[..3])
                                }
                                Fmt::F32 => data.extend(s.to_le_bytes()),
                                Fmt::I16 => data.extend(((s * 32_767.0) as i16).to_le_bytes()),
                            }
                        }
                    };
                    let start = client
                        .get_available_space_in_frames()
                        .map(|n| {
                            fill(n as usize, &mut data);
                            render.write_to_device(&data, None)
                        })
                        .and_then(|r| r)
                        .and_then(|_| client.start_stream());
                    if let Err(err) = start {
                        let _ = ready_tx.send(Err(err.to_string()));
                        return;
                    }
                    let _ = ready_tx.send(Ok(name));

                    while !stop2.load(Ordering::Relaxed) {
                        if event.wait_for_event(1000).is_err() {
                            break; // device gone
                        }
                        let Ok(n) = client.get_available_space_in_frames() else {
                            break;
                        };
                        fill(n as usize, &mut data);
                        if render.write_to_device(&data, None).is_err() {
                            break;
                        }
                    }
                    let _ = client.stop_stream();
                    dead2.store(true, Ordering::Relaxed);
                })
                .map_err(|e| e.to_string())?;

            match ready_rx.recv_timeout(Duration::from_secs(5)) {
                Ok(Ok(name)) => Ok((
                    Exclusive {
                        controller,
                        stop,
                        dead,
                        thread: Some(thread),
                    },
                    name,
                )),
                Ok(Err(e)) => {
                    let _ = thread.join();
                    Err(e)
                }
                Err(_) => {
                    stop.store(true, Ordering::Relaxed);
                    Err("the device didn't respond".into())
                }
            }
        }

        pub fn alive(&self) -> bool {
            !self.dead.load(Ordering::Relaxed)
        }
    }

    impl Drop for Exclusive {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::Source;

    #[test]
    fn songs_start_on_a_frame() {
        // Five mono silent samples, then a 6-channel song: it must start at channel 0.
        let (sink, queue) = Sink::new_idle();
        sink.append(rodio::source::Zero::<f32>::new_samples(1, 44_100, 5));
        sink.append(rodio::buffer::SamplesBuffer::new(6, 44_100, vec![1.0f32, 2.0, 3.0, 4.0, 5.0, 6.0]));
        let a = Aligned::new(queue, 6);
        assert_eq!(a.channels(), 6);
        let out: Vec<f32> = a.take(18).collect();
        let first = out.iter().position(|v| *v == 1.0).unwrap();
        assert_eq!(first % 6, 0, "{out:?}");
        assert_eq!(&out[first..first + 6], &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
    }
}
