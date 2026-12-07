//! Formats Yorify can't decode itself (Musepack, TAK, TTA, WMA, AC3, DTS,
//! Matroska audio, Speex) play through ffmpeg when it is installed. Yorify
//! doesn't ship ffmpeg; it looks for it on the PATH and in the usual places.

use std::collections::HashMap;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

/// HDCD decoding (Settings → Playback): on unless turned off.
static HDCD: AtomicBool = AtomicBool::new(true);

pub fn set_hdcd(on: bool) {
    HDCD.store(on, Ordering::Relaxed);
}

pub fn hdcd_enabled() -> bool {
    HDCD.load(Ordering::Relaxed) && tools().is_some()
}

/// ffmpeg's HDCD decoder takes 16-bit samples; its output keeps headroom for
/// HDCD's peak extension, so plain parts play 6 dB lower than undecoded.
const HDCD_FILTER: &str = "aformat=sample_fmts=s16,hdcd=disable_autoconvert=0,aformat=sample_fmts=flt";

/// Whether a 16-bit, 44.1 kHz song carries HDCD codes in its lowest bit (from
/// its first two minutes). None when ffmpeg is missing or can't read it.
pub fn detect_hdcd(path: &Path) -> Option<bool> {
    let (ffmpeg, _) = tools()?;
    let out = command(ffmpeg)
        .args(["-hide_banner", "-nostats", "-v", "info", "-t", "120", "-i"])
        .arg(path)
        .args(["-map", "0:a:0", "-af", HDCD_FILTER, "-f", "null", "-"])
        .stdout(Stdio::null())
        .output()
        .ok()?;
    let log = String::from_utf8_lossy(&out.stderr);
    let line = log.lines().rev().find(|l| l.contains("HDCD detected:"))?;
    Some(line.trim_end().ends_with("yes") || line.contains("detected: yes"))
}

/// Extensions played through ffmpeg.
pub const EXTS: &[&str] = &["mpc", "mp+", "tak", "tta", "wma", "ac3", "dts", "mka", "spx"];

pub fn handles(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTS.contains(&e.to_ascii_lowercase().as_str()))
}

