//! Brings likes, listening history and playlists over from Spotify and
//! Apple Music, matched to the songs in the library by artist and title.
//!
//! Spotify: an Exportify CSV per playlist ("Liked Songs" becomes favorites),
//! the extended streaming history (`Streaming_History_Audio_*.json`), the
//! account data (`StreamingHistory*.json`, `YourLibrary.json`,
//! `Playlist*.json`), or the ZIP they came in. Apple Music: the
//! `Library.xml` that Music or iTunes exports (loved songs, play counts,
//! ratings, playlists), and the "Apple Music Play Activity" CSV from Apple's
//! privacy download. Nothing is sent anywhere.

use crate::db::Db;
use rusqlite::params;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

/// A play shorter than this didn't count (Spotify's own rule).
const MIN_PLAY_MS: i64 = 30_000;

#[derive(Debug, Clone, PartialEq)]
pub enum What {
    Like,
    /// One play, at a time in seconds.
    Play(i64),
    /// A total from a library file, with the last time played.
    Count(i64, Option<i64>),
    /// A star rating, 1 to 5.
    Rating(i64),
    /// A song in a playlist, in order.
    InPlaylist(String),
}

#[derive(Debug, Clone)]
pub struct Item {
    pub artist: String,
    pub title: String,
    pub what: What,
}

#[derive(Serialize, Debug, Default)]
pub struct Summary {
    pub likes: usize,
    pub plays: usize,
    pub counts: usize,
    pub playlists: Vec<String>,
    /// Songs found in the library, and songs that weren't (artist, title), most mentioned first.
    pub matched: usize,
    pub missing_total: usize,
    pub missing: Vec<(String, String)>,
    /// Files that weren't recognized.
    pub skipped: Vec<String>,
}

// ---------------- reading the files ----------------

/// Reads every file (and every file inside a ZIP).
pub fn read_files(paths: &[String]) -> (Vec<Item>, Vec<String>) {
    let mut items = vec![];
    let mut skipped = vec![];
    for p in paths {
        let path = Path::new(p);
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let Ok(bytes) = std::fs::read(path) else {
            skipped.push(name);
            continue;
        };
        if name.to_lowercase().ends_with(".zip") {
            let Ok(mut zip) = zip::ZipArchive::new(std::io::Cursor::new(bytes)) else {
                skipped.push(name);
                continue;
            };
            let mut found = false;
            for i in 0..zip.len() {
                let Ok(mut f) = zip.by_index(i) else { continue };
                let Ok(full) = f.name() else { continue };
                let inner = full.rsplit('/').next().unwrap_or("").to_string();
                let lower = inner.to_lowercase();
                if !(lower.ends_with(".json") || lower.ends_with(".csv") || lower.ends_with(".xml")) || f.size() > 512 << 20 {
                    continue;
                }
                let mut b = vec![];
                if f.read_to_end(&mut b).is_ok() {
                    if let Some(mut got) = read_one(&inner, &b) {
                        found = true;
                        items.append(&mut got);
                    }
                }
            }
            if !found {
                skipped.push(name);
            }
        } else {
            match read_one(&name, &bytes) {
                Some(mut got) => items.append(&mut got),
                None => skipped.push(name),
            }
        }
    }
    (items, skipped)
}

/// One file: `None` when it isn't a kind Yorify knows.
pub fn read_one(name: &str, bytes: &[u8]) -> Option<Vec<Item>> {
    let text = String::from_utf8_lossy(bytes);
    let text = text.trim_start_matches('\u{feff}');
    let lower = name.to_lowercase();
    if lower.ends_with(".json") {
        let v: Value = serde_json::from_str(text).ok()?;
        return spotify_json(&v);
    }
    if lower.ends_with(".csv") {
        return csv_items(text, name);
    }
    if lower.ends_with(".xml") && text.contains("<plist") {
        return apple_library(text);
    }
    None
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").trim().to_string()
}

