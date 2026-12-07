//! Lyrics and artwork from the internet, only when the listener asks for them.
//!
//! * Lyrics: LRCLIB (https://lrclib.net), free and open, synced when available.
//!   Saved in Yorify's own data folder, never next to the music.
//! * Artwork: the iTunes Search API; the listener picks one of the results.

use serde::{Deserialize, Serialize};
use std::time::Duration;

const UA: &str = concat!(
    "Yorify/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/da3m0nz/Yorify)"
);

pub fn client() -> Result<reqwest::Client, String> {
    // TLS uses rustls with ring, as the updater does; installing it twice is harmless.
    let _ = rustls::crypto::ring::default_provider().install_default();
    reqwest::Client::builder()
        .user_agent(UA)
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
struct LrcLibItem {
    duration: Option<f64>,
    instrumental: Option<bool>,
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
}

/// Finds lyrics for a song; prefers synced lyrics and the closest length.
pub async fn find_lyrics(
    title: &str,
    artist: &str,
    album: &str,
    duration_secs: f64,
) -> Result<Option<String>, String> {
    let c = client()?;
    // Exact match first (title, artist, album and length).
    let exact = c
        .get("https://lrclib.net/api/get")
        .query(&[
            ("track_name", title),
            ("artist_name", artist),
            ("album_name", album),
            ("duration", &format!("{}", duration_secs.round())),
        ])
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if exact.status().is_success() {
        if let Ok(item) = exact.json::<LrcLibItem>().await {
            if let Some(text) = pick(&item) {
                return Ok(Some(text));
            }
        }
    }
    // Otherwise search, and take the result closest in length.
    let list: Vec<LrcLibItem> = c
        .get("https://lrclib.net/api/search")
        .query(&[("track_name", title), ("artist_name", artist)])
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let best = list
        .iter()
        .filter(|i| {
            i.duration
                .map(|d| (d - duration_secs).abs() < 4.0)
                .unwrap_or(false)
        })
        .filter(|i| pick(i).is_some())
        .min_by(|a, b| {
            let score = |i: &LrcLibItem| {
                (
                    i.synced_lyrics.is_none() as u8,
                    ((i.duration.unwrap_or(0.0) - duration_secs).abs() * 10.0) as i64,
                )
            };
            score(a).cmp(&score(b))
        });
    Ok(best.and_then(pick))
}

fn pick(i: &LrcLibItem) -> Option<String> {
    if i.instrumental == Some(true) {
        return Some("[00:00.00]♪".into());
    }
    i.synced_lyrics
        .clone()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| i.plain_lyrics.clone().filter(|s| !s.trim().is_empty()))
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ArtworkChoice {
    pub title: String,
    pub artist: String,
    /// Small preview (300 px).
    pub preview: String,
    /// Large image (1200 px) to save.
    pub full: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ItunesItem {
    collection_name: Option<String>,
    artist_name: Option<String>,
    artwork_url100: Option<String>,
}

#[derive(Deserialize)]
struct ItunesResult {
    results: Vec<ItunesItem>,
}

pub async fn find_artwork(album: &str, artist: &str) -> Result<Vec<ArtworkChoice>, String> {
    let term = if artist.is_empty() || artist == "Various Artists" || artist == "Unknown Artist" {
        album.to_string()
    } else {
        format!("{artist} {album}")
    };
    let r: ItunesResult = client()?
        .get("https://itunes.apple.com/search")
        .query(&[
            ("term", term.as_str()),
            ("entity", "album"),
            ("limit", "12"),
        ])
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    Ok(r.results
        .into_iter()
        .filter_map(|i| {
            let url = i.artwork_url100?;
            Some(ArtworkChoice {
                title: i.collection_name.unwrap_or_default(),
                artist: i.artist_name.unwrap_or_default(),
                preview: url.replace("100x100bb", "300x300bb"),
                full: url.replace("100x100bb", "1200x1200bb"),
            })
        })
        .collect())
}

/// Downloads an image chosen from `find_artwork` (only Apple's artwork servers).
pub async fn download_image(url: &str) -> Result<Vec<u8>, String> {
    let host = reqwest::Url::parse(url)
        .map_err(|e| e.to_string())?
        .host_str()
        .unwrap_or("")
        .to_string();
    if !host.ends_with(".mzstatic.com") {
        return Err("unexpected image address".into());
    }
    let bytes = client()?
        .get(url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .bytes()
        .await
        .map_err(|e| e.to_string())?;
    Ok(bytes.to_vec())
}

// ---------------------------------------------------------------- tags

/// One match for a song's tags from MusicBrainz (https://musicbrainz.org).
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct TagChoice {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub year: Option<i64>,
    pub track: Option<i64>,
    pub disc: Option<i64>,
    pub genre: Option<String>,
}

pub(crate) fn credit(v: &serde_json::Value) -> String {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|c| {
                    format!(
                        "{}{}",
                        c["name"].as_str().unwrap_or(""),
                        c["joinphrase"].as_str().unwrap_or("")
                    )
                })
                .collect::<String>()
        })
        .unwrap_or_default()
}