fn command(program: &Path) -> Command {
    let mut c = Command::new(program);
    c.stdin(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        // No console window flashing up for every song.
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

fn find_program(name: &str) -> Option<PathBuf> {
    let exe = if cfg!(target_os = "windows") { format!("{name}.exe") } else { name.to_string() };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    // Apps started from the Dock or Start menu don't always get the shell's PATH.
    for d in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/snap/bin", "C:\\ffmpeg\\bin", "C:\\Program Files\\ffmpeg\\bin"] {
        dirs.push(PathBuf::from(d));
    }
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        dirs.push(PathBuf::from(&home).join("scoop").join("shims"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(PathBuf::from(local).join("Microsoft").join("WinGet").join("Links"));
    }
    dirs.into_iter().map(|d| d.join(&exe)).find(|p| p.is_file())
}

/// ffmpeg and ffprobe, if both are installed.
pub fn tools() -> Option<&'static (PathBuf, PathBuf)> {
    static TOOLS: OnceLock<Option<(PathBuf, PathBuf)>> = OnceLock::new();
    TOOLS
        .get_or_init(|| Some((find_program("ffmpeg")?, find_program("ffprobe")?)))
        .as_ref()
}

/// What ffprobe says about a file.
#[derive(Debug, Clone, Default)]
pub struct Info {
    pub duration_ms: i64,
    pub sample_rate: u32,
    pub channels: u16,
    pub bit_depth: Option<i64>,
    pub bitrate: Option<i64>,
    pub codec: String,
    /// Tag names in lower case.
    pub tags: HashMap<String, String>,
}

pub fn probe(path: &Path) -> Option<Info> {
    let (_, ffprobe) = tools()?;
    let out = command(ffprobe)
        .args(["-v", "error", "-print_format", "json", "-show_format", "-show_streams", "-select_streams", "a:0"])
        .arg(path)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let j: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let stream = j["streams"].get(0)?;
    let num = |v: &serde_json::Value| v.as_str().and_then(|s| s.parse::<f64>().ok()).or(v.as_f64());
    let mut tags = HashMap::new();
    for src in [&j["format"]["tags"], &stream["tags"]] {
        if let Some(o) = src.as_object() {
            for (k, v) in o {
                if let Some(v) = v.as_str() {
                    tags.entry(k.to_lowercase()).or_insert_with(|| v.to_string());
                }
            }
        }
    }
    let codec = match stream["codec_name"].as_str().unwrap_or("") {
        "musepack7" | "musepack8" => "Musepack".to_string(),
        "tak" => "TAK".to_string(),
        "tta" => "TTA".to_string(),
        c if c.starts_with("wma") => if c == "wmalossless" { "WMA Lossless".to_string() } else { "WMA".to_string() },
        c => c.to_uppercase(),
    };
    let bits = stream["bits_per_raw_sample"].as_str().and_then(|s| s.parse::<i64>().ok()).filter(|b| *b > 0);
    Some(Info {
        duration_ms: (num(&stream["duration"]).or_else(|| num(&j["format"]["duration"])).unwrap_or(0.0) * 1000.0) as i64,
        sample_rate: num(&stream["sample_rate"]).unwrap_or(44100.0) as u32,
        channels: stream["channels"].as_u64().unwrap_or(2).clamp(1, 8) as u16,
        bit_depth: bits,
        bitrate: num(&stream["bit_rate"]).or_else(|| num(&j["format"]["bit_rate"])).map(|b| (b / 1000.0) as i64),
        codec,
        tags,
    })
}

/// A running ffmpeg turning a file into 32-bit float samples.
pub struct Stream {
    child: Child,
    out: BufReader<ChildStdout>,
    pub channels: u16,
    pub rate: u32,
    pub total: Option<u64>,
    path: PathBuf,
    filter: Option<&'static str>,
}

impl Stream {
    pub fn open(path: &Path) -> Result<Self, String> {
        Self::open_with(path, None)
    }

    /// Decodes an HDCD song with ffmpeg's HDCD filter.
    pub fn open_hdcd(path: &Path) -> Result<Self, String> {
        Self::open_with(path, Some(HDCD_FILTER))
    }

    fn open_with(path: &Path, filter: Option<&'static str>) -> Result<Self, String> {
        let info = probe(path).ok_or("ffmpeg is needed to play this file")?;
        let total = (info.duration_ms > 0).then(|| info.duration_ms as u64 * info.sample_rate as u64 / 1000);
        let (child, out) = spawn(path, info.channels, info.sample_rate, 0.0, filter)?;
        Ok(Stream { child, out, channels: info.channels, rate: info.sample_rate, total, path: path.to_path_buf(), filter })
    }

    /// Appends up to 4096 frames; false at the end.
    pub fn read(&mut self, out: &mut Vec<f32>) -> bool {
        let want = 4096 * self.channels as usize * 4;
        let mut bytes = vec![0u8; want];
        let mut got = 0;
        while got < want {
            match self.out.read(&mut bytes[got..]) {
                Ok(0) => break,
                Ok(n) => got += n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        let whole = got - got % (4 * self.channels as usize);
        out.extend(bytes[..whole].chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])));
        whole > 0
    }

    /// Starts again from `frame` (ffmpeg seeks sample-accurately in audio).
    pub fn seek(&mut self, frame: u64) -> Result<u64, String> {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let (child, out) = spawn(&self.path, self.channels, self.rate, frame as f64 / self.rate.max(1) as f64, self.filter)?;
        self.child = child;
        self.out = out;
        Ok(0)
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn spawn(
    path: &Path,
    channels: u16,
    rate: u32,
    from_secs: f64,
    filter: Option<&str>,
) -> Result<(Child, BufReader<ChildStdout>), String> {
    let (ffmpeg, _) = tools().ok_or("ffmpeg is needed to play this file")?;
    let mut c = command(ffmpeg);
    c.args(["-v", "error"]);
    if from_secs > 0.0 {
        c.args(["-ss", &format!("{from_secs:.6}")]);
    }
    c.arg("-i").arg(path).args(["-map", "0:a:0"]);
    if let Some(f) = filter {
        c.args(["-af", f]);
    }
    let mut child = c
        .args(["-f", "f32le", "-acodec", "pcm_f32le"])
        .args(["-ac", &channels.to_string(), "-ar", &rate.to_string(), "pipe:1"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("couldn't start ffmpeg: {e}"))?;
    let out = child.stdout.take().ok_or("ffmpeg gave no output")?;
    Ok((child, BufReader::with_capacity(256 * 1024, out)))
}