fn spotify_json(v: &Value) -> Option<Vec<Item>> {
    let mut out = vec![];
    if let Some(list) = v.as_array() {
        for e in list {
            // Extended streaming history.
            if e.get("ms_played").is_some() {
                let title = s(e, "master_metadata_track_name");
                let ms = e.get("ms_played").and_then(Value::as_i64).unwrap_or(0);
                if title.is_empty() || ms < MIN_PLAY_MS {
                    continue;
                }
                if let Some(at) = time(&s(e, "ts")) {
                    out.push(Item { artist: s(e, "master_metadata_album_artist_name"), title, what: What::Play(at) });
                }
            // Account data streaming history.
            } else if e.get("msPlayed").is_some() {
                let ms = e.get("msPlayed").and_then(Value::as_i64).unwrap_or(0);
                let title = s(e, "trackName");
                if title.is_empty() || ms < MIN_PLAY_MS {
                    continue;
                }
                if let Some(at) = time(&s(e, "endTime")) {
                    out.push(Item { artist: s(e, "artistName"), title, what: What::Play(at) });
                }
            }
        }
        let known = list.iter().any(|e| e.get("ms_played").is_some() || e.get("msPlayed").is_some());
        return known.then_some(out);
    }
    let obj = v.as_object()?;
    let mut known = false;
    // YourLibrary.json: liked songs.
    if let Some(tracks) = obj.get("tracks").and_then(Value::as_array) {
        known = true;
        for t in tracks {
            let title = s(t, "track");
            if !title.is_empty() {
                out.push(Item { artist: s(t, "artist"), title, what: What::Like });
            }
        }
    }
    // Playlist1.json.
    if let Some(lists) = obj.get("playlists").and_then(Value::as_array) {
        known = true;
        for l in lists {
            let pname = s(l, "name");
            for it in l.get("items").and_then(Value::as_array).into_iter().flatten() {
                let Some(t) = it.get("track").filter(|t| t.is_object()) else { continue };
                let title = s(t, "trackName");
                if !title.is_empty() && !pname.is_empty() {
                    out.push(Item { artist: s(t, "artistName"), title, what: What::InPlaylist(pname.clone()) });
                }
            }
        }
    }
    known.then_some(out)
}

/// A CSV from Exportify (a playlist, or Liked Songs) or Apple's play activity.
fn csv_items(text: &str, name: &str) -> Option<Vec<Item>> {
    let rows = parse_csv(text);
    let header: Vec<String> = rows.first()?.iter().map(|h| h.trim().to_lowercase()).collect();
    let col = |names: &[&str]| names.iter().find_map(|n| header.iter().position(|h| h == n));
    let title = col(&["track name", "song name", "title", "content name"])?;
    let artist = col(&["artist name(s)", "artist name", "artist", "container artist name"]);
    let stem = Path::new(name).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let get = |r: &Vec<String>, i: Option<usize>| i.and_then(|i| r.get(i)).map(|s| s.trim().to_string()).unwrap_or_default();
    let mut out = vec![];
    // Apple's play activity: one row per play.
    if let Some(when) = col(&["event start timestamp", "event received timestamp", "play date utc"]) {
        let ms = col(&["play duration milliseconds", "media duration in milliseconds"]);
        let kind = col(&["event type"]);
        for r in rows.iter().skip(1) {
            let t = get(r, Some(title));
            if t.is_empty() || get(r, kind).to_uppercase().contains("LYRIC") {
                continue;
            }
            if let Some(ms) = ms.and_then(|i| r.get(i)).and_then(|m| m.trim().parse::<i64>().ok()) {
                if ms < MIN_PLAY_MS {
                    continue;
                }
            }
            if let Some(at) = time(&get(r, Some(when))) {
                out.push(Item { artist: first_artist(&get(r, artist)), title: t, what: What::Play(at) });
            }
        }
        return Some(out);
    }
    // Exportify: Liked Songs are likes, every other file is a playlist named after it.
    let liked = norm(&stem).starts_with("likedsongs") || norm(&stem) == "yourlibrary";
    let pname = stem.replace('_', " ").trim().to_string();
    for r in rows.iter().skip(1) {
        let t = get(r, Some(title));
        if t.is_empty() {
            continue;
        }
        let what = if liked { What::Like } else { What::InPlaylist(pname.clone()) };
        out.push(Item { artist: first_artist(&get(r, artist)), title: t, what });
    }
    Some(out)
}

