//! Identifying a song by its sound: a Chromaprint fingerprint of the first two
//! minutes (rusty-chromaprint, MIT), looked up on AcoustID, which answers with
//! MusicBrainz recordings.
//!
//! AcoustID needs an application key: the ACOUSTID_API_KEY environment variable
//! at build time, or a key the user enters in Settings (free at acoustid.org).

use crate::db::TrackSource;
use crate::online::TagChoice;
use base64::Engine as _;
use rodio::Source;
use rusty_chromaprint::{Configuration, FingerprintCompressor, Fingerprinter};
use serde_json::Value;

pub const BUILT_IN_KEY: Option<&str> = option_env!("ACOUSTID_API_KEY");

/// Seconds of sound that go into the fingerprint, as fpcalc does.
const LENGTH: usize = 120;

/// The key to use: the user's own, else the one Yorify was built with.
pub fn key(user: &str) -> Option<String> {
    let user = user.trim();
    if !user.is_empty() {
        return Some(user.to_string());
    }
    BUILT_IN_KEY.map(str::trim).filter(|k| !k.is_empty()).map(String::from)
}

/// The fingerprint of a song, compressed and encoded as AcoustID wants it,
/// and the song's length in seconds.
pub fn fingerprint(src: &TrackSource) -> Result<(String, u32), String> {
    let dec = src.open()?;
    let rate = dec.sample_rate();
    let ch = dec.channels().max(1);
    let total = dec.total_duration().map(|d| d.as_secs_f64());
    let config = Configuration::preset_test2();
    let mut fp = Fingerprinter::new(&config);
    fp.start(rate, ch as u32).map_err(|e| format!("{e:?}"))?;
    let limit = LENGTH * rate as usize * ch as usize;
    let mut buf = Vec::with_capacity(8192);
    let mut read = 0usize;
    let mut all = 0usize;
    for s in dec {
        all += 1;
        if read < limit {
            buf.push((s.clamp(-1.0, 1.0) * 32767.0).round() as i16);
            read += 1;
            if buf.len() == 8192 {
                fp.consume(&buf);
                buf.clear();
            }
        } else if total.is_some() {
            break;
        }
    }
    fp.consume(&buf);
    fp.finish();
    let raw = fp.fingerprint();
    if raw.is_empty() {
        return Err("The song is too short to identify.".into());
    }
    let packed = FingerprintCompressor::from(&config).compress(raw);
    let text = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(packed);
    let secs = total.unwrap_or(all as f64 / (rate as f64 * ch as f64));
    Ok((text, secs.round() as u32))
}

