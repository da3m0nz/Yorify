//! SQLite storage: tracks, albums, playlists and a full-text search index.

use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::path::Path;

pub struct Db {
    pub conn: Mutex<Connection>,
}

const SCHEMA: &str = r#"
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA foreign_keys = ON;
PRAGMA temp_store = MEMORY;
PRAGMA cache_size = -32000;

CREATE TABLE IF NOT EXISTS folders (
    path TEXT PRIMARY KEY
);

CREATE TABLE IF NOT EXISTS tracks (
    id           INTEGER PRIMARY KEY,
    path         TEXT NOT NULL UNIQUE,
    mtime        INTEGER NOT NULL,
    size         INTEGER NOT NULL,
    title        TEXT NOT NULL,
    artist       TEXT NOT NULL,
    album        TEXT NOT NULL,
    album_artist TEXT,
    genre        TEXT,
    year         INTEGER,
    track_no     INTEGER,
    disc_no      INTEGER,
    duration_ms  INTEGER NOT NULL DEFAULT 0,
    sample_rate  INTEGER,
    bit_depth    INTEGER,
    bitrate      INTEGER,
    channels     INTEGER,
    codec        TEXT,
    album_id     INTEGER NOT NULL,
    play_count   INTEGER NOT NULL DEFAULT 0,
    last_played  INTEGER,
    favorite     INTEGER NOT NULL DEFAULT 0,
    added_at     INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_tracks_album ON tracks(album_id, disc_no, track_no);
CREATE INDEX IF NOT EXISTS idx_tracks_title ON tracks(title COLLATE NOCASE);
CREATE INDEX IF NOT EXISTS idx_tracks_artist ON tracks(artist COLLATE NOCASE);
CREATE INDEX IF NOT EXISTS idx_tracks_added ON tracks(added_at);
CREATE INDEX IF NOT EXISTS idx_tracks_played ON tracks(last_played);

CREATE TABLE IF NOT EXISTS albums (
    id          INTEGER PRIMARY KEY,
    title       TEXT NOT NULL,
    artist      TEXT NOT NULL,
    year        INTEGER,
    genre       TEXT,
    track_count INTEGER NOT NULL,
    duration_ms INTEGER NOT NULL,
    added_at    INTEGER NOT NULL,
    has_cover   INTEGER NOT NULL DEFAULT 0,
    color       TEXT,
    best_format TEXT,
    cover_checked INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_albums_artist ON albums(artist COLLATE NOCASE);

CREATE TABLE IF NOT EXISTS playlists (
    id         INTEGER PRIMARY KEY,
    name       TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS playlist_tracks (
    playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
    track_id    INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
    pos         INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_pl_tracks ON playlist_tracks(playlist_id, pos);

CREATE TABLE IF NOT EXISTS settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE VIRTUAL TABLE IF NOT EXISTS tracks_fts USING fts5(
    title, artist, album, album_artist, genre,
    content='tracks', content_rowid='id',
    tokenize = 'unicode61 remove_diacritics 2'
);
CREATE TRIGGER IF NOT EXISTS tracks_ai AFTER INSERT ON tracks BEGIN
    INSERT INTO tracks_fts(rowid, title, artist, album, album_artist, genre)
    VALUES (new.id, new.title, new.artist, new.album, new.album_artist, new.genre);
END;
CREATE TRIGGER IF NOT EXISTS tracks_ad AFTER DELETE ON tracks BEGIN
    INSERT INTO tracks_fts(tracks_fts, rowid, title, artist, album, album_artist, genre)
    VALUES ('delete', old.id, old.title, old.artist, old.album, old.album_artist, old.genre);
END;
CREATE TRIGGER IF NOT EXISTS tracks_au AFTER UPDATE OF title, artist, album, album_artist, genre ON tracks BEGIN
    INSERT INTO tracks_fts(tracks_fts, rowid, title, artist, album, album_artist, genre)
    VALUES ('delete', old.id, old.title, old.artist, old.album, old.album_artist, old.genre);
    INSERT INTO tracks_fts(rowid, title, artist, album, album_artist, genre)
    VALUES (new.id, new.title, new.artist, new.album, new.album_artist, new.genre);
END;
"#;

#[derive(Serialize, Clone, Debug)]
pub struct Track {
    pub id: i64,
    pub path: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_id: i64,
    pub year: Option<i64>,
    pub track_no: Option<i64>,
    pub disc_no: Option<i64>,
    pub duration_ms: i64,
    pub sample_rate: Option<i64>,
    pub bit_depth: Option<i64>,
    pub codec: Option<String>,
    pub play_count: i64,
    pub favorite: bool,
    pub has_cover: bool,
    /// 0 (not rated) to 5 stars.
    pub rating: i64,
    pub bitrate: Option<i64>,
    /// Dynamic range (DR meter), once the song has been checked.
    pub dr: Option<f64>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Album {
    pub id: i64,
    pub title: String,
    pub artist: String,
    pub year: Option<i64>,
    pub genre: Option<String>,
    pub track_count: i64,
    pub duration_ms: i64,
    pub has_cover: bool,
    pub color: Option<String>,
    pub best_format: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Artist {
    pub name: String,
    pub album_count: i64,
    pub track_count: i64,
    /// An album of this artist that has artwork, used as the artist image.
    pub cover_album_id: Option<i64>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Playlist {
    pub id: i64,
    pub name: String,
    pub track_count: i64,
    pub duration_ms: i64,
    /// Filled from rules, not by hand.
    pub smart: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct Bookmark {
    pub id: i64,
    pub track_id: i64,
    pub position_ms: i64,
    pub note: String,
    pub created_at: i64,
    pub title: String,
    pub artist: String,
    pub album_id: i64,
    pub has_cover: bool,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Stats {
    pub tracks: i64,
    pub albums: i64,
    pub artists: i64,
    pub duration_ms: i64,
    pub size_bytes: i64,
}

/// Narrows the song list. Empty fields don't filter.
#[derive(serde::Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct SongFilter {
    /// A codec name as shown in the list ("FLAC", "MP3", "DSD", …).
    pub format: Option<String>,
    /// Only songs above CD quality (more than 16 bit or 48 kHz, or DSD).
    pub hires: bool,
    /// Only songs with at least this many stars.
    pub min_rating: i64,
    pub favorites: bool,
}

impl SongFilter {
    fn sql(&self) -> (String, Vec<rusqlite::types::Value>) {
        let mut w = vec!["1".to_string()];
        let mut p: Vec<rusqlite::types::Value> = vec![];
        if let Some(f) = self.format.as_ref().filter(|f| !f.is_empty()) {
            w.push("t.codec = ?".into());
            p.push(f.clone().into());
        }
        if self.hires {
            w.push("(t.bit_depth > 16 OR t.sample_rate > 48000 OR t.codec = 'DSD')".into());
        }
        if self.min_rating > 0 {
            w.push("t.rating >= ?".into());
            p.push(self.min_rating.into());
        }
        if self.favorites {
            w.push("t.favorite = 1".into());
        }
        (w.join(" AND "), p)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrackSource {
    pub file: String,
    pub range: Option<(u64, u64)>,
    /// HDCD-encoded: decoded through ffmpeg's HDCD filter when that is turned on.
    pub hdcd: bool,
}

impl TrackSource {
    pub fn new(path: &str, range: Option<(u64, u64)>) -> Self {
        TrackSource { file: crate::cue::audio_path(path).to_string(), range, hdcd: false }
    }

    pub fn open(&self) -> Result<crate::decoder::AudioFile, String> {
        if self.hdcd && crate::ffmpeg::hdcd_enabled() {
            if let Ok(f) = crate::decoder::AudioFile::open_hdcd(Path::new(&self.file), self.range) {
                return Ok(f);
            }
        }
        crate::decoder::AudioFile::open_track(Path::new(&self.file), self.range)
    }
}

pub const TRACK_COLS: &str =
    "t.id, t.path, t.title, t.artist, t.album, t.album_id, t.year, t.track_no, \
     t.disc_no, t.duration_ms, t.sample_rate, t.bit_depth, t.codec, t.play_count, t.favorite, \
     COALESCE(a.has_cover, 0), t.rating, t.bitrate, t.dr";

/// The value a song has at one level of the browser tree, as text.
fn browse_expr(level: &str) -> Option<&'static str> {
    Some(match level {
        "genre" => "COALESCE(NULLIF(TRIM(t.genre), ''), '')",
        "artist" => "t.artist",
        "album_artist" => "COALESCE(NULLIF(t.album_artist, ''), t.artist)",
        "album" => "t.album",
        "year" => "COALESCE(CAST(t.year AS TEXT), '')",
        "decade" => "COALESCE(CAST(t.year / 10 * 10 AS TEXT) || 's', '')",
        "format" => "COALESCE(t.codec, '')",
        "quality" => "COALESCE(t.codec || CASE WHEN t.bit_depth IS NOT NULL THEN ' ' || t.bit_depth || '/' || printf('%g', t.sample_rate / 1000.0) ELSE '' END, '')",
        "rating" => "CAST(COALESCE(t.rating, 0) AS TEXT)",
        _ => return None,
    })
}

fn browse_filter(levels: &[String], path: &[String]) -> (String, Vec<String>) {
    let mut parts = vec!["1".to_string()];
    let mut args = vec![];
    for (level, value) in levels.iter().zip(path) {
        if let Some(expr) = browse_expr(level) {
            parts.push(format!("{expr} = ?"));
            args.push(value.clone());
        }
    }
    (parts.join(" AND "), args)
}

pub fn row_to_track(r: &rusqlite::Row) -> rusqlite::Result<Track> {
    Ok(Track {
        id: r.get(0)?,
        path: r.get(1)?,
        title: r.get(2)?,
        artist: r.get(3)?,
        album: r.get(4)?,
        album_id: r.get(5)?,
        year: r.get(6)?,
        track_no: r.get(7)?,
        disc_no: r.get(8)?,
        duration_ms: r.get(9)?,
        sample_rate: r.get(10)?,
        bit_depth: r.get(11)?,
        codec: r.get(12)?,
        play_count: r.get(13)?,
        favorite: r.get::<_, i64>(14)? != 0,
        has_cover: r.get::<_, i64>(15)? != 0,
        rating: r.get(16)?,
        bitrate: r.get(17)?,
        dr: r.get(18)?,
    })
}

pub const ALBUM_COLS: &str =
    "id, title, artist, year, genre, track_count, duration_ms, has_cover, color, best_format";

pub fn row_to_album(r: &rusqlite::Row) -> rusqlite::Result<Album> {
    Ok(Album {
        id: r.get(0)?,
        title: r.get(1)?,
        artist: r.get(2)?,
        year: r.get(3)?,
        genre: r.get(4)?,
        track_count: r.get(5)?,
        duration_ms: r.get(6)?,
        has_cover: r.get::<_, i64>(7)? != 0,
        color: r.get(8)?,
        best_format: r.get(9)?,
    })
}

pub fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Columns and tables added after the first schema. Each step runs once
/// (tracked with `PRAGMA user_version`), so existing libraries upgrade in place.
const MIGRATIONS: &[&str] = &[
    // 1: ReplayGain (from tags or Yorify's own loudness analysis), dropped files, play history.
    "ALTER TABLE tracks ADD COLUMN rg_track_gain REAL;
     ALTER TABLE tracks ADD COLUMN rg_track_peak REAL;
     ALTER TABLE tracks ADD COLUMN rg_album_gain REAL;
     ALTER TABLE tracks ADD COLUMN rg_album_peak REAL;
     ALTER TABLE tracks ADD COLUMN loudness_analyzed INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE tracks ADD COLUMN external INTEGER NOT NULL DEFAULT 0;
     CREATE TABLE IF NOT EXISTS plays (
         track_id INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
         at       INTEGER NOT NULL
     );
     CREATE INDEX IF NOT EXISTS idx_plays_at ON plays(at);
     CREATE INDEX IF NOT EXISTS idx_tracks_genre ON tracks(genre COLLATE NOCASE);
     CREATE INDEX IF NOT EXISTS idx_tracks_year ON tracks(year);",
    // 2: CUE tracks (a range of one file, in 1/75 s), star ratings, and the
    // place to continue long files (audiobooks, podcasts, DJ mixes) from.
    "ALTER TABLE tracks ADD COLUMN cue_start INTEGER;
     ALTER TABLE tracks ADD COLUMN cue_end INTEGER;
     ALTER TABLE tracks ADD COLUMN rating INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE tracks ADD COLUMN bookmark_ms INTEGER;",
    // 3: smart playlists you make yourself (rules as JSON) and bookmarks you set.
    "ALTER TABLE playlists ADD COLUMN rules TEXT;
     CREATE TABLE IF NOT EXISTS bookmarks (
         id          INTEGER PRIMARY KEY,
         track_id    INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
         position_ms INTEGER NOT NULL,
         note        TEXT NOT NULL DEFAULT '',
         created_at  INTEGER NOT NULL
     );
     CREATE INDEX IF NOT EXISTS idx_bookmarks_track ON bookmarks(track_id);",
    // 4: chapters set in Yorify (a row with start_ms -1 means "none").
    "CREATE TABLE IF NOT EXISTS chapters (
         track_id INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
         start_ms INTEGER NOT NULL,
         title    TEXT NOT NULL
     );
     CREATE INDEX IF NOT EXISTS idx_chapters_track ON chapters(track_id, start_ms);",
    // 5: what checking a file found: its dynamic range, and a problem if it has one.
    "ALTER TABLE tracks ADD COLUMN dr REAL;
     ALTER TABLE tracks ADD COLUMN problem TEXT;",
    // 6: HDCD found by a file check (1), not found (0), not checked (NULL).
    "ALTER TABLE tracks ADD COLUMN hdcd INTEGER;",
    // 7: what listening to a song found (analysis.rs): tempo, first beat, key,
    // energy and where the sound starts and fades; analyzed is 0 (not yet), 1 or -1 (failed).
    "ALTER TABLE tracks ADD COLUMN analyzed INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE tracks ADD COLUMN bpm REAL;
     ALTER TABLE tracks ADD COLUMN beat_ms REAL;
     ALTER TABLE tracks ADD COLUMN music_key TEXT;
     ALTER TABLE tracks ADD COLUMN energy REAL;
     ALTER TABLE tracks ADD COLUMN intro_ms REAL;
     ALTER TABLE tracks ADD COLUMN outro_ms REAL;",
];

fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    let version: usize = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    for (i, step) in MIGRATIONS.iter().enumerate().skip(version) {
        conn.execute_batch(&format!(
            "BEGIN; {step} PRAGMA user_version = {}; COMMIT;",
            i + 1
        ))?;
    }
    Ok(())
}

impl Db {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch(SCHEMA)?;
        migrate(&conn)?;
        Ok(Db {
            conn: Mutex::new(conn),
        })
    }

    #[cfg(test)]
    pub fn open_memory() -> rusqlite::Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch(SCHEMA)?;
        migrate(&conn)?;
        Ok(Db {
            conn: Mutex::new(conn),
        })
    }

    // ---------- settings ----------

    pub fn get_setting(&self, key: &str) -> Option<String> {
        self.conn
            .lock()
            .query_row("SELECT value FROM settings WHERE key = ?", [key], |r| {
                r.get(0)
            })
            .optional()
            .ok()
            .flatten()
    }

    pub fn set_setting(&self, key: &str, value: &str) -> rusqlite::Result<()> {
        self.conn.lock().execute(
            "INSERT INTO settings(key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [key, value],
        )?;
        Ok(())
    }

    // ---------- folders ----------

    pub fn folders(&self) -> rusqlite::Result<Vec<String>> {
        let c = self.conn.lock();
        let mut st = c.prepare("SELECT path FROM folders ORDER BY path")?;
        let rows = st.query_map([], |r| r.get(0))?;
        rows.collect()
    }

    pub fn add_folder(&self, path: &str) -> rusqlite::Result<()> {
        self.conn
            .lock()
            .execute("INSERT OR IGNORE INTO folders(path) VALUES (?)", [path])?;
        Ok(())
    }

    pub fn remove_folder(&self, path: &str) -> rusqlite::Result<()> {
        self.conn
            .lock()
            .execute("DELETE FROM folders WHERE path = ?", [path])?;
        Ok(())
    }

    // ---------- queries ----------

    pub fn stats(&self) -> rusqlite::Result<Stats> {
        let c = self.conn.lock();
        let (tracks, duration_ms, size_bytes) = c.query_row(
            "SELECT COUNT(*), COALESCE(SUM(duration_ms),0), COALESCE(SUM(size),0) FROM tracks",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let albums = c.query_row("SELECT COUNT(*) FROM albums", [], |r| r.get(0))?;
        let artists = c.query_row(
            "SELECT COUNT(DISTINCT artist COLLATE NOCASE) FROM albums",
            [],
            |r| r.get(0),
        )?;
        Ok(Stats {
            tracks,
            albums,
            artists,
            duration_ms,
            size_bytes,
        })
    }

    pub fn albums(&self, sort: &str) -> rusqlite::Result<Vec<Album>> {
        let order = match sort {
            "artist" => "artist COLLATE NOCASE, year, title COLLATE NOCASE",
            "year" => "year DESC, artist COLLATE NOCASE",
            "recent" => "added_at DESC, artist COLLATE NOCASE, title COLLATE NOCASE",
            _ => "title COLLATE NOCASE",
        };
        let c = self.conn.lock();
        let mut st =
            c.prepare_cached(&format!("SELECT {ALBUM_COLS} FROM albums ORDER BY {order}"))?;
        let rows = st.query_map([], row_to_album)?;
        rows.collect()
    }

    pub fn recent_albums(&self, limit: i64) -> rusqlite::Result<Vec<Album>> {
        let c = self.conn.lock();
        let mut st = c.prepare_cached(&format!(
            "SELECT {ALBUM_COLS} FROM albums ORDER BY added_at DESC, id LIMIT ?"
        ))?;
        let rows = st.query_map([limit], row_to_album)?;
        rows.collect()
    }

    pub fn recently_played_albums(&self, limit: i64) -> rusqlite::Result<Vec<Album>> {
        let c = self.conn.lock();
        let mut st = c.prepare_cached(&format!(
            "SELECT {ALBUM_COLS} FROM albums a JOIN (
                SELECT album_id, MAX(last_played) lp FROM tracks
                WHERE last_played IS NOT NULL GROUP BY album_id
             ) p ON p.album_id = a.id ORDER BY p.lp DESC LIMIT ?"
        ))?;
        let rows = st.query_map([limit], row_to_album)?;
        rows.collect()
    }

    pub fn random_albums(&self, limit: i64) -> rusqlite::Result<Vec<Album>> {
        let c = self.conn.lock();
        let mut st = c.prepare_cached(&format!(
            "SELECT {ALBUM_COLS} FROM albums WHERE has_cover = 1 ORDER BY RANDOM() LIMIT ?"
        ))?;
        let rows = st.query_map([limit], row_to_album)?;
        rows.collect()
    }

    pub fn album(&self, id: i64) -> rusqlite::Result<Option<(Album, Vec<Track>)>> {
        let c = self.conn.lock();
        let album = c
            .query_row(
                &format!("SELECT {ALBUM_COLS} FROM albums WHERE id = ?"),
                [id],
                row_to_album,
            )
            .optional()?;
        let Some(album) = album else { return Ok(None) };
        let mut st = c.prepare_cached(&format!(
            "SELECT {TRACK_COLS} FROM tracks t LEFT JOIN albums a ON a.id = t.album_id
             WHERE t.album_id = ? ORDER BY COALESCE(t.disc_no,1), COALESCE(t.track_no, 9999), t.path"
        ))?;
        let tracks = st
            .query_map([id], row_to_track)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Some((album, tracks)))
    }

    pub fn artists(&self) -> rusqlite::Result<Vec<Artist>> {
        let c = self.conn.lock();
        let mut st = c.prepare_cached(
            "SELECT artist, COUNT(*), SUM(track_count),
                    (SELECT id FROM albums b WHERE b.artist = a.artist COLLATE NOCASE AND b.has_cover = 1
                     ORDER BY b.year DESC LIMIT 1)
             FROM albums a GROUP BY artist COLLATE NOCASE ORDER BY artist COLLATE NOCASE",
        )?;
        let rows = st.query_map([], |r| {
            Ok(Artist {
                name: r.get(0)?,
                album_count: r.get(1)?,
                track_count: r.get(2)?,
                cover_album_id: r.get(3)?,
            })
        })?;
        rows.collect()
    }

    /// Albums credited to an artist, plus their most-played tracks.
    pub fn artist(&self, name: &str) -> rusqlite::Result<(Vec<Album>, Vec<Track>)> {
        let c = self.conn.lock();
        let mut st = c.prepare_cached(&format!(
            "SELECT {ALBUM_COLS} FROM albums WHERE artist = ? COLLATE NOCASE ORDER BY year DESC, title"
        ))?;
        let albums = st
            .query_map([name], row_to_album)?
            .collect::<Result<Vec<_>, _>>()?;
        let mut st = c.prepare_cached(&format!(
            "SELECT {TRACK_COLS} FROM tracks t LEFT JOIN albums a ON a.id = t.album_id
             WHERE t.artist = ?1 COLLATE NOCASE OR t.album_artist = ?1 COLLATE NOCASE
             ORDER BY t.play_count DESC, t.last_played DESC, t.title LIMIT 10"
        ))?;
        let top = st
            .query_map([name], row_to_track)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok((albums, top))
    }

    fn track_order(sort: &str) -> &'static str {
        match sort {
            "artist" => "t.artist COLLATE NOCASE, t.album COLLATE NOCASE, t.disc_no, t.track_no",
            "album" => "t.album COLLATE NOCASE, t.disc_no, t.track_no",
            "recent" => "t.added_at DESC, t.album_id, t.disc_no, t.track_no",
            "plays" => "t.play_count DESC, t.last_played DESC",
            "duration" => "t.duration_ms DESC",
            "rating" => "t.rating DESC, t.play_count DESC, t.title COLLATE NOCASE",
            "year" => "t.year IS NULL, t.year DESC, t.album_id, t.disc_no, t.track_no",
            // Highest resolution first: DSD, then bit depth and sample rate, then bitrate.
            "quality" => "t.codec = 'DSD' DESC, COALESCE(t.bit_depth, 0) DESC, COALESCE(t.sample_rate, 0) DESC, COALESCE(t.bitrate, 0) DESC",
            "bitrate" => "COALESCE(t.bitrate, 0) DESC",
            "format" => "t.codec COLLATE NOCASE, t.title COLLATE NOCASE",
            _ => "t.title COLLATE NOCASE",
        }
    }

    pub fn track_count(&self, filter: &SongFilter) -> rusqlite::Result<i64> {
        let (w, p) = filter.sql();
        self.conn.lock().query_row(
            &format!("SELECT COUNT(*) FROM tracks t WHERE {w}"),
            rusqlite::params_from_iter(p),
            |r| r.get(0),
        )
    }

    pub fn tracks_page(
        &self,
        sort: &str,
        filter: &SongFilter,
        offset: i64,
        limit: i64,
    ) -> rusqlite::Result<Vec<Track>> {
        let (w, mut p) = filter.sql();
        p.push(limit.into());
        p.push(offset.into());
        let c = self.conn.lock();
        let mut st = c.prepare_cached(&format!(
            "SELECT {TRACK_COLS} FROM tracks t LEFT JOIN albums a ON a.id = t.album_id
             WHERE {w} ORDER BY {} LIMIT ? OFFSET ?",
            Self::track_order(sort)
        ))?;
        let rows = st.query_map(rusqlite::params_from_iter(p), row_to_track)?;
        rows.collect()
    }

    pub fn track_ids(&self, sort: &str, filter: &SongFilter) -> rusqlite::Result<Vec<i64>> {
        let (w, p) = filter.sql();
        let c = self.conn.lock();
        let mut st = c.prepare_cached(&format!(
            "SELECT t.id FROM tracks t WHERE {w} ORDER BY {}",
            Self::track_order(sort)
        ))?;
        let rows = st.query_map(rusqlite::params_from_iter(p), |r| r.get(0))?;
        rows.collect()
    }

    /// Formats in the library with their song counts, most common first.
    pub fn formats(&self) -> rusqlite::Result<Vec<(String, i64)>> {
        let c = self.conn.lock();
        let mut st = c.prepare_cached(
            "SELECT codec, COUNT(*) FROM tracks WHERE codec IS NOT NULL GROUP BY codec ORDER BY COUNT(*) DESC",
        )?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect()
    }

    pub fn set_rating(&self, ids: &[i64], rating: i64) -> rusqlite::Result<()> {
        let mut c = self.conn.lock();
        let tx = c.transaction()?;
        {
            let mut st = tx.prepare_cached("UPDATE tracks SET rating = ? WHERE id = ?")?;
            for id in ids {
                st.execute(params![rating.clamp(0, 5), id])?;
            }
        }
        tx.commit()
    }

    /// Songs that look like copies of each other: same title and artist, lengths within 2 s.
    pub fn duplicates(&self) -> rusqlite::Result<Vec<Vec<Track>>> {
        let all: Vec<Track> = {
            let c = self.conn.lock();
            let mut st = c.prepare(&format!(
                "SELECT {TRACK_COLS} FROM tracks t LEFT JOIN albums a ON a.id = t.album_id
                 WHERE (lower(t.title), lower(t.artist)) IN (
                     SELECT lower(title), lower(artist) FROM tracks
                     GROUP BY lower(title), lower(artist) HAVING COUNT(*) > 1)
                 ORDER BY lower(t.title), lower(t.artist), t.duration_ms"
            ))?;
            let rows = st.query_map([], row_to_track)?;
            rows.collect::<Result<_, _>>()?
        };
        let mut groups: Vec<Vec<Track>> = vec![];
        for t in all {
            match groups.last_mut() {
                Some(g)
                    if g[0].title.to_lowercase() == t.title.to_lowercase()
                        && g[0].artist.to_lowercase() == t.artist.to_lowercase()
                        && (t.duration_ms - g.last().unwrap().duration_ms).abs() <= 2000 =>
                {
                    g.push(t)
                }
                _ => groups.push(vec![t]),
            }
        }
        groups.retain(|g| g.len() > 1);
        Ok(groups)
    }

    /// Songs whose file is gone, or sits on a drive that isn't connected.
    pub fn missing(&self) -> rusqlite::Result<Vec<Track>> {
        let all: Vec<Track> = {
            let c = self.conn.lock();
            let mut st = c.prepare(&format!(
                "SELECT {TRACK_COLS} FROM tracks t LEFT JOIN albums a ON a.id = t.album_id ORDER BY t.path"
            ))?;
            let rows = st.query_map([], row_to_track)?;
            rows.collect::<Result<_, _>>()?
        };
        Ok(all
            .into_iter()
            .filter(|t| !Path::new(crate::cue::real_path(&t.path)).exists())
            .collect())
    }

    /// Takes songs out of the library (their files are not touched).
    pub fn remove_tracks(&self, ids: &[i64]) -> rusqlite::Result<()> {
        let mut c = self.conn.lock();
        let tx = c.transaction()?;
        {
            let mut st = tx.prepare_cached("DELETE FROM tracks WHERE id = ?")?;
            for id in ids {
                st.execute([id])?;
            }
        }
        tx.commit()
    }

    pub fn tracks_by_ids(&self, ids: &[i64]) -> rusqlite::Result<Vec<Track>> {
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let c = self.conn.lock();
        let mut out = std::collections::HashMap::with_capacity(ids.len());
        // Chunk to stay below SQLite's parameter limit.
        for chunk in ids.chunks(900) {
            let ph = vec!["?"; chunk.len()].join(",");
            let mut st = c.prepare(&format!(
                "SELECT {TRACK_COLS} FROM tracks t LEFT JOIN albums a ON a.id = t.album_id WHERE t.id IN ({ph})"
            ))?;
            let rows = st.query_map(rusqlite::params_from_iter(chunk.iter()), row_to_track)?;
            for t in rows {
                let t = t?;
                out.insert(t.id, t);
            }
        }
        Ok(ids.iter().filter_map(|id| out.get(id).cloned()).collect())
    }

    pub fn track_path(&self, id: i64) -> rusqlite::Result<Option<String>> {
        self.conn
            .lock()
            .query_row("SELECT path FROM tracks WHERE id = ?", [id], |r| r.get(0))
            .optional()
    }

    /// Where to continue a long file (at least `min_ms` long), if it was left part-way.
    pub fn bookmark(&self, id: i64, min_ms: i64) -> rusqlite::Result<Option<i64>> {
        self.conn
            .lock()
            .query_row(
                "SELECT bookmark_ms FROM tracks WHERE id = ? AND duration_ms >= ?",
                params![id, min_ms],
                |r| r.get(0),
            )
            .optional()
            .map(Option::flatten)
    }

    pub fn set_bookmark(&self, id: i64, ms: Option<i64>) -> rusqlite::Result<()> {
        self.conn
            .lock()
            .execute(
                "UPDATE tracks SET bookmark_ms = ? WHERE id = ?",
                params![ms, id],
            )
            .map(|_| ())
    }

    /// What to decode for a song: its file, and the range for a CUE track.
    pub fn track_source(&self, id: i64) -> rusqlite::Result<Option<TrackSource>> {
        self.conn
            .lock()
            .query_row(
                "SELECT path, cue_start, cue_end, COALESCE(hdcd, 0) FROM tracks WHERE id = ?",
                [id],
                |r| {
                    let path: String = r.get(0)?;
                    let start: Option<i64> = r.get(1)?;
                    let end: Option<i64> = r.get(2)?;
                    let mut src = TrackSource::new(&path, start.map(|s| (s as u64, end.unwrap_or(0) as u64)));
                    src.hdcd = r.get::<_, i64>(3)? == 1;
                    Ok(src)
                },
            )
            .optional()
    }

    pub fn mark_played(&self, id: i64) -> rusqlite::Result<()> {
        let c = self.conn.lock();
        let now = now_secs();
        c.execute(
            "UPDATE tracks SET play_count = play_count + 1, last_played = ? WHERE id = ?",
            params![now, id],
        )?;
        c.execute(
            "INSERT INTO plays(track_id, at) VALUES (?, ?)",
            params![id, now],
        )?;
        Ok(())
    }

    /// ReplayGain values for a track: (track gain, track peak, album gain, album peak).
    #[allow(clippy::type_complexity)]
    pub fn replaygain(
        &self,
        id: i64,
    ) -> Option<(Option<f64>, Option<f64>, Option<f64>, Option<f64>)> {
        self.conn
            .lock()
            .query_row(
                "SELECT rg_track_gain, rg_track_peak, rg_album_gain, rg_album_peak FROM tracks WHERE id = ?",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .ok()
    }

    /// For shuffle by album or folder: each track's album id, or its folder.
    pub fn group_keys(&self, ids: &[i64], folders: bool) -> std::collections::HashMap<i64, String> {
        let c = self.conn.lock();
        let Ok(mut st) = c.prepare_cached("SELECT album_id, path FROM tracks WHERE id = ?") else {
            return std::collections::HashMap::new();
        };
        ids.iter()
            .filter_map(|&id| {
                let (album, path): (i64, String) = st.query_row([id], |r| Ok((r.get(0)?, r.get(1)?))).ok()?;
                let key = if folders {
                    std::path::Path::new(crate::cue::real_path(&path))
                        .parent()
                        .map(|p| p.to_string_lossy().to_string())
                        .unwrap_or_default()
                } else {
                    album.to_string()
                };
                Some((id, key))
            })
            .collect()
    }

    /// The album of the song at `path`.
    pub fn album_of_path(&self, path: &str) -> Option<i64> {
        self.conn
            .lock()
            .query_row("SELECT album_id FROM tracks WHERE path = ?", [path], |r| r.get(0))
            .ok()
    }

    /// (album id, disc, track number) of a track.
    pub fn album_pos(&self, id: i64) -> Option<(i64, Option<i64>, Option<i64>)> {
        self.conn
            .lock()
            .query_row(
                "SELECT album_id, disc_no, track_no FROM tracks WHERE id = ?",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .ok()
    }

    pub fn set_favorite(&self, id: i64, fav: bool) -> rusqlite::Result<()> {
        self.conn.lock().execute(
            "UPDATE tracks SET favorite = ? WHERE id = ?",
            params![fav as i64, id],
        )?;
        Ok(())
    }

    pub fn favorites(&self) -> rusqlite::Result<Vec<Track>> {
        let c = self.conn.lock();
        let mut st = c.prepare_cached(&format!(
            "SELECT {TRACK_COLS} FROM tracks t LEFT JOIN albums a ON a.id = t.album_id
             WHERE t.favorite = 1 ORDER BY t.artist COLLATE NOCASE, t.album, t.track_no"
        ))?;
        let rows = st.query_map([], row_to_track)?;
        rows.collect()
    }

    /// Prefix search over title/artist/album. `"bea abb"` matches "Beatles — Abbey Road".
    pub fn search(&self, q: &str) -> rusqlite::Result<(Vec<Track>, Vec<Album>, Vec<Artist>)> {
        let terms: Vec<String> = q
            .split_whitespace()
            .map(|w| w.replace('"', ""))
            .filter(|w| !w.is_empty())
            .map(|w| format!("\"{w}\"*"))
            .collect();
        if terms.is_empty() {
            return Ok((vec![], vec![], vec![]));
        }
        let fts = terms.join(" ");
        let like = format!("%{}%", q.trim());
        let c = self.conn.lock();

        let mut st = c.prepare_cached(&format!(
            "SELECT {TRACK_COLS} FROM tracks_fts f
             JOIN tracks t ON t.id = f.rowid LEFT JOIN albums a ON a.id = t.album_id
             WHERE tracks_fts MATCH ?1 ORDER BY bm25(tracks_fts, 10.0, 5.0, 3.0, 3.0, 1.0), t.play_count DESC LIMIT 50"
        ))?;
        let tracks = st
            .query_map([&fts], row_to_track)?
            .collect::<Result<Vec<_>, _>>()?;

        let mut st = c.prepare_cached(&format!(
            "SELECT {ALBUM_COLS} FROM albums WHERE id IN (
                SELECT DISTINCT t.album_id FROM tracks_fts f JOIN tracks t ON t.id = f.rowid
                WHERE tracks_fts MATCH ?1 LIMIT 400
             ) AND (title LIKE ?2 OR artist LIKE ?2 OR ?3)
             ORDER BY (title LIKE ?2) DESC, year DESC LIMIT 24"
        ))?;
        // When the query spans several words, the combined FTS match is already precise.
        let multi = terms.len() > 1;
        let albums = st
            .query_map(params![&fts, &like, multi], row_to_album)?
            .collect::<Result<Vec<_>, _>>()?;

        let mut st = c.prepare_cached(
            "SELECT artist, COUNT(*), SUM(track_count), MAX(CASE WHEN has_cover THEN id END)
             FROM albums WHERE artist LIKE ?1 GROUP BY artist COLLATE NOCASE
             ORDER BY (artist LIKE ?2) DESC, SUM(track_count) DESC LIMIT 12",
        )?;
        let prefix = format!("{}%", q.trim());
        let artists = st
            .query_map([&like, &prefix], |r| {
                Ok(Artist {
                    name: r.get(0)?,
                    album_count: r.get(1)?,
                    track_count: r.get(2)?,
                    cover_album_id: r.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok((tracks, albums, artists))
    }

    // ---------- playlists ----------

    pub fn playlists(&self) -> rusqlite::Result<Vec<Playlist>> {
        let mut out: Vec<(Playlist, Option<String>)> = {
            let c = self.conn.lock();
            let mut st = c.prepare_cached(
                "SELECT p.id, p.name, COUNT(pt.track_id), COALESCE(SUM(t.duration_ms), 0), p.rules
                 FROM playlists p
                 LEFT JOIN playlist_tracks pt ON pt.playlist_id = p.id
                 LEFT JOIN tracks t ON t.id = pt.track_id
                 GROUP BY p.id ORDER BY p.name COLLATE NOCASE",
            )?;
            let rows = st.query_map([], |r| {
                let rules: Option<String> = r.get(4)?;
                Ok((
                    Playlist {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        track_count: r.get(2)?,
                        duration_ms: r.get(3)?,
                        smart: rules.is_some(),
                    },
                    rules,
                ))
            })?;
            rows.collect::<Result<_, _>>()?
        };
        for (p, rules) in &mut out {
            if let Some(r) = rules.as_deref().and_then(|j| serde_json::from_str(j).ok()) {
                let tracks = self.rule_tracks(&r)?;
                p.track_count = tracks.len() as i64;
                p.duration_ms = tracks.iter().map(|t| t.duration_ms).sum();
            }
        }
        Ok(out.into_iter().map(|(p, _)| p).collect())
    }

    pub fn create_smart_playlist(&self, name: &str, rules: &crate::rules::Rules) -> rusqlite::Result<i64> {
        let c = self.conn.lock();
        c.execute(
            "INSERT INTO playlists(name, created_at, rules) VALUES (?, ?, ?)",
            params![name, now_secs(), serde_json::to_string(rules).unwrap_or_default()],
        )?;
        Ok(c.last_insert_rowid())
    }

    pub fn playlist_rules(&self, id: i64) -> rusqlite::Result<Option<crate::rules::Rules>> {
        let j: Option<String> = self
            .conn
            .lock()
            .query_row("SELECT rules FROM playlists WHERE id = ?", [id], |r| r.get(0))
            .optional()?
            .flatten();
        Ok(j.and_then(|j| serde_json::from_str(&j).ok()))
    }

    pub fn set_playlist_rules(&self, id: i64, rules: &crate::rules::Rules) -> rusqlite::Result<()> {
        self.conn.lock().execute(
            "UPDATE playlists SET rules = ? WHERE id = ?",
            params![serde_json::to_string(rules).unwrap_or_default(), id],
        )?;
        Ok(())
    }

    // ---------- tree browser ----------

    /// The values one level down in the browser tree, with their song counts.
    /// `levels` is the hierarchy (like genre > artist > album); `path` holds the
    /// values chosen so far, one per level.
    pub fn browse_children(&self, levels: &[String], path: &[String]) -> rusqlite::Result<Vec<(String, i64)>> {
        let Some(level) = levels.get(path.len()) else {
            return Ok(vec![]);
        };
        let Some(expr) = browse_expr(level) else {
            return Ok(vec![]);
        };
        let (filter, args) = browse_filter(levels, path);
        // Numbers sort as numbers, newest first for years and decades.
        let order = match level.as_str() {
            "year" | "decade" => "MAX(t.year) DESC",
            "rating" => "MAX(t.rating) DESC",
            _ => "1 COLLATE NOCASE",
        };
        let c = self.conn.lock();
        let mut st = c.prepare(&format!(
            "SELECT {expr}, COUNT(*) FROM tracks t WHERE {filter} GROUP BY 1 ORDER BY {order} LIMIT 20000"
        ))?;
        let rows = st.query_map(rusqlite::params_from_iter(args), |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect()
    }

    /// The songs under a node of the browser tree.
    pub fn browse_tracks(&self, levels: &[String], path: &[String]) -> rusqlite::Result<Vec<Track>> {
        let (filter, args) = browse_filter(levels, path);
        let c = self.conn.lock();
        let mut st = c.prepare(&format!(
            "SELECT {TRACK_COLS} FROM tracks t LEFT JOIN albums a ON a.id = t.album_id
             WHERE {filter} ORDER BY t.artist COLLATE NOCASE, t.year, t.album_id, t.disc_no, t.track_no LIMIT 20000"
        ))?;
        let rows = st.query_map(rusqlite::params_from_iter(args), row_to_track)?;
        rows.collect()
    }

    /// Songs matching an advanced search (see `query`), and their albums.
    pub fn query_tracks(
        &self,
        filter: &str,
        args: Vec<rusqlite::types::Value>,
    ) -> rusqlite::Result<(Vec<Track>, Vec<Album>)> {
        let c = self.conn.lock();
        let mut st = c.prepare(&format!(
            "SELECT {TRACK_COLS} FROM tracks t LEFT JOIN albums a ON a.id = t.album_id
             WHERE {filter} ORDER BY t.artist COLLATE NOCASE, t.album_id, t.disc_no, t.track_no LIMIT 5000"
        ))?;
        let tracks: Vec<Track> = st
            .query_map(rusqlite::params_from_iter(args.clone()), row_to_track)?
            .collect::<Result<_, _>>()?;
        let mut st = c.prepare(&format!(
            "SELECT {ALBUM_COLS} FROM albums WHERE id IN (SELECT t.album_id FROM tracks t WHERE {filter})
             ORDER BY artist COLLATE NOCASE, year LIMIT 48"
        ))?;
        let albums = st
            .query_map(rusqlite::params_from_iter(args), row_to_album)?
            .collect::<Result<_, _>>()?;
        Ok((tracks, albums))
    }

    pub fn rule_tracks(&self, r: &crate::rules::Rules) -> rusqlite::Result<Vec<Track>> {
        let (filter, args, order, limit) = crate::rules::to_sql(r, now_secs());
        let c = self.conn.lock();
        let mut st = c.prepare(&format!(
            "SELECT {TRACK_COLS} FROM tracks t LEFT JOIN albums a ON a.id = t.album_id
             WHERE {filter} ORDER BY {order} LIMIT {limit}"
        ))?;
        let rows = st.query_map(rusqlite::params_from_iter(args), row_to_track)?;
        rows.collect()
    }

    // ---------- bookmarks ----------

    pub fn bookmarks(&self, track_id: Option<i64>) -> rusqlite::Result<Vec<Bookmark>> {
        let c = self.conn.lock();
        let mut st = c.prepare_cached(
            "SELECT b.id, b.track_id, b.position_ms, b.note, b.created_at, t.title, t.artist, t.album_id,
                    COALESCE(a.has_cover, 0)
             FROM bookmarks b JOIN tracks t ON t.id = b.track_id LEFT JOIN albums a ON a.id = t.album_id
             WHERE ?1 IS NULL OR b.track_id = ?1
             ORDER BY CASE WHEN ?1 IS NULL THEN -b.created_at ELSE b.position_ms END",
        )?;
        let rows = st.query_map([track_id], |r| {
            Ok(Bookmark {
                id: r.get(0)?,
                track_id: r.get(1)?,
                position_ms: r.get(2)?,
                note: r.get(3)?,
                created_at: r.get(4)?,
                title: r.get(5)?,
                artist: r.get(6)?,
                album_id: r.get(7)?,
                has_cover: r.get(8)?,
            })
        })?;
        rows.collect()
    }

    pub fn add_bookmark(&self, track_id: i64, position_ms: i64, note: &str) -> rusqlite::Result<i64> {
        let c = self.conn.lock();
        c.execute(
            "INSERT INTO bookmarks(track_id, position_ms, note, created_at) VALUES (?, ?, ?, ?)",
            params![track_id, position_ms.max(0), note, now_secs()],
        )?;
        Ok(c.last_insert_rowid())
    }

    pub fn delete_bookmark(&self, id: i64) -> rusqlite::Result<()> {
        self.conn.lock().execute("DELETE FROM bookmarks WHERE id = ?", [id])?;
        Ok(())
    }

    /// Gives songs without a rating stars from how often they were played,
    /// compared with the rest of the library: the top tenth get 5, the next
    /// fifth 4, the next third 3, the others 2. Returns how many were rated.
    pub fn auto_rate(&self) -> rusqlite::Result<usize> {
        let mut c = self.conn.lock();
        let tx = c.transaction()?;
        let counts: Vec<i64> = {
            let mut st = tx.prepare("SELECT play_count FROM tracks WHERE play_count > 0 ORDER BY play_count DESC")?;
            let r = st.query_map([], |r| r.get(0))?;
            r.collect::<Result<_, _>>()?
        };
        if counts.is_empty() {
            return Ok(0);
        }
        let at = |f: f64| counts[((counts.len() as f64 * f) as usize).min(counts.len() - 1)];
        let (five, four, three) = (at(0.1), at(0.3), at(0.63));
        let n = tx.execute(
            "UPDATE tracks SET rating = CASE
                WHEN play_count >= ?1 THEN 5 WHEN play_count >= ?2 THEN 4
                WHEN play_count >= ?3 THEN 3 ELSE 2 END
             WHERE rating = 0 AND play_count > 0",
            params![five.max(1), four.max(1), three.max(1)],
        )?;
        tx.commit()?;
        Ok(n)
    }

    pub fn create_playlist(&self, name: &str) -> rusqlite::Result<i64> {
        let c = self.conn.lock();
        c.execute(
            "INSERT INTO playlists(name, created_at) VALUES (?, ?)",
            params![name, now_secs()],
        )?;
        Ok(c.last_insert_rowid())
    }

    pub fn rename_playlist(&self, id: i64, name: &str) -> rusqlite::Result<()> {
        self.conn.lock().execute(
            "UPDATE playlists SET name = ? WHERE id = ?",
            params![name, id],
        )?;
        Ok(())
    }

    pub fn delete_playlist(&self, id: i64) -> rusqlite::Result<()> {
        self.conn
            .lock()
            .execute("DELETE FROM playlists WHERE id = ?", [id])?;
        Ok(())
    }

    pub fn add_to_playlist(&self, id: i64, track_ids: &[i64]) -> rusqlite::Result<()> {
        let mut c = self.conn.lock();
        let tx = c.transaction()?;
        let start: i64 = tx.query_row(
            "SELECT COALESCE(MAX(pos), -1) + 1 FROM playlist_tracks WHERE playlist_id = ?",
            [id],
            |r| r.get(0),
        )?;
        {
            let mut st = tx.prepare(
                "INSERT INTO playlist_tracks(playlist_id, track_id, pos) VALUES (?, ?, ?)",
            )?;
            for (i, t) in track_ids.iter().enumerate() {
                st.execute(params![id, t, start + i as i64])?;
            }
        }
        tx.commit()
    }

    pub fn remove_from_playlist(&self, id: i64, index: i64) -> rusqlite::Result<()> {
        let mut c = self.conn.lock();
        let tx = c.transaction()?;
        tx.execute(
            "DELETE FROM playlist_tracks WHERE rowid = (
                SELECT rowid FROM playlist_tracks WHERE playlist_id = ? ORDER BY pos LIMIT 1 OFFSET ?)",
            params![id, index],
        )?;
        tx.commit()
    }

    /// Moves the song at position `from` to position `to` (drag and drop).
    pub fn move_in_playlist(&self, id: i64, from: usize, to: usize) -> rusqlite::Result<()> {
        let mut c = self.conn.lock();
        let tx = c.transaction()?;
        let mut rows: Vec<i64> = {
            let mut st =
                tx.prepare("SELECT rowid FROM playlist_tracks WHERE playlist_id = ? ORDER BY pos")?;
            let r = st.query_map([id], |r| r.get(0))?;
            r.collect::<Result<_, _>>()?
        };
        if from < rows.len() && to < rows.len() {
            let row = rows.remove(from);
            rows.insert(to, row);
            let mut st = tx.prepare("UPDATE playlist_tracks SET pos = ? WHERE rowid = ?")?;
            for (i, r) in rows.iter().enumerate() {
                st.execute(params![i as i64, r])?;
            }
        }
        drop(rows);
        tx.commit()
    }

    pub fn playlist_tracks(&self, id: i64) -> rusqlite::Result<Vec<Track>> {
        if let Some(r) = self.playlist_rules(id)? {
            return self.rule_tracks(&r);
        }
        let c = self.conn.lock();
        let mut st = c.prepare_cached(&format!(
            "SELECT {TRACK_COLS} FROM playlist_tracks pt
             JOIN tracks t ON t.id = pt.track_id LEFT JOIN albums a ON a.id = t.album_id
             WHERE pt.playlist_id = ? ORDER BY pt.pos"
        ))?;
        let rows = st.query_map([id], row_to_track)?;
        rows.collect()
    }
}

// ---------------- browsing: genres, years, folders, smart playlists ----------------

#[derive(Serialize, Clone, Debug)]
pub struct Group {
    /// Genre name, decade ("1990") or folder path.
    pub key: String,
    pub album_count: i64,
    pub track_count: i64,
    pub cover_album_id: Option<i64>,
    /// Folders: up to four different albums with artwork, for a 2×2 picture.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub covers: Vec<i64>,
    /// Folders: the folder's own cover picture (see `scanner::folder_art`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub art: Option<String>,
}

/// Built-in smart playlists, filled from the library each time they're opened.
pub const SMART: &[&str] = &[
    "most-played-month",
    "recently-added",
    "never-played",
    "forgotten",
    "top-rated",
    "hires",
    "most-played",
];

impl Db {
    pub fn genres(&self) -> rusqlite::Result<Vec<Group>> {
        let c = self.conn.lock();
        let mut st = c.prepare_cached(
            "SELECT t.genre, COUNT(DISTINCT t.album_id), COUNT(*),
                    (SELECT a.id FROM tracks g JOIN albums a ON a.id = g.album_id
                     WHERE g.genre = t.genre COLLATE NOCASE AND a.has_cover = 1
                     ORDER BY a.added_at DESC LIMIT 1)
             FROM tracks t WHERE t.genre IS NOT NULL AND t.genre != ''
             GROUP BY t.genre COLLATE NOCASE ORDER BY COUNT(*) DESC",
        )?;
        let rows = st.query_map([], |r| {
            Ok(Group {
                key: r.get(0)?,
                album_count: r.get(1)?,
                track_count: r.get(2)?,
                cover_album_id: r.get(3)?,
                covers: vec![],
                art: None,
            })
        })?;
        rows.collect()
    }

    pub fn decades(&self) -> rusqlite::Result<Vec<Group>> {
        let c = self.conn.lock();
        let mut st = c.prepare_cached(
            "SELECT (year / 10) * 10 AS d, COUNT(*), SUM(track_count),
                    (SELECT b.id FROM albums b WHERE b.year / 10 * 10 = (a.year / 10) * 10 AND b.has_cover = 1
                     ORDER BY b.year DESC LIMIT 1)
             FROM albums a WHERE year IS NOT NULL AND year > 0 GROUP BY d ORDER BY d DESC",
        )?;
        let rows = st.query_map([], |r| {
            Ok(Group {
                key: r.get::<_, i64>(0)?.to_string(),
                album_count: r.get(1)?,
                track_count: r.get(2)?,
                cover_album_id: r.get(3)?,
                covers: vec![],
                art: None,
            })
        })?;
        rows.collect()
    }

    /// Albums in a genre (`kind` = "genre") or a decade (`kind` = "decade").
    pub fn albums_where(&self, kind: &str, key: &str) -> rusqlite::Result<Vec<Album>> {
        let c = self.conn.lock();
        let (sql, arg): (String, rusqlite::types::Value) = match kind {
            "genre" => (
                format!(
                    "SELECT {ALBUM_COLS} FROM albums WHERE id IN
                     (SELECT DISTINCT album_id FROM tracks WHERE genre = ? COLLATE NOCASE)
                     ORDER BY artist COLLATE NOCASE, year"
                ),
                key.to_string().into(),
            ),
            _ => (
                format!("SELECT {ALBUM_COLS} FROM albums WHERE year / 10 * 10 = ? ORDER BY year, artist COLLATE NOCASE"),
                key.parse::<i64>().unwrap_or(0).into(),
            ),
        };
        let mut st = c.prepare(&sql)?;
        let rows = st.query_map([arg], row_to_album)?;
        rows.collect()
    }

    /// Every song inside `dir` and its sub-folders, in path order, and the
    /// prefix (`dir` with a trailing separator) their paths start with.
    fn songs_under(&self, dir: &str) -> rusqlite::Result<(String, Vec<Track>)> {
        let c = self.conn.lock();
        let sep = if dir.contains('\\') && !dir.contains('/') {
            '\\'
        } else {
            '/'
        };
        let prefix = if dir.ends_with(sep) {
            dir.to_string()
        } else {
            format!("{dir}{sep}")
        };
        // Windows paths are full of backslashes, the LIKE escape character, so
        // they are escaped too (before 1.4.1 every Windows folder looked empty).
        let like = format!("{}%", prefix.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
        let mut st = c.prepare_cached(&format!(
            "SELECT {TRACK_COLS} FROM tracks t LEFT JOIN albums a ON a.id = t.album_id
             WHERE t.path LIKE ?1 ESCAPE '\\' ORDER BY t.path"
        ))?;
        let all = st
            .query_map([&like], row_to_track)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok((prefix, all))
    }

    /// Every song inside `dir`, sub-folders included (a folder played as a playlist).
    pub fn folder_tracks(&self, dir: &str) -> rusqlite::Result<Vec<Track>> {
        Ok(self.songs_under(dir)?.1)
    }

    /// Sub-folders (with song counts) and songs directly inside `dir`.
    pub fn folder(&self, dir: &str) -> rusqlite::Result<(Vec<Group>, Vec<Track>)> {
        let (prefix, all) = self.songs_under(dir)?;
        let mut subs: Vec<Group> = vec![];
        let mut here = vec![];
        for t in all {
            let rest = &t.path[prefix.len()..];
            match rest.find(['/', '\\']) {
                None => here.push(t),
                Some(i) => {
                    let name = &rest[..i];
                    match subs.last_mut() {
                        Some(g) if g.key == name => {
                            g.track_count += 1;
                            if g.cover_album_id.is_none() && t.has_cover {
                                g.cover_album_id = Some(t.album_id);
                            }
                            if t.has_cover && g.covers.len() < 4 && !g.covers.contains(&t.album_id) {
                                g.covers.push(t.album_id);
                            }
                        }
                        _ => subs.push(Group {
                            key: name.to_string(),
                            album_count: 0,
                            track_count: 1,
                            cover_album_id: t.has_cover.then_some(t.album_id),
                            covers: if t.has_cover { vec![t.album_id] } else { vec![] },
                            art: None,
                        }),
                    }
                }
            }
        }
        Ok((subs, here))
    }

    pub fn smart_playlist(&self, id: &str) -> rusqlite::Result<Vec<Track>> {
        let month_ago = now_secs() - 30 * 86_400;
        let quarter_ago = now_secs() - 90 * 86_400;
        let (filter, order) = match id {
            "most-played-month" => (
                format!("t.id IN (SELECT track_id FROM plays WHERE at >= {month_ago})"),
                format!("(SELECT COUNT(*) FROM plays p WHERE p.track_id = t.id AND p.at >= {month_ago}) DESC"),
            ),
            "recently-added" => (format!("t.added_at >= {month_ago}"), "t.added_at DESC, t.album_id, t.disc_no, t.track_no".into()),
            "never-played" => ("t.play_count = 0".into(), "RANDOM()".into()),
            // Songs you played a lot, but not in the last three months.
            "forgotten" => (
                format!("t.play_count >= 3 AND (t.last_played IS NULL OR t.last_played < {quarter_ago})"),
                "t.play_count DESC".into(),
            ),
            "top-rated" => (
                "t.rating >= 4".into(),
                "t.rating DESC, t.play_count DESC, t.artist COLLATE NOCASE".into(),
            ),
            "hires" => (
                "(t.bit_depth > 16 OR t.sample_rate > 48000 OR t.codec = 'DSD')".into(),
                "t.artist COLLATE NOCASE, t.album_id, t.disc_no, t.track_no".into(),
            ),
            _ => ("t.play_count > 0".into(), "t.play_count DESC, t.last_played DESC".into()), // most-played (all time)
        };
        let c = self.conn.lock();
        let mut st = c.prepare(&format!(
            "SELECT {TRACK_COLS} FROM tracks t LEFT JOIN albums a ON a.id = t.album_id
             WHERE {filter} ORDER BY {order} LIMIT 200"
        ))?;
        let rows = st.query_map([], row_to_track)?;
        rows.collect()
    }

    pub fn track_ids_by_paths(&self, paths: &[String]) -> rusqlite::Result<Vec<Option<i64>>> {
        let c = self.conn.lock();
        let mut st = c.prepare_cached("SELECT id FROM tracks WHERE path = ?")?;
        paths
            .iter()
            .map(|p| st.query_row([p], |r| r.get(0)).optional())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add(db: &Db, id: i64, path: &str) {
        db.conn
            .lock()
            .execute(
                "INSERT INTO tracks (id, path, mtime, size, title, artist, album, duration_ms, album_id, added_at)
                 VALUES (?1, ?2, 0, 0, 'Song', 'Artist', 'Album', 1000, 1, 0)",
                rusqlite::params![id, path],
            )
            .unwrap();
    }

    #[test]
    fn folders_with_windows_and_unix_paths() {
        let db = Db::open_memory().unwrap();
        // Windows: backslashes, and names with the LIKE wildcards % and _.
        add(&db, 1, r"C:\Music\Playlists\Road_trip\a.flac");
        add(&db, 2, r"C:\Music\Playlists\Road_trip\b.flac");
        add(&db, 3, r"C:\Music\Playlists\100% Chill\c.mp3");
        add(&db, 4, r"C:\Music\Playlists\100% Chill\Live\d.mp3");
        add(&db, 5, r"C:\Music\Playlists\loose.mp3");
        add(&db, 6, r"C:\Music\PlaylistsOld\x.mp3");
        add(&db, 7, r"C:\Music\Playlists\RoadXtrip\y.mp3");
        // Unix.
        add(&db, 8, "/home/me/Music/Mix/e.ogg");

        let (subs, here) = db.folder(r"C:\Music\Playlists").unwrap();
        let names: Vec<(&str, i64)> = subs.iter().map(|g| (g.key.as_str(), g.track_count)).collect();
        assert_eq!(names, [("100% Chill", 2), ("RoadXtrip", 1), ("Road_trip", 2)]);
        assert_eq!(here.iter().map(|t| t.id).collect::<Vec<_>>(), [5]);

        // A folder as a playlist: its songs and those of its sub-folders.
        let ids = |v: Vec<Track>| v.iter().map(|t| t.id).collect::<Vec<_>>();
        assert_eq!(ids(db.folder_tracks(r"C:\Music\Playlists\100% Chill").unwrap()), [4, 3]);
        assert_eq!(ids(db.folder_tracks(r"C:\Music\Playlists\Road_trip\").unwrap()), [1, 2]);
        assert_eq!(ids(db.folder_tracks("/home/me/Music").unwrap()), [8]);
    }
}
