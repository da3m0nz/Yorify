//! Renames and moves music files from their tags, for example to
//! `Album Artist/Album/01 Title.flac`, inside the library folder that holds them.
//! A plan is shown first; files whose new name is taken, or songs from a CUE
//! sheet, are left where they are. Play counts, ratings and playlists stay,
//! because each song keeps its row in the library.

use crate::db::Db;
use rusqlite::params;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Move {
    pub id: i64,
    pub from: String,
    pub to: String,
    /// "move", "same" (already named so), "conflict" (name taken) or "skip" (CUE song, missing file).
    pub status: &'static str,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Applied {
    pub moved: usize,
    pub failed: Vec<(String, String)>,
}

struct Row {
    id: i64,
    path: String,
    title: String,
    artist: String,
    album: String,
    album_artist: Option<String>,
    genre: Option<String>,
    year: Option<i64>,
    track_no: Option<i64>,
    disc_no: Option<i64>,
}

/// Makes a tag safe as a file or folder name on Windows, macOS and Linux.
fn safe(s: &str) -> String {
    let s: String = s
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let s = s.trim().trim_end_matches(['.', ' ']).trim();
    let s: String = s.chars().take(120).collect();
    if s.is_empty() {
        "_".into()
    } else {
        s
    }
}

fn fill(pattern: &str, r: &Row) -> PathBuf {
    let num = |n: Option<i64>, w: usize| n.map(|v| format!("{v:0w$}")).unwrap_or_default();
    let album_artist = r.album_artist.clone().unwrap_or_else(|| r.artist.clone());
    let mut out = PathBuf::new();
    for part in pattern.split(['/', '\\']).filter(|p| !p.trim().is_empty()) {
        let v = part
            .replace("{albumartist}", &album_artist)
            .replace("{artist}", &r.artist)
            .replace("{album}", &r.album)
            .replace("{title}", &r.title)
            .replace("{genre}", r.genre.as_deref().unwrap_or(""))
            .replace("{year}", &r.year.map(|y| y.to_string()).unwrap_or_default())
            .replace("{track}", &num(r.track_no, 2))
            .replace("{disc}", &num(r.disc_no, 1));
        // Tidy separators left by empty values ("01 - Title" without a number).
        let v = v
            .trim()
            .trim_start_matches(['-', '.', '_'])
            .trim()
            .to_string();
        out.push(safe(&v));
    }
    out
}

fn rows(db: &Db, ids: &[i64]) -> rusqlite::Result<Vec<Row>> {
    let c = db.conn.lock();
    let mut st = c.prepare_cached(
        "SELECT id, path, title, artist, album, album_artist, genre, year, track_no, disc_no
         FROM tracks WHERE id = ?",
    )?;
    let mut out = vec![];
    for id in ids {
        let r = st.query_row([id], |r| {
            Ok(Row {
                id: r.get(0)?,
                path: r.get(1)?,
                title: r.get(2)?,
                artist: r.get(3)?,
                album: r.get(4)?,
                album_artist: r.get(5)?,
                genre: r.get(6)?,
                year: r.get(7)?,
                track_no: r.get(8)?,
                disc_no: r.get(9)?,
            })
        });
        if let Ok(r) = r {
            out.push(r);
        }
    }
    Ok(out)
}

/// Each song's name from its tags by `pattern` (relative, without extension).
pub fn named(db: &Db, ids: &[i64], pattern: &str) -> rusqlite::Result<Vec<(i64, PathBuf)>> {
    Ok(rows(db, ids)?
        .into_iter()
        .map(|r| (r.id, fill(pattern, &r)))
        .collect())
}

/// The library folder a file is in (the deepest one), or the file's own folder.
fn root_of<'a>(path: &Path, roots: &'a [PathBuf]) -> Option<&'a Path> {
    roots
        .iter()
        .filter(|r| path.starts_with(r))
        .max_by_key(|r| r.as_os_str().len())
        .map(|r| r.as_path())
}