/// RFC 4180: quoted fields may hold commas, quotes ("") and line breaks.
pub fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let mut rows = vec![];
    let mut row = vec![];
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    field.push('"');
                    chars.next();
                }
                '"' => quoted = false,
                _ => field.push(c),
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => quoted = true,
            ',' => row.push(std::mem::take(&mut field)),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut field));
                if row.iter().any(|f| !f.is_empty()) {
                    rows.push(std::mem::take(&mut row));
                } else {
                    row.clear();
                }
            }
            _ => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

/// Apple Music's or iTunes' Library.xml (a property list).
fn apple_library(text: &str) -> Option<Vec<Item>> {
    let root = plist(text)?;
    let tracks = root.get("Tracks")?.as_object()?;
    let mut out = vec![];
    let mut names: HashMap<i64, (String, String)> = HashMap::new();
    for t in tracks.values() {
        let title = s(t, "Name");
        let artist = s(t, "Artist");
        if title.is_empty() || t.get("Podcast").is_some() || t.get("Movie").is_some() {
            continue;
        }
        if let Some(id) = t.get("Track ID").and_then(Value::as_i64) {
            names.insert(id, (artist.clone(), title.clone()));
        }
        let yes = |k: &str| t.get(k).and_then(Value::as_bool).unwrap_or(false);
        if yes("Loved") || yes("Favorited") {
            out.push(Item { artist: artist.clone(), title: title.clone(), what: What::Like });
        }
        let n = t.get("Play Count").and_then(Value::as_i64).unwrap_or(0);
        if n > 0 {
            let last = time(&s(t, "Play Date UTC"));
            out.push(Item { artist: artist.clone(), title: title.clone(), what: What::Count(n, last) });
        }
        // 0–100 in steps of 20; computed ratings (from the album) don't count.
        let r = t.get("Rating").and_then(Value::as_i64).unwrap_or(0);
        if r >= 20 && !yes("Rating Computed") {
            out.push(Item { artist, title, what: What::Rating((r / 20).clamp(1, 5)) });
        }
    }
    for l in root.get("Playlists").and_then(Value::as_array).into_iter().flatten() {
        // The whole library, built-in lists, folders and smart playlists are left out.
        let skip = ["Master", "Distinguished Kind", "Smart Info", "Folder"].iter().any(|k| l.get(*k).is_some());
        let name = s(l, "Name");
        if skip || name.is_empty() {
            continue;
        }
        for it in l.get("Playlist Items").and_then(Value::as_array).into_iter().flatten() {
            if let Some((a, t)) = it.get("Track ID").and_then(Value::as_i64).and_then(|id| names.get(&id)) {
                out.push(Item { artist: a.clone(), title: t.clone(), what: What::InPlaylist(name.clone()) });
            }
        }
    }
    Some(out)
}

/// A small reader for XML property lists: dict, array, string, integer,
/// real, date, true and false. Enough for a music library.
pub fn plist(text: &str) -> Option<Value> {
    let mut p = Plist { s: text, i: 0 };
    loop {
        let tag = p.next_tag()?;
        if tag == "plist" {
            break;
        }
    }
    p.value()
}

struct Plist<'a> {
    s: &'a str,
    i: usize,
}

