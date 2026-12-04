//! Playlist files, for moving playlists between Yorify and other players
//! (AIMP, iTunes, foobar2000, VLC…): M3U/M3U8, PLS and XSPF, chosen by extension.

use std::path::{Path, PathBuf};

pub struct Entry {
    pub path: String,
    pub artist: String,
    pub title: String,
    pub album: String,
    pub duration_ms: i64,
}

fn ext(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// Writes the playlist in the format its extension names (M3U8 if unknown).
pub fn write(path: &Path, tracks: &[Entry]) -> std::io::Result<()> {
    let text = match ext(path).as_str() {
        "pls" => pls(tracks),
        "xspf" => xspf(tracks),
        _ => m3u(tracks),
    };
    std::fs::write(path, text)
}

/// Extended M3U with absolute paths. `#EXTGRP` starts each album, so players
/// that group (AIMP among them) show the same groups.
fn m3u(tracks: &[Entry]) -> String {
    let mut out = String::from("#EXTM3U\n");
    let mut group = None;
    for t in tracks {
        if !t.album.is_empty() && group != Some(&t.album) {
            out.push_str(&format!("#EXTGRP:{}\n", t.album));
            group = Some(&t.album);
        }
        out.push_str(&format!(
            "#EXTINF:{},{} - {}\n{}\n",
            t.duration_ms / 1000,
            t.artist,
            t.title,
            t.path
        ));
    }
    out
}

fn pls(tracks: &[Entry]) -> String {
    let mut out = String::from("[playlist]\n");
    for (i, t) in tracks.iter().enumerate() {
        let n = i + 1;
        out.push_str(&format!(
            "File{n}={}\nTitle{n}={} - {}\nLength{n}={}\n",
            t.path,
            t.artist,
            t.title,
            t.duration_ms / 1000
        ));
    }
    out.push_str(&format!("NumberOfEntries={}\nVersion=2\n", tracks.len()));
    out
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn unxml(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// A local path as a `file://` URI, with everything but unreserved characters escaped.
fn file_uri(path: &str) -> String {
    let p = path.replace('\\', "/");
    let mut out = String::from(if p.starts_with('/') { "file://" } else { "file:///" });
    for b in p.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' | b':' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn xspf(tracks: &[Entry]) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<playlist version=\"1\" xmlns=\"http://xspf.org/ns/0/\">\n  <trackList>\n",
    );
    for t in tracks {
        out.push_str(&format!(
            "    <track>\n      <location>{}</location>\n      <title>{}</title>\n      <creator>{}</creator>\n      <album>{}</album>\n      <duration>{}</duration>\n    </track>\n",
            xml(&file_uri(&t.path)),
            xml(&t.title),
            xml(&t.artist),
            xml(&t.album),
            t.duration_ms
        ));
    }
    out.push_str("  </trackList>\n</playlist>\n");
    out
}

/// Reads an M3U/M3U8, PLS or XSPF: returns the song paths, resolved against
/// the playlist's folder. Legacy files in a local code page are read as
/// Windows-1256 if they aren't UTF-8.
pub fn read(path: &Path) -> std::io::Result<Vec<PathBuf>> {
    let bytes = std::fs::read(path)?;
    let text = match std::str::from_utf8(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes)) {
        Ok(s) => s.to_string(),
        Err(_) => encoding_rs::WINDOWS_1256.decode(&bytes).0.into_owned(),
    };
    let base = path.parent().unwrap_or(Path::new(""));
    let entries: Vec<String> = match ext(path).as_str() {
        "pls" => text
            .lines()
            .filter_map(|l| {
                let (k, v) = l.trim().split_once('=')?;
                (k.len() > 4 && k[..4].eq_ignore_ascii_case("file")).then(|| v.trim().to_string())
            })
            .collect(),
        "xspf" => text
            .split("<location>")
            .skip(1)
            .filter_map(|p| p.split_once("</location>").map(|(v, _)| unxml(v.trim())))
            .collect(),
        _ => text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(String::from)
            .collect(),
    };
    Ok(entries
        .into_iter()
        .filter(|l| !l.contains("://") || l.starts_with("file://"))
        .map(|l| {
            let l = match l.strip_prefix("file://") {
                Some(p) => {
                    let p = percent_decode(p);
                    // file:///C:/Music → C:/Music
                    match p.strip_prefix('/') {
                        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => rest.to_string(),
                        _ => p,
                    }
                }
                None => l,
            };
            // Playlists made on Windows use backslashes.
            let p = PathBuf::from(if cfg!(windows) {
                l
            } else {
                l.replace('\\', "/")
            });
            if p.is_absolute() {
                p
            } else {
                base.join(p)
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry() -> Entry {
        Entry {
            path: "/music/a b&c.flac".into(),
            artist: "Artist".into(),
            title: "Song".into(),
            album: "Album".into(),
            duration_ms: 61_000,
        }
    }

    #[test]
    fn round_trip_every_format() {
        let dir = std::env::temp_dir().join(format!("yorify-m3u-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("mix.m3u8");
        write(&p, &[entry()]).unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert_eq!(
            text,
            "#EXTM3U\n#EXTGRP:Album\n#EXTINF:61,Artist - Song\n/music/a b&c.flac\n"
        );
        assert_eq!(read(&p).unwrap(), [PathBuf::from("/music/a b&c.flac")]);
        for name in ["mix.pls", "mix.xspf"] {
            let p = dir.join(name);
            write(&p, &[entry()]).unwrap();
            assert_eq!(read(&p).unwrap(), [PathBuf::from("/music/a b&c.flac")], "{name}");
        }
        std::fs::write(&p, "#EXTM3U\nsub/b.mp3\n\n#comment\nhttp://radio/x\n").unwrap();
        assert_eq!(read(&p).unwrap(), [dir.join("sub/b.mp3")]);
        std::fs::remove_dir_all(&dir).ok();
    }
}
