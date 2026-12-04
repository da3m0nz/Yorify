//! Song lyrics from a `.lrc` file next to the song, or from the file's tags.
//!
//! Synced (timed) lyrics come from LRC data, which can be in a sidecar file or
//! embedded in the lyrics tag; anything else is shown as plain text.

use lofty::file::TaggedFileExt;
use lofty::probe::Probe;
use lofty::tag::ItemKey;
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Line {
    pub time_ms: Option<u64>,
    pub text: String,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Lyrics {
    pub synced: bool,
    pub lines: Vec<Line>,
    /// "file" (a .lrc next to the song), "tags", "online" (downloaded by Yorify) or
    /// "edited" (written in Yorify's editor and kept in its own folder).
    pub source: &'static str,
}

/// Reads text in UTF-8/UTF-16 (with BOM), falling back to Windows-1256, the
/// usual encoding of older Persian and Arabic .lrc files.
pub(crate) fn decode(bytes: &[u8]) -> String {
    if let Some((enc, bom)) = encoding_rs::Encoding::for_bom(bytes) {
        return enc
            .decode_without_bom_handling(&bytes[bom..])
            .0
            .into_owned();
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => encoding_rs::WINDOWS_1256.decode(bytes).0.into_owned(),
    }
}

pub(crate) fn sidecar(track: &Path) -> Option<PathBuf> {
    let stem = track.file_stem()?.to_string_lossy().to_lowercase();
    let dir = track.parent()?;
    std::fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| {
            p.extension()
                .map(|e| e.eq_ignore_ascii_case("lrc"))
                .unwrap_or(false)
                && p.file_stem()
                    .map(|s| s.to_string_lossy().to_lowercase() == stem)
                    .unwrap_or(false)
        })
}

fn embedded(track: &Path) -> Option<String> {
    let f = Probe::open(track).ok()?.read().ok()?;
    for tag in f.tags() {
        for key in [ItemKey::Lyrics, ItemKey::Unknown("UNSYNCEDLYRICS".into())] {
            if let Some(s) = tag.get_string(&key) {
                if !s.trim().is_empty() {
                    return Some(s.to_string());
                }
            }
        }
    }
    None
}

/// Lyrics for a song: a `.lrc` next to it, then its tags, then lyrics Yorify
/// downloaded earlier (`saved`, in Yorify's data folder).
pub fn load(track: &Path, saved: Option<&Path>) -> Option<Lyrics> {
    // A CUE track is a slice of a whole-disc file: the file's own lyrics belong to no single track.
    if crate::cue::is_virtual(&track.to_string_lossy()) {
        let text = std::fs::read_to_string(saved?).ok()?;
        return parse(&text, saved_source(&text));
    }
    if let Some(p) = sidecar(track) {
        if let Ok(bytes) = std::fs::read(&p) {
            if let Some(l) = parse(&decode(&bytes), "file") {
                return Some(l);
            }
        }
    }
    if let Some(l) = embedded(track).and_then(|s| parse(&s, "tags")) {
        return Some(l);
    }
    let text = std::fs::read_to_string(saved?).ok()?;
    parse(&text, saved_source(&text))
}

/// Lyrics in Yorify's own folder were either found online or written in Yorify's editor,
/// which marks them with the standard `[re:]` (made with) tag.
fn saved_source(text: &str) -> &'static str {
    if text.contains("[re:Yorify") {
        "edited"
    } else {
        "online"
    }
}

/// `[mm:ss]`, `[mm:ss.xx]`, `[mm:ss.xxx]` or `[mm:ss:xx]` → milliseconds.
fn timestamp(t: &str) -> Option<u64> {
    let (min, rest) = t.split_once(':')?;
    let min: u64 = min.trim().parse().ok()?;
    let (sec, frac) = match rest.find(['.', ':']) {
        Some(i) => (&rest[..i], &rest[i + 1..]),
        None => (rest, ""),
    };
    let sec: u64 = sec.trim().parse().ok()?;
    if sec >= 60 {
        return None;
    }
    let frac = frac.trim();
    let ms = if frac.is_empty() {
        0
    } else {
        let digits: String = frac.chars().take(3).collect();
        let v: u64 = digits.parse().ok()?;
        match digits.len() {
            1 => v * 100,
            2 => v * 10,
            _ => v,
        }
    };
    Some(min * 60_000 + sec * 1000 + ms)
}