fn mb_quote(s: &str) -> String {
    // Lucene syntax: quote the phrase and escape what would end it.
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Reads MusicBrainz's recording search results.
pub fn parse_recordings(json: &serde_json::Value) -> Vec<TagChoice> {
    let mut out = vec![];
    for rec in json["recordings"].as_array().into_iter().flatten() {
        let title = rec["title"].as_str().unwrap_or("").to_string();
        let artist = credit(&rec["artist-credit"]);
        let genre = rec["tags"]
            .as_array()
            .and_then(|t| t.iter().max_by_key(|t| t["count"].as_i64().unwrap_or(0)))
            .and_then(|t| t["name"].as_str())
            .map(|g| {
                let mut c = g.chars();
                c.next()
                    .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                    .unwrap_or_default()
            });
        let releases = rec["releases"].as_array().cloned().unwrap_or_default();
        if releases.is_empty() {
            out.push(TagChoice {
                title: title.clone(),
                artist: artist.clone(),
                album: String::new(),
                album_artist: String::new(),
                year: None,
                track: None,
                disc: None,
                genre: genre.clone(),
            });
        }
        for rel in releases.iter().take(4) {
            let media = &rel["media"][0];
            let choice = TagChoice {
                title: title.clone(),
                artist: artist.clone(),
                album: rel["title"].as_str().unwrap_or("").to_string(),
                album_artist: {
                    let a = credit(&rel["artist-credit"]);
                    if a.is_empty() { artist.clone() } else { a }
                },
                year: rel["date"]
                    .as_str()
                    .and_then(|d| d.get(..4))
                    .and_then(|y| y.parse().ok()),
                track: media["track"][0]["number"]
                    .as_str()
                    .and_then(|n| n.parse().ok()),
                disc: media["position"].as_i64(),
                genre: genre.clone(),
            };
            if !out.contains(&choice) {
                out.push(choice);
            }
        }
    }
    out.truncate(20);
    out
}

/// Looks a song up on MusicBrainz by title, artist and (if known) album.
pub async fn find_tags(title: &str, artist: &str, album: &str) -> Result<Vec<TagChoice>, String> {
    let mut q = format!("recording:{}", mb_quote(title));
    if !artist.trim().is_empty() {
        q.push_str(&format!(" AND artist:{}", mb_quote(artist)));
    }
    if !album.trim().is_empty() {
        q.push_str(&format!(" AND release:{}", mb_quote(album)));
    }
    let json: serde_json::Value = client()?
        .get("https://musicbrainz.org/ws/2/recording")
        .query(&[("query", q.as_str()), ("fmt", "json"), ("limit", "10")])
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let found = parse_recordings(&json);
    // Without the album the tags may be from another release: try once more without it.
    if found.is_empty() && !album.trim().is_empty() {
        return Box::pin(find_tags(title, artist, "")).await;
    }
    Ok(found)
}

/// One release (an edition of an album) found on MusicBrainz.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct ReleaseChoice {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub year: Option<i64>,
    pub country: Option<String>,
    /// "CD", "Digital Media", "2×CD"…
    pub format: String,
    pub tracks: i64,
}

/// A release's songs, for tagging a whole album at once.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct ReleaseDetail {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub year: Option<i64>,
    pub genre: Option<String>,
    pub tracks: Vec<ReleaseTrack>,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct ReleaseTrack {
    pub disc: i64,
    pub number: i64,
    pub title: String,
    pub artist: String,
    pub length_ms: Option<i64>,
}

fn year_of(v: &serde_json::Value) -> Option<i64> {
    v.as_str().and_then(|d| d.get(..4)).and_then(|y| y.parse().ok())
}

fn top_genre(v: &serde_json::Value) -> Option<String> {
    v.as_array()
        .and_then(|t| t.iter().max_by_key(|t| t["count"].as_i64().unwrap_or(0)))
        .and_then(|t| t["name"].as_str())
        .map(|g| {
            let mut c = g.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        })
}

/// Reads MusicBrainz's release search results.
pub fn parse_releases(json: &serde_json::Value) -> Vec<ReleaseChoice> {
    json["releases"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            let media = r["media"].as_array().cloned().unwrap_or_default();
            let mut formats: Vec<String> = vec![];
            for m in &media {
                let f = m["format"].as_str().unwrap_or("").to_string();
                if !f.is_empty() && !formats.contains(&f) {
                    formats.push(f);
                }
            }
            let format = match (media.len(), formats.as_slice()) {
                (n, [one]) if n > 1 => format!("{n}×{one}"),
                _ => formats.join(" + "),
            };
            ReleaseChoice {
                id: r["id"].as_str().unwrap_or("").to_string(),
                title: r["title"].as_str().unwrap_or("").to_string(),
                artist: credit(&r["artist-credit"]),
                year: year_of(&r["date"]),
                country: r["country"].as_str().map(str::to_string),
                format,
                tracks: r["track-count"]
                    .as_i64()
                    .unwrap_or_else(|| media.iter().filter_map(|m| m["track-count"].as_i64()).sum()),
            }
        })
        .filter(|r| !r.id.is_empty())
        .collect()
}

