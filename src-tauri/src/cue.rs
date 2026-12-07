//! CUE sheets: one audio file (an image of a whole CD) split into tracks.
//!
//! Each track of a sheet is stored as its own song with a virtual path,
//! `<audio file>#<track number>`, and a range in CUE frames (1/75 s), so
//! the boundaries are sample-exact and the album plays gapless.
//! Sheets that point at several files (one per track) add nothing: those
//! files are already songs of their own, so they are ignored.

use std::path::{Path, PathBuf};

/// CUE time unit: 75 frames per second.
pub const FRAMES_PER_SEC: u64 = 75;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Sheet {
    pub file: String,
    pub title: Option<String>,
    pub performer: Option<String>,
    pub genre: Option<String>,
    pub year: Option<i64>,
    pub disc: Option<i64>,
    pub album_gain: Option<f64>,
    pub album_peak: Option<f64>,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Track {
    pub number: i64,
    pub title: Option<String>,
    pub performer: Option<String>,
    /// Start of INDEX 01, in frames.
    pub start: u64,
    pub gain: Option<f64>,
    pub peak: Option<f64>,
}

/// Reads the value after a keyword: a quoted string or the rest of the line.
fn value(rest: &str) -> String {
    let rest = rest.trim();
    if let Some(r) = rest.strip_prefix('"') {
        match r.rfind('"') {
            Some(end) => r[..end].to_string(),
            None => r.to_string(),
        }
    } else {
        rest.to_string()
    }
}

/// `mm:ss:ff` to frames.
fn msf(s: &str) -> Option<u64> {
    let mut it = s.trim().split(':');
    let m: u64 = it.next()?.trim().parse().ok()?;
    let sec: u64 = it.next()?.trim().parse().ok()?;
    let f: u64 = it.next()?.trim().parse().ok()?;
    Some((m * 60 + sec) * FRAMES_PER_SEC + f)
}

fn gain(s: &str) -> Option<f64> {
    s.trim()
        .trim_end_matches("dB")
        .trim_end_matches("db")
        .trim()
        .parse()
        .ok()
}

fn non_empty(s: String) -> Option<String> {
    let s = s.trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// Parses a sheet. Returns `None` unless it describes one file with at least two tracks.
pub fn parse(text: &str) -> Option<Sheet> {
    let mut sheet = Sheet::default();
    let mut files = 0;
    let mut cur: Option<Track> = None;
    for line in text.lines() {
        let line = line.trim_start_matches('\u{feff}').trim();
        let (key, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let key = key.to_ascii_uppercase();
        match key.as_str() {
            "FILE" => {
                files += 1;
                // FILE "name.flac" WAVE: drop the file type after the name.
                let rest = rest.trim();
                sheet.file = if let Some(r) = rest.strip_prefix('"') {
                    r.split('"').next().unwrap_or("").to_string()
                } else {
                    rest.rsplit_once(' ')
                        .map(|(a, _)| a)
                        .unwrap_or(rest)
                        .to_string()
                };
            }
            "TRACK" => {
                if let Some(t) = cur.take() {
                    sheet.tracks.push(t);
                }
                let mut parts = rest.split_whitespace();
                let number = parts.next().and_then(|n| n.parse().ok()).unwrap_or(0);
                let audio = parts
                    .next()
                    .map(|k| k.eq_ignore_ascii_case("AUDIO"))
                    .unwrap_or(true);
                cur = audio.then(|| Track {
                    number,
                    start: u64::MAX,
                    ..Default::default()
                });
            }
            "TITLE" => match cur.as_mut() {
                Some(t) => t.title = non_empty(value(rest)),
                None => sheet.title = non_empty(value(rest)),
            },
            "PERFORMER" => match cur.as_mut() {
                Some(t) => t.performer = non_empty(value(rest)),
                None => sheet.performer = non_empty(value(rest)),
            },
            "INDEX" => {
                let mut parts = rest.split_whitespace();
                if parts.next().and_then(|n| n.parse::<u32>().ok()) == Some(1) {
                    if let (Some(t), Some(at)) = (cur.as_mut(), parts.next().and_then(msf)) {
                        t.start = at;
                    }
                }
            }
            "REM" => {
                let (k, v) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
                match (k.to_ascii_uppercase().as_str(), cur.as_mut()) {
                    ("GENRE", None) => sheet.genre = non_empty(value(v)),
                    ("DATE", None) => sheet.year = value(v).get(..4).and_then(|y| y.parse().ok()),
                    ("DISCNUMBER", None) => sheet.disc = value(v).parse().ok(),
                    ("REPLAYGAIN_ALBUM_GAIN", _) => sheet.album_gain = gain(v),
                    ("REPLAYGAIN_ALBUM_PEAK", _) => sheet.album_peak = v.trim().parse().ok(),
                    ("REPLAYGAIN_TRACK_GAIN", Some(t)) => t.gain = gain(v),
                    ("REPLAYGAIN_TRACK_PEAK", Some(t)) => t.peak = v.trim().parse().ok(),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    if let Some(t) = cur.take() {
        sheet.tracks.push(t);
    }
    sheet.tracks.retain(|t| t.start != u64::MAX);
    sheet.tracks.sort_by_key(|t| t.start);
    (files == 1 && sheet.tracks.len() >= 2).then_some(sheet)
}

/// Finds the audio file a sheet points at. Sheets often name a file that was
/// converted later (`album.wav` next to `album.flac`), so the same name with
/// another audio extension, or the only audio file of that name pattern, is accepted.
pub fn resolve(cue: &Path, sheet: &Sheet, is_audio: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let dir = cue.parent()?;
    let named = dir.join(sheet.file.replace('\\', "/"));
    if named.is_file() && is_audio(&named) {
        return Some(named);
    }
    let stems: Vec<String> = [Path::new(&sheet.file), cue]
        .iter()
        .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().to_lowercase()))
        .collect();
    let mut found = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file() && is_audio(p))
        .filter(|p| {
            p.file_stem()
                .map(|s| stems.contains(&s.to_string_lossy().to_lowercase()))
                .unwrap_or(false)
        })
        .collect::<Vec<_>>();
    found.sort();
    found.into_iter().next()
}

/// The virtual path of a sheet's track.
pub fn track_path(audio: &Path, number: i64) -> String {
    format!("{}#{}", audio.to_string_lossy(), number)
}

/// The real file on disk behind a path: `album.flac#3` → `album.flac`,
/// `music.zip#zip:01.flac` → `music.zip`, `disc.iso#sacd:2/3` → `disc.iso`;
/// other paths are unchanged.
pub fn real_path(path: &str) -> &str {
    match crate::container::split(path) {
        Some((file, _)) => file,
        None => audio_path(path),
    }
}

/// The path to decode: only a CUE song's number is taken off (`album.flac#3` →
/// `album.flac`); songs inside ZIP archives and SACD images keep their full path.
pub fn audio_path(path: &str) -> &str {
    match path.rsplit_once('#') {
        Some((file, n))
            if !n.is_empty()
                && n.bytes().all(|b| b.is_ascii_digit())
                && Path::new(file).extension().is_some() =>
        {
            file
        }
        _ => path,
    }
}

pub fn is_virtual(path: &str) -> bool {
    real_path(path).len() != path.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHEET: &str = "\u{feff}REM GENRE \"Classical\"
REM DATE 1999
REM REPLAYGAIN_ALBUM_GAIN -7.12 dB
PERFORMER \"Hossein Alizadeh\"
TITLE \"Raz-e No\"
FILE \"Raz-e No.wav\" WAVE
  TRACK 01 AUDIO
    TITLE \"Daramad\"
    INDEX 01 00:00:00
  TRACK 02 AUDIO
    TITLE \"Avaz\"
    PERFORMER \"Guest\"
    INDEX 00 04:10:00
    INDEX 01 04:12:37
  TRACK 03 AUDIO
    TITLE \"Tasnif\"
    REM REPLAYGAIN_TRACK_GAIN -5.5 dB
    INDEX 01 09:00:74
";

    #[test]
    fn parses_a_sheet() {
        let s = parse(SHEET).unwrap();
        assert_eq!(s.file, "Raz-e No.wav");
        assert_eq!(s.title.as_deref(), Some("Raz-e No"));
        assert_eq!(s.performer.as_deref(), Some("Hossein Alizadeh"));
        assert_eq!(s.genre.as_deref(), Some("Classical"));
        assert_eq!(s.year, Some(1999));
        assert_eq!(s.album_gain, Some(-7.12));
        assert_eq!(s.tracks.len(), 3);
        assert_eq!(s.tracks[1].start, (4 * 60 + 12) * 75 + 37);
        assert_eq!(s.tracks[1].performer.as_deref(), Some("Guest"));
        assert_eq!(s.tracks[2].start, 9 * 60 * 75 + 74);
        assert_eq!(s.tracks[2].gain, Some(-5.5));
    }

    #[test]
    fn ignores_sheets_with_several_files() {
        let multi = "FILE \"01.flac\" WAVE\nTRACK 01 AUDIO\nINDEX 01 00:00:00\nFILE \"02.flac\" WAVE\nTRACK 02 AUDIO\nINDEX 01 00:00:00\n";
        assert!(parse(multi).is_none());
    }

    #[test]
    fn virtual_paths() {
        assert_eq!(real_path("/m/a/album.flac#3"), "/m/a/album.flac");
        assert_eq!(real_path("/m/a/song #1.flac"), "/m/a/song #1.flac");
        assert_eq!(real_path("/m/a#b/x.flac"), "/m/a#b/x.flac");
        assert!(is_virtual("/m/a/album.ape#12"));
        assert!(!is_virtual("/m/a/album.ape"));
    }
}
