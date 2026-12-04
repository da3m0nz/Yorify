//! Chapters: named points inside one long file (audiobooks, DJ mixes, live
//! recordings). Read from the file where its format holds them (ID3 CHAP,
//! Vorbis comments, Matroska, WAV/AIFF cues), or set in Yorify, which keeps
//! them in its library so any file can have them.

use crate::db::Db;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::path::Path;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::{ChapterGroup, ChapterGroupItem, MetadataOptions, StandardTag};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Chapter {
    pub start_ms: i64,
    pub title: String,
}

fn flatten(g: &ChapterGroup, out: &mut Vec<Chapter>) {
    for item in &g.items {
        match item {
            ChapterGroupItem::Group(g) => flatten(g, out),
            ChapterGroupItem::Chapter(c) => {
                let title = c
                    .tags
                    .iter()
                    .find_map(|t| match &t.std {
                        Some(StandardTag::ChapterTitle(s)) | Some(StandardTag::TrackTitle(s)) => {
                            Some(s.to_string())
                        }
                        _ => None,
                    })
                    .unwrap_or_default();
                out.push(Chapter {
                    start_ms: (c.start_time.as_secs_f64() * 1000.0).round() as i64,
                    title,
                });
            }
        }
    }
}

/// Chapters stored in the file, if its format has them.
pub fn from_file(path: &Path) -> Vec<Chapter> {
    let Ok(file) = File::open(path) else {
        return vec![];
    };
    let mss = MediaSourceStream::new(Box::new(file), MediaSourceStreamOptions::default());
    let mut hint = Hint::new();
    if let Some(e) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(e);
    }
    let Ok(Ok(reader)) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        crate::decoder::probe().probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
    })) else {
        return vec![];
    };
    let mut out = vec![];
    if let Some(g) = reader.chapters() {
        flatten(g, &mut out);
    }
    out.sort_by_key(|c| c.start_ms);
    for (i, c) in out.iter_mut().enumerate() {
        if c.title.trim().is_empty() {
            c.title = format!("{}", i + 1);
        }
    }
    out
}

/// The song's chapters: those set in Yorify, else the file's own.
pub fn get(db: &Db, id: i64) -> rusqlite::Result<Vec<Chapter>> {
    let (path, saved): (Option<String>, Vec<Chapter>) = {
        let c = db.conn.lock();
        let path = c
            .query_row("SELECT path FROM tracks WHERE id = ?", [id], |r| r.get(0))
            .ok();
        let mut st = c.prepare_cached(
            "SELECT start_ms, title FROM chapters WHERE track_id = ? ORDER BY start_ms",
        )?;
        let rows = st.query_map([id], |r| {
            Ok(Chapter {
                start_ms: r.get(0)?,
                title: r.get(1)?,
            })
        })?;
        (path, rows.collect::<Result<_, _>>()?)
    };
    let edited = !saved.is_empty();
    if edited || path.as_deref().is_none_or(crate::cue::is_virtual) {
        return Ok(saved.into_iter().filter(|c| c.start_ms >= 0).collect());
    }
    Ok(from_file(Path::new(&path.unwrap_or_default())))
}

/// Saves chapters for a song. An empty list keeps a marker, so the file's own
/// chapters stay hidden after the listener removed them all.
pub fn set(db: &Db, id: i64, chapters: &[Chapter]) -> rusqlite::Result<()> {
    let mut c = db.conn.lock();
    let tx = c.transaction()?;
    tx.execute("DELETE FROM chapters WHERE track_id = ?", [id])?;
    {
        let mut st =
            tx.prepare("INSERT INTO chapters(track_id, start_ms, title) VALUES (?, ?, ?)")?;
        if chapters.is_empty() {
            st.execute(params![id, -1, ""])?;
        }
        for ch in chapters {
            st.execute(params![id, ch.start_ms.max(0), ch.title.trim()])?;
        }
    }
    tx.commit()
}