/// Removes enhanced-LRC word timings like `<00:12.34>`.
fn strip_word_times(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        match rest[i..].find('>') {
            Some(j) if timestamp(&rest[i + 1..i + j]).is_some() => {
                out.push_str(&rest[..i]);
                rest = &rest[i + j + 1..];
            }
            _ => {
                out.push_str(&rest[..=i]);
                rest = &rest[i + 1..];
            }
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn parse(text: &str, source: &'static str) -> Option<Lyrics> {
    let mut offset: i64 = 0;
    let mut timed: Vec<Line> = Vec::new();
    let mut plain: Vec<Line> = Vec::new();
    for raw in text.lines() {
        let mut line = raw.trim();
        let mut times = Vec::new();
        while let Some(rest) = line.strip_prefix('[') {
            let Some(end) = rest.find(']') else { break };
            let tag = &rest[..end];
            if let Some(t) = timestamp(tag) {
                times.push(t);
            } else if let Some(v) = tag.strip_prefix("offset:") {
                offset = v.trim().parse().unwrap_or(0);
            } else if !tag.contains(':') {
                break; // not a tag, e.g. "[Chorus]" as lyric text
            }
            // Other metadata tags ([ar:], [ti:], [by:] …) are skipped.
            line = rest[end + 1..].trim_start();
        }
        let text = strip_word_times(line);
        if times.is_empty() {
            if !raw.trim_start().starts_with('[') || !raw.contains(':') {
                plain.push(Line {
                    time_ms: None,
                    text: raw.trim().to_string(),
                });
            }
        } else {
            for t in times {
                timed.push(Line {
                    time_ms: Some(t),
                    text: text.clone(),
                });
            }
        }
    }
    if !timed.is_empty() {
        // LRC offset: positive values make lyrics appear sooner.
        for l in &mut timed {
            l.time_ms = l.time_ms.map(|t| (t as i64 - offset).max(0) as u64);
        }
        timed.sort_by_key(|l| l.time_ms);
        return Some(Lyrics {
            synced: true,
            lines: timed,
            source,
        });
    }
    // Plain text: trim blank lines at the ends, keep single blank lines as stanza breaks.
    while plain.first().is_some_and(|l| l.text.is_empty()) {
        plain.remove(0);
    }
    while plain.last().is_some_and(|l| l.text.is_empty()) {
        plain.pop();
    }
    plain.dedup_by(|a, b| a.text.is_empty() && b.text.is_empty());
    (!plain.is_empty()).then_some(Lyrics {
        synced: false,
        lines: plain,
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lrc() {
        let l = parse(
            "[ar:Someone]\n[ti:Song]\n[offset:+500]\n[00:12.00]First line\n[00:15.5]<00:15.50>Second <00:16.00>line\n[00:20.00][01:02.250]Chorus\n\n[Chorus] not a tag",
            "file",
        )
        .unwrap();
        assert!(l.synced);
        let v: Vec<_> = l
            .lines
            .iter()
            .map(|l| (l.time_ms.unwrap(), l.text.as_str()))
            .collect();
        assert_eq!(
            v,
            [
                (11_500, "First line"),
                (15_000, "Second line"),
                (19_500, "Chorus"),
                (61_750, "Chorus")
            ]
        );
    }

    #[test]
    fn plain_text() {
        let l = parse("\n\nLine one\nLine two\n\n\n\nVerse two\n\n", "tags").unwrap();
        assert!(!l.synced);
        let v: Vec<_> = l.lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(v, ["Line one", "Line two", "", "Verse two"]);
    }

    #[test]
    fn persian_windows_1256() {
        // "سلام" in Windows-1256.
        let bytes = [
            b'[', b'0', b'0', b':', b'0', b'1', b'.', b'0', b'0', b']', 0xD3, 0xE1, 0xC7, 0xE3,
        ];
        let l = parse(&decode(&bytes), "file").unwrap();
        assert_eq!(l.lines[0].text, "سلام");
        assert_eq!(l.lines[0].time_ms, Some(1000));
    }

    #[test]
    fn timestamps() {
        assert_eq!(timestamp("01:02"), Some(62_000));
        assert_eq!(timestamp("01:02.5"), Some(62_500));
        assert_eq!(timestamp("01:02.05"), Some(62_050));
        assert_eq!(timestamp("01:02:05"), Some(62_050));
        assert_eq!(timestamp("01:02.123"), Some(62_123));
        assert_eq!(timestamp("ar:Foo"), None);
    }
}

#[cfg(test)]
mod editor_tests {
    use super::*;

    #[test]
    fn lyrics_from_the_editor_read_back() {
        let text = "[ar:Nava Ensemble]\n[ti:Avaz]\n[al:Live]\n[re:Yorify]\n[00:01.50]Hello\n[00:03.07]سلام\n";
        let l = parse(text, saved_source(text)).unwrap();
        assert!(l.synced);
        assert_eq!(l.source, "edited");
        let got: Vec<_> = l
            .lines
            .iter()
            .map(|x| (x.time_ms, x.text.as_str()))
            .collect();
        assert_eq!(got, [(Some(1500), "Hello"), (Some(3070), "سلام")]);
        assert_eq!(saved_source("[00:01.00]From LRCLIB\n"), "online");
    }
}