impl Plist<'_> {
    /// The next tag name, skipping text, declarations and comments ("/dict" for a closing tag).
    fn next_tag(&mut self) -> Option<String> {
        loop {
            let at = self.s[self.i..].find('<')? + self.i;
            let end = self.s[at..].find('>')? + at;
            self.i = end + 1;
            let inner = &self.s[at + 1..end];
            if inner.starts_with('?') || inner.starts_with('!') {
                continue;
            }
            return Some(inner.split_whitespace().next().unwrap_or("").to_string());
        }
    }
    fn text_until(&mut self, close: &str) -> Option<String> {
        let end = self.s[self.i..].find(close)? + self.i;
        let raw = &self.s[self.i..end];
        self.i = end + close.len();
        Some(unescape(raw))
    }
    fn value(&mut self) -> Option<Value> {
        let tag = self.next_tag()?;
        self.value_of(&tag)
    }
    fn value_of(&mut self, tag: &str) -> Option<Value> {
        Some(match tag {
            "dict" => {
                let mut m = serde_json::Map::new();
                loop {
                    let t = self.next_tag()?;
                    if t == "/dict" {
                        break;
                    }
                    if t != "key" {
                        return None;
                    }
                    let k = self.text_until("</key>")?;
                    let vt = self.next_tag()?;
                    m.insert(k, self.value_of(&vt)?);
                }
                Value::Object(m)
            }
            "dict/" => Value::Object(Default::default()),
            "array" => {
                let mut a = vec![];
                loop {
                    let t = self.next_tag()?;
                    if t == "/array" {
                        break;
                    }
                    a.push(self.value_of(&t)?);
                }
                Value::Array(a)
            }
            "array/" => Value::Array(vec![]),
            "string" => Value::String(self.text_until("</string>")?),
            "string/" => Value::String(String::new()),
            "date" => Value::String(self.text_until("</date>")?),
            "integer" => Value::from(self.text_until("</integer>")?.trim().parse::<i64>().unwrap_or(0)),
            "real" => Value::from(self.text_until("</real>")?.trim().parse::<f64>().unwrap_or(0.0)),
            "data" => {
                self.text_until("</data>")?;
                Value::Null
            }
            "true/" => Value::Bool(true),
            "false/" => Value::Bool(false),
            _ => return None,
        })
    }
}

fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let Some(end) = rest[at..].find(';') else {
            out.push_str(&rest[at..]);
            return out;
        };
        let ent = &rest[at + 1..at + end];
        match ent {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            _ => {
                let n = ent
                    .strip_prefix("#x")
                    .and_then(|h| u32::from_str_radix(h, 16).ok())
                    .or_else(|| ent.strip_prefix('#').and_then(|d| d.parse().ok()));
                match n.and_then(char::from_u32) {
                    Some(c) => out.push(c),
                    None => out.push_str(&rest[at..at + end + 1]),
                }
            }
        }
        rest = &rest[at + end + 1..];
    }
    out.push_str(rest);
    out
}

/// "2023-04-01T12:30:00Z", "2023-04-01 12:30" and the like, as seconds (UTC).
pub fn time(s: &str) -> Option<i64> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(t) = chrono::DateTime::parse_from_rfc3339(s) {
        return Some(t.timestamp());
    }
    let plain = s.trim_end_matches('Z').replace('T', " ");
    let plain = plain.split('.').next().unwrap_or("");
    for f in ["%Y-%m-%d %H:%M:%S", "%Y-%m-%d %H:%M"] {
        if let Ok(t) = chrono::NaiveDateTime::parse_from_str(plain, f) {
            return Some(t.and_utc().timestamp());
        }
    }
    None
}

// ---------------- matching ----------------

/// Letters and digits only, lower case.
fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

/// "Artist A, Artist B" and "A feat. B" are matched by the first artist.
fn first_artist(s: &str) -> String {
    let lower = s.to_lowercase();
    let mut end = s.len();
    for sep in [", ", "; ", " feat. ", " feat ", " ft. ", " & ", " x ", " with "] {
        if let Some(i) = lower.find(sep) {
            end = end.min(i);
        }
    }
    s[..end].trim().to_string()
}