/// Reads one release with its recordings.
pub fn parse_release(json: &serde_json::Value) -> ReleaseDetail {
    let artist = credit(&json["artist-credit"]);
    let mut tracks = vec![];
    for m in json["media"].as_array().into_iter().flatten() {
        let disc = m["position"].as_i64().unwrap_or(1);
        for (i, t) in m["tracks"].as_array().into_iter().flatten().enumerate() {
            let a = credit(&t["artist-credit"]);
            tracks.push(ReleaseTrack {
                disc,
                number: t["position"].as_i64().unwrap_or(i as i64 + 1),
                title: t["title"].as_str().or(t["recording"]["title"].as_str()).unwrap_or("").to_string(),
                artist: if a.is_empty() { artist.clone() } else { a },
                length_ms: t["length"].as_i64().or(t["recording"]["length"].as_i64()),
            });
        }
    }
    ReleaseDetail {
        id: json["id"].as_str().unwrap_or("").to_string(),
        title: json["title"].as_str().unwrap_or("").to_string(),
        artist,
        year: year_of(&json["date"]),
        genre: top_genre(&json["genres"]).or_else(|| top_genre(&json["release-group"]["genres"])),
        tracks,
    }
}

pub(crate) async fn mb_get(url: &str, query: &[(&str, &str)]) -> Result<serde_json::Value, String> {
    client()?
        .get(url)
        .query(query)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())
}

/// Finds releases of an album on MusicBrainz.
pub async fn find_releases(album: &str, artist: &str) -> Result<Vec<ReleaseChoice>, String> {
    let mut q = format!("release:{}", mb_quote(album));
    if !artist.trim().is_empty() {
        q.push_str(&format!(" AND artist:{}", mb_quote(artist)));
    }
    let json = mb_get("https://musicbrainz.org/ws/2/release", &[("query", q.as_str()), ("fmt", "json"), ("limit", "15")]).await?;
    Ok(parse_releases(&json))
}

/// One release's track list (and genre).
pub async fn release(id: &str) -> Result<ReleaseDetail, String> {
    if !id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return Err("not a MusicBrainz id".into());
    }
    let url = format!("https://musicbrainz.org/ws/2/release/{id}");
    let json = mb_get(&url, &[("inc", "recordings+artist-credits+genres+release-groups"), ("fmt", "json")]).await?;
    Ok(parse_release(&json))
}

/// The front cover of a release from the Cover Art Archive, if it has one.
pub async fn release_cover(id: &str) -> Result<Vec<u8>, String> {
    if !id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return Err("not a MusicBrainz id".into());
    }
    download_image(&format!("https://coverartarchive.org/release/{id}/front-1200")).await
}

#[cfg(test)]
mod release_tests {
    use super::*;

    #[test]
    fn reads_a_release() {
        let j = serde_json::json!({
            "id": "abc-123", "title": "The Wall", "date": "1979-11-30",
            "artist-credit": [{"name": "Pink Floyd", "joinphrase": ""}],
            "genres": [{"name": "progressive rock", "count": 5}, {"name": "rock", "count": 2}],
            "media": [
                {"position": 1, "format": "CD", "tracks": [
                    {"position": 1, "title": "In the Flesh?", "length": 199000},
                    {"position": 2, "title": "The Thin Ice", "length": 147000}
                ]},
                {"position": 2, "format": "CD", "tracks": [
                    {"position": 1, "title": "Hey You", "length": 280000,
                     "artist-credit": [{"name": "Pink Floyd", "joinphrase": " & "}, {"name": "Guest", "joinphrase": ""}]}
                ]}
            ]
        });
        let r = parse_release(&j);
        assert_eq!(r.year, Some(1979));
        assert_eq!(r.genre.as_deref(), Some("Progressive rock"));
        assert_eq!(r.tracks.len(), 3);
        assert_eq!((r.tracks[2].disc, r.tracks[2].number), (2, 1));
        assert_eq!(r.tracks[2].artist, "Pink Floyd & Guest");
        assert_eq!(r.tracks[0].artist, "Pink Floyd");
    }

    #[test]
    fn reads_release_search() {
        let j = serde_json::json!({"releases": [{
            "id": "x1", "title": "Bidad", "date": "1985", "country": "IR", "track-count": 3,
            "artist-credit": [{"name": "Shajarian", "joinphrase": ""}],
            "media": [{"format": "CD", "track-count": 2}, {"format": "CD", "track-count": 1}]
        }]});
        let r = parse_releases(&j);
        assert_eq!(r[0].format, "2×CD");
        assert_eq!(r[0].tracks, 3);
        assert_eq!(r[0].year, Some(1985));
    }
}
