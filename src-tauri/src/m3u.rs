//! M3U playlists, for moving playlists between Yorify and other players (AIMP, iTunes, foobar2000…).

use std::path::{Path, PathBuf};

/// Writes an extended M3U (UTF-8) with absolute paths.
pub fn write(path: &Path, tracks: &[(String, String, String, i64)]) -> std::io::Result<()> {
    let mut out = String::from("#EXTM3U\n");
    for (file, artist, title, duration_ms) in tracks {
        out.push_str(&format!(
            "#EXTINF:{},{} - {}\n{}\n",
            duration_ms / 1000,
            artist,
            title,
            file
        ));
    }
    std::fs::write(path, out)
}

/// Reads an M3U/M3U8: returns the song paths, resolved against the playlist's folder.
/// Legacy `.m3u` files in a local code page are read as Windows-1256 if they aren't UTF-8.
pub fn read(path: &Path) -> std::io::Result<Vec<PathBuf>> {
    let bytes = std::fs::read(path)?;
    let text = match std::str::from_utf8(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes)) {
        Ok(s) => s.to_string(),
        Err(_) => encoding_rs::WINDOWS_1256.decode(&bytes).0.into_owned(),
    };
    let base = path.parent().unwrap_or(Path::new(""));
    Ok(text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let l = l
                .strip_prefix("file://")
                .map(|p| p.replace("%20", " "))
                .unwrap_or_else(|| l.to_string());
            // Playlists made on Windows use backslashes.
            let p = PathBuf::from(if cfg!(windows) {
                l
            } else {
                l.replace('\\', "/")
            });
            Some(if p.is_absolute() { p } else { base.join(p) })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_relative_paths() {
        let dir = std::env::temp_dir().join(format!("yorify-m3u-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("mix.m3u8");
        write(
            &p,
            &[(
                "/music/a.flac".into(),
                "Artist".into(),
                "Song".into(),
                61_000,
            )],
        )
        .unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert_eq!(text, "#EXTM3U\n#EXTINF:61,Artist - Song\n/music/a.flac\n");
        assert_eq!(read(&p).unwrap(), [PathBuf::from("/music/a.flac")]);
        std::fs::write(&p, "#EXTM3U\nsub/b.mp3\n\n#comment\n").unwrap();
        assert_eq!(read(&p).unwrap(), [dir.join("sub/b.mp3")]);
        std::fs::remove_dir_all(&dir).ok();
    }
}