/// A title without "(feat. …)", "- Remastered 2011", "[Live]" and the like.
fn title_key(s: &str) -> String {
    let lower = s.to_lowercase().replace(" & ", " and ");
    let mut t = lower.as_str();
    for sep in [" - ", " – ", " — "] {
        if let Some(i) = t.find(sep) {
            let tail = &t[i + sep.len()..];
            if ["remaster", "live", "mono", "stereo", "version", "edit", "mix", "bonus", "deluxe", "single", "from "]
                .iter()
                .any(|w| tail.contains(w))
            {
                t = &t[..i];
            }
        }
    }
    let mut out = String::new();
    let mut depth = 0;
    for c in t.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1i32).max(0),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    let k = norm(&out);
    if k.is_empty() { norm(t) } else { k }
}

struct Library {
    /// (artist, title) → song, and title → songs.
    exact: HashMap<(String, String), i64>,
    by_title: HashMap<String, Vec<(String, i64)>>,
}

fn library(db: &Db) -> rusqlite::Result<Library> {
    let c = db.conn.lock();
    let mut st = c.prepare("SELECT id, title, artist, COALESCE(album_artist, '') FROM tracks WHERE external = 0 ORDER BY id")?;
    let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))?;
    let mut lib = Library { exact: HashMap::new(), by_title: HashMap::new() };
    for row in rows.flatten() {
        let (id, title, artist, album_artist) = row;
        let t = title_key(&title);
        for a in [&artist, &album_artist] {
            if a.is_empty() {
                continue;
            }
            lib.exact.entry((norm(&first_artist(a)), t.clone())).or_insert(id);
            lib.exact.entry((norm(a), t.clone())).or_insert(id);
        }
        lib.by_title.entry(t).or_default().push((norm(&artist), id));
    }
    Ok(lib)
}

impl Library {
    fn find(&self, artist: &str, title: &str) -> Option<i64> {
        let t = title_key(title);
        let a = norm(&first_artist(artist));
        if let Some(id) = self.exact.get(&(a.clone(), t.clone())) {
            return Some(*id);
        }
        let same = self.by_title.get(&t)?;
        // The artist named a little differently ("The Beatles" and "Beatles").
        if !a.is_empty() {
            if let Some((_, id)) = same.iter().find(|(x, _)| x.contains(&a) || (!x.is_empty() && a.contains(x.as_str()))) {
                return Some(*id);
            }
        }
        // No artist given (some Apple exports): only a title that is unique.
        (a.is_empty() && same.len() == 1).then(|| same[0].1)
    }
}