fn same_name(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

pub fn plan(db: &Db, ids: &[i64], pattern: &str) -> rusqlite::Result<Vec<Move>> {
    let roots: Vec<PathBuf> = db.folders()?.into_iter().map(PathBuf::from).collect();
    let mut taken: HashSet<String> = HashSet::new();
    let mut out = vec![];
    for r in rows(db, ids)? {
        let from = PathBuf::from(&r.path);
        let mut m = Move {
            id: r.id,
            from: r.path.clone(),
            to: r.path.clone(),
            status: "skip",
        };
        if crate::cue::is_virtual(&r.path) || !from.is_file() {
            out.push(m);
            continue;
        }
        let base = root_of(&from, &roots)
            .map(Path::to_path_buf)
            .or_else(|| from.parent().map(Path::to_path_buf))
            .unwrap_or_default();
        let mut to = base.join(fill(pattern, &r));
        if let Some(ext) = from.extension() {
            let name = format!(
                "{}.{}",
                to.file_name().unwrap_or_default().to_string_lossy(),
                ext.to_string_lossy().to_lowercase()
            );
            to.set_file_name(name);
        }
        m.to = to.to_string_lossy().to_string();
        let key = m.to.to_lowercase();
        m.status = if same_name(&from, &to) && from == to {
            "same"
        } else if taken.contains(&key) || (to.exists() && !same_name(&from, &to)) {
            "conflict"
        } else {
            "move"
        };
        taken.insert(key);
        out.push(m);
    }
    Ok(out)
}

/// Moves a file; across drives, copies it and removes the original.
fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir)?;
    }
    match std::fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(_) => {
            std::fs::copy(from, to)?;
            std::fs::remove_file(from)
        }
    }
}

fn is_image(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .map(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "jpg" | "jpeg" | "png" | "webp"
            )
        })
        .unwrap_or(false)
}

pub fn apply(db: &Db, covers_dir: &Path, ids: &[i64], pattern: &str) -> rusqlite::Result<Applied> {
    let roots: Vec<PathBuf> = db.folders()?.into_iter().map(PathBuf::from).collect();
    let mut result = Applied::default();
    let mut new_paths = vec![];
    let mut albums = HashSet::new();
    // Old folder → a folder its songs went to, for the artwork left behind.
    let mut went: HashMap<PathBuf, PathBuf> = HashMap::new();
    for m in plan(db, ids, pattern)?
        .into_iter()
        .filter(|m| m.status == "move")
    {
        let (from, to) = (PathBuf::from(&m.from), PathBuf::from(&m.to));
        if let Err(err) = move_file(&from, &to) {
            result.failed.push((m.from, err.to_string()));
            continue;
        }
        // Lyrics next to the song move with it.
        if let Some(stem) = from.file_stem() {
            let lrc = from.with_file_name(format!("{}.lrc", stem.to_string_lossy()));
            if lrc.is_file() {
                let _ = move_file(&lrc, &to.with_extension("lrc"));
            }
        }
        {
            let c = db.conn.lock();
            c.execute(
                "UPDATE tracks SET path = ? WHERE id = ?",
                params![m.to, m.id],
            )?;
            if let Ok(a) = c.query_row("SELECT album_id FROM tracks WHERE id = ?", [m.id], |r| {
                r.get::<_, i64>(0)
            }) {
                albums.insert(a);
            }
        }
        if let (Some(a), Some(b)) = (from.parent(), to.parent()) {
            if a != b {
                went.insert(a.to_path_buf(), b.to_path_buf());
            }
        }
        new_paths.push(m.to);
        result.moved += 1;
    }

    // Folders left without music: their artwork follows the songs, then empty folders go.
    for (old, new) in &went {
        let Ok(entries) = std::fs::read_dir(old) else {
            continue;
        };
        let left: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
        if left.iter().any(|p| p.is_dir() || !is_image(p)) {
            continue;
        }
        for img in left {
            if let Some(name) = img.file_name() {
                let dest = new.join(name);
                if !dest.exists() {
                    let _ = move_file(&img, &dest);
                }
            }
        }
        let mut dir = old.clone();
        while roots.iter().all(|r| r != &dir) && std::fs::remove_dir(&dir).is_ok() {
            match dir.parent() {
                Some(p) => dir = p.to_path_buf(),
                None => break,
            }
        }
    }

    // Album grouping can depend on the folder: read the moved files again.
    crate::tags::refresh(db, covers_dir, &new_paths, albums)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row() -> Row {
        Row {
            id: 1,
            path: String::new(),
            title: "Bidad: Avaz?".into(),
            artist: "Shajarian".into(),
            album: "Bidad".into(),
            album_artist: None,
            genre: None,
            year: Some(1985),
            track_no: Some(3),
            disc_no: None,
        }
    }

    #[test]
    fn fills_the_pattern_safely() {
        let p = fill("{albumartist}/{year} - {album}/{track} {title}", &row());
        assert_eq!(p, PathBuf::from("Shajarian/1985 - Bidad/03 Bidad_ Avaz_"));
        let mut r = row();
        r.track_no = None;
        r.year = None;
        assert_eq!(
            fill("{album}/{track} - {title}", &r),
            PathBuf::from("Bidad/Bidad_ Avaz_")
        );
        assert_eq!(safe("  ..  "), "_");
    }
}