/// Matches from an AcoustID answer, best first, without repeats.
pub fn parse_answer(v: &Value) -> Result<Vec<(f32, TagChoice)>, String> {
    if v["status"] != "ok" {
        let msg = v["error"]["message"].as_str().unwrap_or("unknown error");
        return Err(format!("AcoustID: {msg}"));
    }
    let mut out: Vec<(f32, TagChoice)> = vec![];
    for r in v["results"].as_array().into_iter().flatten() {
        let score = r["score"].as_f64().unwrap_or(0.0) as f32;
        for rec in r["recordings"].as_array().into_iter().flatten() {
            let Some(title) = rec["title"].as_str() else { continue };
            let artist = names(&rec["artists"]);
            // Prefer a proper album over singles and compilations; take the earliest year.
            let groups: Vec<&Value> = rec["releasegroups"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
            let rank = |g: &&&Value| {
                let secondary = g["secondarytypes"].as_array().is_some_and(|a| !a.is_empty());
                match (g["type"].as_str(), secondary) {
                    (Some("Album"), false) => 0,
                    (Some("EP"), false) => 1,
                    (Some("Single"), false) => 2,
                    _ => 3,
                }
            };
            let group = groups.iter().min_by_key(rank).copied();
            let year = |g: &Value| {
                g["releases"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|r| r["date"]["year"].as_i64())
                    .min()
            };
            let (album, album_artist, y) = match group {
                Some(g) => (
                    g["title"].as_str().unwrap_or("").to_string(),
                    names(&g["artists"]),
                    year(g),
                ),
                None => (String::new(), String::new(), None),
            };
            let choice = TagChoice {
                title: title.to_string(),
                artist: artist.clone(),
                album,
                album_artist: if album_artist.is_empty() { artist } else { album_artist },
                year: y,
                track: None,
                disc: None,
                genre: None,
            };
            if !out.iter().any(|(_, c)| c.title == choice.title && c.artist == choice.artist && c.album == choice.album) {
                out.push((score, choice));
            }
        }
    }
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.truncate(12);
    Ok(out)
}

fn names(v: &Value) -> String {
    let list = v.as_array().map(Vec::as_slice).unwrap_or(&[]);
    let mut s = String::new();
    for (i, a) in list.iter().enumerate() {
        s.push_str(a["name"].as_str().unwrap_or(""));
        let between = if i + 1 < list.len() { ", " } else { "" };
        s.push_str(a["joinphrase"].as_str().unwrap_or(between));
    }
    s
}

pub async fn lookup(key: &str, fingerprint: &str, secs: u32) -> Result<Vec<(f32, TagChoice)>, String> {
    let r = crate::online::client()?
        .post("https://api.acoustid.org/v2/lookup")
        .form(&[
            ("client", key),
            ("format", "json"),
            ("meta", "recordings releasegroups releases"),
            ("duration", &secs.to_string()),
            ("fingerprint", fingerprint),
        ])
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let v: Value = r.json().await.map_err(|e| e.to_string())?;
    parse_answer(&v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_an_acoustid_answer() {
        let v = json!({
            "status": "ok",
            "results": [{
                "id": "x", "score": 0.97,
                "recordings": [{
                    "id": "r1", "title": "So What",
                    "artists": [{"name": "Miles Davis"}],
                    "releasegroups": [
                        {"title": "Jazz Hits", "type": "Album", "secondarytypes": ["Compilation"], "releases": [{"date": {"year": 2001}}]},
                        {"title": "Kind of Blue", "type": "Album", "artists": [{"name": "Miles Davis"}],
                         "releases": [{"date": {"year": 1997}}, {"date": {"year": 1959}}]}
                    ]
                }, {
                    "id": "r2", "title": "So What",
                    "artists": [{"name": "Miles Davis", "joinphrase": " & "}, {"name": "John Coltrane"}]
                }]
            }, {"id": "y", "score": 0.4}]
        });
        let m = parse_answer(&v).unwrap();
        assert_eq!(m.len(), 2);
        assert_eq!(m[0].1.album, "Kind of Blue");
        assert_eq!(m[0].1.year, Some(1959));
        assert_eq!(m[1].1.artist, "Miles Davis & John Coltrane");
        assert!(parse_answer(&json!({"status": "error", "error": {"message": "invalid API key"}})).unwrap_err().contains("invalid API key"));
    }

    #[test]
    fn builds_a_fingerprint() {
        let dir = std::env::temp_dir().join(format!("yorify-fp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("tone.wav");
        // Ten seconds of a changing chord, so the fingerprint has something to hold.
        let rate = 44_100u32;
        let samples: Vec<i16> = (0..rate * 10)
            .map(|i| {
                let t = i as f32 / rate as f32;
                let f = 220.0 * (1.0 + (t * 0.7).floor() * 0.125);
                ((2.0 * std::f32::consts::PI * f * t).sin() * 0.4 * 32767.0) as i16
            })
            .collect();
        let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        let mut w = Vec::new();
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        for v in [16u32] {
            w.extend_from_slice(&v.to_le_bytes());
        }
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&rate.to_le_bytes());
        w.extend_from_slice(&(rate * 2).to_le_bytes());
        w.extend_from_slice(&2u16.to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&(data.len() as u32).to_le_bytes());
        w.extend_from_slice(&data);
        std::fs::write(&wav, w).unwrap();
        let (fp, secs) = fingerprint(&TrackSource::new(&wav.to_string_lossy(), None)).unwrap();
        assert_eq!(secs, 10);
        // Algorithm 1 (fpcalc's default) starts the compressed fingerprint with "AQ".
        assert!(fp.starts_with("AQ"), "{fp}");
        // When fpcalc is installed, the fingerprint must be the same as its own.
        if let Ok(out) = std::process::Command::new("fpcalc").arg(&wav).output() {
            let text = String::from_utf8_lossy(&out.stdout);
            if let Some(theirs) = text.lines().find_map(|l| l.strip_prefix("FINGERPRINT=")) {
                assert_eq!(fp, theirs);
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