/// Matches the items and writes them: favorites, plays, counts, ratings and new playlists.
pub fn apply(db: &Db, items: &[Item]) -> rusqlite::Result<Summary> {
    let lib = library(db)?;
    let mut sum = Summary::default();
    let mut missing: HashMap<(String, String), (usize, String, String)> = HashMap::new();
    let mut found: std::collections::HashSet<i64> = Default::default();
    let mut playlists: Vec<(String, Vec<i64>)> = vec![];
    let mut c = db.conn.lock();
    let tx = c.transaction()?;
    for it in items {
        let Some(id) = lib.find(&it.artist, &it.title) else {
            let e = missing
                .entry((norm(&it.artist), title_key(&it.title)))
                .or_insert((0, it.artist.clone(), it.title.clone()));
            e.0 += 1;
            continue;
        };
        found.insert(id);
        match &it.what {
            What::Like => {
                tx.execute("UPDATE tracks SET favorite = 1 WHERE id = ?1", [id])?;
                sum.likes += 1;
            }
            What::Play(at) => {
                let n = tx.execute(
                    "INSERT INTO plays (track_id, at) SELECT ?1, ?2
                     WHERE NOT EXISTS (SELECT 1 FROM plays WHERE track_id = ?1 AND ABS(at - ?2) < 60)",
                    params![id, at],
                )?;
                if n > 0 {
                    tx.execute(
                        "UPDATE tracks SET play_count = play_count + 1,
                            last_played = CASE WHEN last_played IS NULL OR ?2 > last_played THEN ?2 ELSE last_played END
                         WHERE id = ?1",
                        params![id, at],
                    )?;
                    sum.plays += 1;
                }
            }
            What::Count(n, last) => {
                tx.execute(
                    "UPDATE tracks SET play_count = MAX(play_count, ?2),
                        last_played = CASE WHEN ?3 IS NOT NULL AND (last_played IS NULL OR ?3 > last_played) THEN ?3 ELSE last_played END
                     WHERE id = ?1",
                    params![id, n, last],
                )?;
                sum.counts += 1;
            }
            What::Rating(r) => {
                tx.execute("UPDATE tracks SET rating = ?2 WHERE id = ?1 AND rating = 0", params![id, r])?;
            }
            What::InPlaylist(name) => match playlists.iter_mut().find(|(n, _)| n == name) {
                Some((_, ids)) => ids.push(id),
                None => playlists.push((name.clone(), vec![id])),
            },
        }
    }
    tx.commit()?;
    drop(c);
    for (name, ids) in playlists {
        let pid = db.create_playlist(&name)?;
        db.add_to_playlist(pid, &ids)?;
        sum.playlists.push(name);
    }
    sum.matched = found.len();
    let mut miss: Vec<_> = missing.into_values().collect();
    miss.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    sum.missing_total = miss.len();
    sum.missing = miss.into_iter().take(500).map(|(_, a, t)| (a, t)).collect();
    Ok(sum)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_csv_with_quotes() {
        let rows = parse_csv("a,b\n\"x, y\",\"say \"\"hi\"\"\"\n\"two\nlines\",z\n");
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1], vec!["x, y", "say \"hi\""]);
        assert_eq!(rows[2][0], "two\nlines");
    }

    #[test]
    fn reads_exportify_and_history() {
        let csv = "\"Track URI\",\"Track Name\",\"Artist Name(s)\",\"Album Name\"\n\"spotify:track:1\",\"Song A\",\"Ann, Bob\",\"X\"\n";
        let liked = read_one("Liked_Songs.csv", csv.as_bytes()).unwrap();
        assert_eq!(liked[0].what, What::Like);
        assert_eq!(liked[0].artist, "Ann");
        let list = read_one("Road_Trip.csv", csv.as_bytes()).unwrap();
        assert_eq!(list[0].what, What::InPlaylist("Road Trip".into()));

        let json = r#"[{"ts":"2023-04-01T12:30:00Z","ms_played":200000,"master_metadata_track_name":"Song A","master_metadata_album_artist_name":"Ann"},
                      {"ts":"2023-04-01T12:40:00Z","ms_played":5000,"master_metadata_track_name":"Skipped","master_metadata_album_artist_name":"Ann"}]"#;
        let plays = read_one("Streaming_History_Audio_2023.json", json.as_bytes()).unwrap();
        assert_eq!(plays.len(), 1);
        assert_eq!(plays[0].what, What::Play(1_680_352_200));

        let old = r#"[{"endTime":"2023-04-01 12:30","artistName":"Ann","trackName":"Song A","msPlayed":180000}]"#;
        assert_eq!(read_one("StreamingHistory_music_0.json", old.as_bytes()).unwrap()[0].what, What::Play(1_680_352_200));
        assert!(read_one("other.json", b"{\"a\":1}").is_none());
    }

    #[test]
    fn reads_apple_library() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Tracks</key><dict>
    <key>101</key><dict><key>Track ID</key><integer>101</integer><key>Name</key><string>Rock &amp; Roll</string>
      <key>Artist</key><string>Led Zeppelin</string><key>Play Count</key><integer>12</integer>
      <key>Play Date UTC</key><date>2020-01-02T03:04:05Z</date><key>Loved</key><true/><key>Rating</key><integer>80</integer></dict>
    <key>102</key><dict><key>Track ID</key><integer>102</integer><key>Name</key><string>Other</string><key>Artist</key><string>X</string></dict>
  </dict>
  <key>Playlists</key><array>
    <dict><key>Name</key><string>Library</string><key>Master</key><true/><key>Playlist Items</key><array><dict><key>Track ID</key><integer>101</integer></dict></array></dict>
    <dict><key>Name</key><string>Driving</string><key>Playlist Items</key><array>
      <dict><key>Track ID</key><integer>102</integer></dict><dict><key>Track ID</key><integer>101</integer></dict></array></dict>
  </array>
