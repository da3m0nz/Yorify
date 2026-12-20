//! The online part of an artist's page: a photo and a short biography from
//! Wikipedia (through MusicBrainz and Wikidata), the full discography from
//! MusicBrainz with the albums the library doesn't have, and new releases
//! from the artists the listener plays most.
//!
//! Only artist names leave the computer. Answers are kept for a week, so a
//! page opens at once and works offline.

use crate::db::Db;
use crate::online::{client, mb_get};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

const KEEP_SECS: i64 = 7 * 86_400;

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct Release {
    /// MusicBrainz release-group id.
    pub id: String,
    pub title: String,
    /// "2019-05-17", "2019" or empty.
    pub date: String,
    /// "Album", "EP" or "Single".
    pub kind: String,
    /// "Live", "Compilation" and the like.
    pub extra: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct ArtistInfo {
    pub mbid: String,
    pub name: String,
    /// "Group from Liverpool, 1960–1970" and the like.
    pub about: String,
    pub bio: String,
    pub photo: Option<String>,
    /// The Wikipedia page the bio comes from (its text is CC BY-SA).
    pub wiki_url: Option<String>,
    pub releases: Vec<Release>,
    pub fetched_at: i64,
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Letters and digits only, lower case.
pub fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

/// An album title without "(Deluxe Edition)", "[Remastered]" and the like, for matching.
pub fn album_key(s: &str) -> String {
    let lower = s.to_lowercase();
    let mut out = String::new();
    let mut depth = 0i32;
    for c in lower.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    let k = norm(&out);
    if k.is_empty() { norm(&lower) } else { k }
}

fn cache_file(dir: &Path, artist: &str) -> std::path::PathBuf {
    dir.join(format!("{}.json", norm(artist).chars().take(80).collect::<String>()))
}

pub fn cached(dir: &Path, artist: &str) -> Option<ArtistInfo> {
    serde_json::from_slice(&std::fs::read(cache_file(dir, artist)).ok()?).ok()
}

/// The artist's page, from the cache when it is fresh (or when offline).
pub async fn info(dir: &Path, artist: &str, refresh: bool) -> Result<ArtistInfo, String> {
    let old = cached(dir, artist);
    if let Some(i) = &old {
        if !refresh && now() - i.fetched_at < KEEP_SECS {
            return Ok(i.clone());
        }
    }
    match fetch(artist).await {
        Ok(i) => {
            let _ = std::fs::create_dir_all(dir);
            let _ = std::fs::write(cache_file(dir, artist), serde_json::to_vec(&i).unwrap_or_default());
            Ok(i)
        }
        Err(e) => old.ok_or(e),
    }
}

async fn fetch(artist: &str) -> Result<ArtistInfo, String> {
    let q = format!("artist:\"{}\"", artist.replace('\\', "\\\\").replace('"', "\\\""));
    let found = mb_get("https://musicbrainz.org/ws/2/artist", &[("query", q.as_str()), ("fmt", "json"), ("limit", "5")]).await?;
    let mbid = best_artist(&found, artist).ok_or("This artist wasn't found on MusicBrainz.")?;
    // MusicBrainz asks for at most one request a second.
    tokio_sleep(1100).await;
    let a = mb_get(&format!("https://musicbrainz.org/ws/2/artist/{mbid}"), &[("inc", "url-rels"), ("fmt", "json")]).await?;
    tokio_sleep(1100).await;
    let releases = release_groups(&mbid).await.unwrap_or_default();
    let mut info = ArtistInfo {
        mbid: mbid.clone(),
        name: a.get("name").and_then(Value::as_str).unwrap_or(artist).to_string(),
        about: about(&a),
        releases,
        fetched_at: now(),
        ..Default::default()
    };
    if let Some(q) = wikidata_id(&a) {
        if let Ok((bio, photo, url)) = wikipedia(&q).await {
            info.bio = bio;
            info.photo = photo;
            info.wiki_url = url;
        }
    }
    Ok(info)
}

async fn tokio_sleep(ms: u64) {
    tauri::async_runtime::spawn_blocking(move || std::thread::sleep(std::time::Duration::from_millis(ms)))
        .await
        .ok();
}

/// The search result that is this artist: the same name, best score first.
pub fn best_artist(json: &Value, artist: &str) -> Option<String> {
    let want = norm(artist);
    let list = json.get("artists")?.as_array()?;
    let same = |a: &&Value| {
        let n = a.get("name").and_then(Value::as_str).map(norm).unwrap_or_default();
        let sort = a.get("sort-name").and_then(Value::as_str).map(norm).unwrap_or_default();
        n == want || sort == want
    };
    list.iter()
        .find(same)
        .or_else(|| list.first().filter(|a| a.get("score").and_then(Value::as_i64).unwrap_or(0) >= 95))
        .and_then(|a| a.get("id")?.as_str().map(str::to_string))
}

/// "Group · United Kingdom · 1960–1970".
pub fn about(a: &Value) -> String {
    let mut parts = vec![];
    if let Some(t) = a.get("type").and_then(Value::as_str) {
        parts.push(t.to_string());
    }
    if let Some(area) = a.get("area").and_then(|x| x.get("name")).and_then(Value::as_str) {
        parts.push(area.to_string());
    }
    let span = a.get("life-span");
    let year = |k: &str| span.and_then(|s| s.get(k)).and_then(Value::as_str).map(|d| d.chars().take(4).collect::<String>());
    match (year("begin"), year("end")) {
        (Some(b), Some(e)) => parts.push(format!("{b}–{e}")),
        (Some(b), None) => parts.push(format!("since {b}")),
        _ => {}
    }
    parts.join(" · ")
}

/// The artist's Wikidata item, from MusicBrainz's links.
pub fn wikidata_id(a: &Value) -> Option<String> {
    a.get("relations")?.as_array()?.iter().find_map(|r| {
        if r.get("type").and_then(Value::as_str) != Some("wikidata") {
            return None;
        }
        let url = r.get("url")?.get("resource")?.as_str()?;
        let q = url.rsplit('/').next()?;
        (q.starts_with('Q') && q[1..].chars().all(|c| c.is_ascii_digit())).then(|| q.to_string())
    })
}

/// Albums, EPs and singles, oldest first.
async fn release_groups(mbid: &str) -> Result<Vec<Release>, String> {
    let mut out = vec![];
    let mut offset = 0;
    loop {
        let off = offset.to_string();
        let json = mb_get(
            "https://musicbrainz.org/ws/2/release-group",
            &[("artist", mbid), ("type", "album|ep|single"), ("limit", "100"), ("offset", off.as_str()), ("fmt", "json")],
        )
        .await?;
        let page = parse_release_groups(&json);
        let total = json.get("release-group-count").and_then(Value::as_u64).unwrap_or(0) as usize;
        let got = json.get("release-groups").and_then(Value::as_array).map(Vec::len).unwrap_or(0);
        out.extend(page);
        offset += got;
        if got == 0 || offset >= total || offset >= 400 {
            break;
        }
        tokio_sleep(1100).await;
    }
    out.sort_by(|a, b| a.date.cmp(&b.date).then_with(|| a.title.cmp(&b.title)));
    Ok(out)
}

pub fn parse_release_groups(json: &Value) -> Vec<Release> {
    json.get("release-groups")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|g| {
            Some(Release {
                id: g.get("id")?.as_str()?.to_string(),
                title: g.get("title")?.as_str()?.to_string(),
                date: g.get("first-release-date").and_then(Value::as_str).unwrap_or("").to_string(),
                kind: g.get("primary-type").and_then(Value::as_str).unwrap_or("").to_string(),
                extra: g
                    .get("secondary-types")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
                    .unwrap_or_default(),
            })
        })
        .collect()
}

/// The English Wikipedia summary and picture for a Wikidata item.
async fn wikipedia(q: &str) -> Result<(String, Option<String>, Option<String>), String> {
    let http = client()?;
    let item: Value = http
        .get(format!("https://www.wikidata.org/wiki/Special:EntityData/{q}.json"))
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let entity = item.get("entities").and_then(|e| e.get(q));
    let commons_photo = entity
        .and_then(|e| e.get("claims")?.get("P18")?.get(0)?.get("mainsnak")?.get("datavalue")?.get("value")?.as_str())
        .map(|f| format!("https://commons.wikimedia.org/wiki/Special:FilePath/{}?width=600", f.replace(' ', "_")));
    let title = entity.and_then(|e| e.get("sitelinks")?.get("enwiki")?.get("title")?.as_str()).map(str::to_string);
    let Some(title) = title else {
        return Ok((String::new(), commons_photo, None));
    };
    let path = title.replace(' ', "_");
    let sum: Value = http
        .get(format!("https://en.wikipedia.org/api/rest_v1/page/summary/{}", urlencode(&path)))
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let bio = sum.get("extract").and_then(Value::as_str).unwrap_or("").to_string();
    let photo = sum
        .get("thumbnail")
        .and_then(|t| t.get("source"))
        .and_then(Value::as_str)
        .map(str::to_string)
        .or(commons_photo);
    Ok((bio, photo, Some(format!("https://en.wikipedia.org/wiki/{path}"))))
}

fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'(' | b')' | b'\'' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

// ---------------- the discography against the library ----------------

#[derive(Serialize, Debug, Clone)]
pub struct DiscEntry {
    #[serde(flatten)]
    pub release: Release,
    /// The library's album, when it has it.
    pub album_id: Option<i64>,
}

/// Marks which releases the library has, matching album titles loosely.
pub fn discography(db: &Db, artist: &str, releases: &[Release]) -> Vec<DiscEntry> {
    let albums: Vec<(i64, String)> = db
        .artist(artist)
        .map(|(a, _)| a.into_iter().map(|a| (a.id, album_key(&a.title))).collect())
        .unwrap_or_default();
    releases
        .iter()
        .map(|r| {
            let k = album_key(&r.title);
            let album_id = albums.iter().find(|(_, t)| *t == k || (k.len() > 5 && t.starts_with(&k))).map(|(id, _)| *id);
            DiscEntry { release: r.clone(), album_id }
        })
        .collect()
}

// ---------------- new releases ----------------

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct NewRelease {
    pub artist: String,
    #[serde(flatten)]
    pub release: Release,
}

const NEW_KEY: &str = "new_releases";
const CHECKED_KEY: &str = "new_releases_checked";
/// How far back a release counts as new.
const NEW_DAYS: i64 = 90;

pub fn new_releases(db: &Db) -> Vec<NewRelease> {
    db.get_setting(NEW_KEY).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// A release dated within the last `NEW_DAYS`, studio albums and EPs only.
pub fn is_new(r: &Release, today: &str) -> bool {
    if r.date.len() < 10 || !r.extra.is_empty() || !(r.kind == "Album" || r.kind == "EP") {
        return false;
    }
    let (Ok(d), Ok(t)) = (
        chrono::NaiveDate::parse_from_str(&r.date[..10], "%Y-%m-%d"),
        chrono::NaiveDate::parse_from_str(today, "%Y-%m-%d"),
    ) else {
        return false;
    };
    let age = (t - d).num_days();
    (0..=NEW_DAYS).contains(&age)
}

/// Once a day: looks up the artists played most and keeps their new
/// releases that aren't in the library. Returns the ones found this time.
pub async fn check_new(db: &Db, dir: &Path, force: bool) -> Result<Vec<NewRelease>, String> {
    let last: i64 = db.get_setting(CHECKED_KEY).and_then(|s| s.parse().ok()).unwrap_or(0);
    if !force && now() - last < 86_400 {
        return Ok(vec![]);
    }
    db.set_setting(CHECKED_KEY, &now().to_string()).map_err(|e| e.to_string())?;
    let artists: Vec<String> = {
        let c = db.conn.lock();
        let mut st = c
            .prepare(
                "SELECT COALESCE(NULLIF(album_artist, ''), artist) AS a, SUM(play_count) AS n FROM tracks
                 WHERE play_count > 0 AND a NOT LIKE 'Various%' GROUP BY a COLLATE NOCASE ORDER BY n DESC LIMIT 25",
            )
            .map_err(|e| e.to_string())?;
        let rows = st.query_map([], |r| r.get::<_, String>(0)).map_err(|e| e.to_string())?;
        rows.flatten().collect()
    };
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let mut all = new_releases(db);
    let mut fresh = vec![];
    for a in artists {
        let Ok(info) = info(dir, &a, false).await else { continue };
        for e in discography(db, &a, &info.releases) {
            if e.album_id.is_some() || !is_new(&e.release, &today) {
                continue;
            }
            let n = NewRelease { artist: info.name.clone(), release: e.release };
            if !all.iter().any(|x| x.release.id == n.release.id) {
                fresh.push(n.clone());
                all.push(n);
            }
        }
    }
    // Keep what is still new; newest first.
    all.retain(|r| is_new(&r.release, &today));
    all.sort_by(|a, b| b.release.date.cmp(&a.release.date));
    db.set_setting(NEW_KEY, &serde_json::to_string(&all).unwrap_or_default()).map_err(|e| e.to_string())?;
    Ok(fresh)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn finds_the_artist_and_links() {
        let search = json!({"artists": [
            {"id": "x", "name": "Beatles Tribute", "score": 100},
            {"id": "b", "name": "The Beatles", "sort-name": "Beatles, The", "score": 98}
        ]});
        assert_eq!(best_artist(&search, "The Beatles").as_deref(), Some("b"));
        assert_eq!(best_artist(&json!({"artists": [{"id": "z", "name": "Other", "score": 60}]}), "Nobody"), None);
        let a = json!({
            "type": "Group", "area": {"name": "United Kingdom"},
            "life-span": {"begin": "1960-08", "end": "1970-04-10"},
            "relations": [
                {"type": "discogs", "url": {"resource": "https://www.discogs.com/artist/82730"}},
                {"type": "wikidata", "url": {"resource": "https://www.wikidata.org/wiki/Q1299"}}
            ]
        });
        assert_eq!(about(&a), "Group · United Kingdom · 1960–1970");
        assert_eq!(wikidata_id(&a).as_deref(), Some("Q1299"));
    }

    #[test]
    fn reads_release_groups_and_finds_new_ones() {
        let j = json!({"release-group-count": 2, "release-groups": [
            {"id": "1", "title": "Abbey Road", "first-release-date": "1969-09-26", "primary-type": "Album", "secondary-types": []},
            {"id": "2", "title": "Live at the BBC", "first-release-date": "1994-11-30", "primary-type": "Album", "secondary-types": ["Live"]}
        ]});
        let r = parse_release_groups(&j);
        assert_eq!(r.len(), 2);
        assert_eq!(r[1].extra, ["Live"]);
        let mut new = r[0].clone();
        new.date = "2026-11-01".into();
        assert!(is_new(&new, "2026-12-20"));
        assert!(!is_new(&new, "2027-06-01"));
        assert!(!is_new(&r[1], "1994-12-01"), "live albums aren't announced");
        assert_eq!(album_key("Abbey Road (Remastered)"), album_key("abbey road"));
    }
}