</dict></plist>"#;
        let items = read_one("Library.xml", xml.as_bytes()).unwrap();
        assert!(items.iter().any(|i| i.title == "Rock & Roll" && i.what == What::Like));
        assert!(items.iter().any(|i| i.what == What::Count(12, Some(1_577_934_245))));
        assert!(items.iter().any(|i| i.what == What::Rating(4)));
        let list: Vec<_> = items.iter().filter(|i| i.what == What::InPlaylist("Driving".into())).map(|i| i.title.as_str()).collect();
        assert_eq!(list, ["Other", "Rock & Roll"]);
        assert!(!items.iter().any(|i| i.what == What::InPlaylist("Library".into())));
    }

    #[test]
    fn titles_match_loosely() {
        assert_eq!(title_key("Help! - Remastered 2009"), title_key("Help!"));
        assert_eq!(title_key("Song (feat. Someone)"), title_key("song"));
        assert_ne!(title_key("Song - Part Two"), title_key("Song"));
        assert_eq!(first_artist("Simon & Garfunkel"), "Simon");
    }

    #[test]
    fn writes_what_matches() {
        let dir = std::env::temp_dir().join(format!("yorify-import-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Db::open(&dir.join("t.db")).unwrap();
        {
            let c = db.conn.lock();
            for (id, title, artist) in [(1, "Help!", "The Beatles"), (2, "Rock & Roll", "Led Zeppelin"), (3, "Song", "Ann")] {
                c.execute(
                    "INSERT INTO tracks (id, path, mtime, size, title, artist, album, duration_ms, album_id, added_at)
                     VALUES (?1, ?2, 0, 0, ?3, ?4, 'Al', 200000, 7, 0)",
                    params![id, format!("/m/{id}.flac"), title, artist],
                )
                .unwrap();
            }
        }
        let item = |a: &str, t: &str, what: What| Item { artist: a.into(), title: t.into(), what };
        let items = vec![
            item("Beatles", "Help! - Remastered 2009", What::Like),
            item("Led Zeppelin", "Rock and Roll", What::Play(1_000_000)),
            item("Led Zeppelin", "Rock & Roll", What::Play(1_000_000)),
            item("Led Zeppelin", "Rock & Roll", What::Play(1_000_030)),
            item("Ann", "Song", What::InPlaylist("Mine".into())),
            item("Nobody", "Missing", What::Like),
        ];
        let sum = apply(&db, &items).unwrap();
        assert_eq!((sum.likes, sum.plays, sum.matched, sum.missing_total), (1, 1, 3, 1));
        assert_eq!(sum.playlists, ["Mine"]);
        let c = db.conn.lock();
        let fav: i64 = c.query_row("SELECT favorite FROM tracks WHERE id = 1", [], |r| r.get(0)).unwrap();
        let plays: i64 = c.query_row("SELECT play_count FROM tracks WHERE id = 2", [], |r| r.get(0)).unwrap();
        assert_eq!((fav, plays), (1, 1));
        drop(c);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
