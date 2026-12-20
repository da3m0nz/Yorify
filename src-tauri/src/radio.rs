//! Radio, Autoplay and the mixes on Home, all from your own library.
//!
//! Every song is compared with one or more "seed" songs by genre, year,
//! artist (the same one, or artists you play together), tempo, key and
//! energy (from analysis.rs), and how much you like it. The best matches are
//! then picked at random, weighted by their score, so a radio never plays
//! the same order twice, and one artist never takes over.

use crate::analysis::key_match;
use crate::db::{now_secs, Db};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};

/// Autoplay: keep playing similar songs when the queue ends (app setting).
pub static AUTOPLAY: AtomicBool = AtomicBool::new(true);

pub fn set_autoplay(on: bool) {
    AUTOPLAY.store(on, Ordering::SeqCst);
}

#[derive(Debug, Clone, Default)]
pub struct Song {
    pub id: i64,
    /// Lower case, for matching.
    pub artist: String,
    /// As written, for showing.
    pub artist_name: String,
    pub album_id: i64,
    pub genres: Vec<String>,
    pub year: Option<i64>,
    pub bpm: Option<f32>,
    pub key: Option<String>,
    pub energy: Option<f32>,
    pub plays: i64,
    pub favorite: bool,
    pub rating: i64,
    pub last_played: Option<i64>,
}

fn genres(g: &str) -> Vec<String> {
    g.split(['/', ',', ';', '|', '&'])
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

fn artist_key(a: &str) -> String {
    a.trim().to_lowercase()
}

/// Every playable song with what the radio needs.
pub fn songs(db: &Db) -> rusqlite::Result<Vec<Song>> {
    let c = db.conn.lock();
    let mut st = c.prepare(
        "SELECT id, COALESCE(NULLIF(album_artist, ''), artist), album_id, COALESCE(genre, ''), year,
                bpm, music_key, energy, play_count, favorite, rating, last_played, artist
         FROM tracks WHERE external = 0 AND problem IS NULL AND duration_ms BETWEEN 30000 AND 1200000",
    )?;
    let rows = st.query_map([], |r| {
        let main: String = r.get(1)?;
        let artist: String = r.get(12)?;
        // "Various Artists" albums: the song's own artist.
        let various = main.to_lowercase().starts_with("various");
        Ok(Song {
            id: r.get(0)?,
            artist: artist_key(if various { &artist } else { &main }),
            artist_name: if various { artist.trim().to_string() } else { main.trim().to_string() },
            album_id: r.get(2)?,
            genres: genres(&r.get::<_, String>(3)?),
            year: r.get(4)?,
            bpm: r.get(5)?,
            key: r.get(6)?,
            energy: r.get(7)?,
            plays: r.get(8)?,
            favorite: r.get(9)?,
            rating: r.get(10)?,
            last_played: r.get(11)?,
        })
    })?;
    rows.collect()
}

/// How often you play two artists close together (within half an hour),
/// and put them in the same playlists: artist → artist → strength (0–1).
pub fn related_artists(db: &Db) -> HashMap<String, HashMap<String, f32>> {
    let c = db.conn.lock();
    let mut pairs: HashMap<(String, String), f32> = HashMap::new();
    let mut add = |a: &str, b: &str, w: f32| {
        let (a, b) = (artist_key(a), artist_key(b));
        if a != b && !a.is_empty() && !b.is_empty() {
            *pairs.entry((a.clone(), b.clone())).or_default() += w;
            *pairs.entry((b, a)).or_default() += w;
        }
    };
    if let Ok(mut st) = c.prepare(
        "SELECT t.artist, p.at FROM plays p JOIN tracks t ON t.id = p.track_id ORDER BY p.at DESC LIMIT 20000",
    ) {
        let rows: Vec<(String, i64)> = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map(|r| r.flatten().collect())
            .unwrap_or_default();
        for w in rows.windows(2) {
            if (w[0].1 - w[1].1).abs() < 1800 {
                add(&w[0].0, &w[1].0, 1.0);
            }
        }
    }
    if let Ok(mut st) = c.prepare(
        "SELECT a.artist, b.artist FROM playlist_tracks pa JOIN playlist_tracks pb
           ON pa.playlist_id = pb.playlist_id AND pb.pos = pa.pos + 1
         JOIN tracks a ON a.id = pa.track_id JOIN tracks b ON b.id = pb.track_id LIMIT 20000",
    ) {
        let rows: Vec<(String, String)> = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map(|r| r.flatten().collect())
            .unwrap_or_default();
        for (a, b) in rows {
            add(&a, &b, 0.5);
        }
    }
    let mut out: HashMap<String, HashMap<String, f32>> = HashMap::new();
    for ((a, b), w) in pairs {
        out.entry(a).or_default().insert(b, w);
    }
    // Strengths relative to each artist's strongest link.
    for links in out.values_mut() {
        let max = links.values().cloned().fold(0.0, f32::max).max(1.0);
        for v in links.values_mut() {
            *v = (*v / max).min(1.0);
        }
    }
    out
}

/// How alike two songs are, 0 to about 1.
pub fn similarity(a: &Song, b: &Song, related: &HashMap<String, HashMap<String, f32>>) -> f32 {
    let mut score = 0.0;
    let mut weight = 0.0;
    let mut part = |w: f32, v: Option<f32>| {
        if let Some(v) = v {
            score += w * v;
            weight += w;
        }
    };
    // Genre: shared genre words.
    if !a.genres.is_empty() && !b.genres.is_empty() {
        let shared = a.genres.iter().filter(|g| b.genres.contains(g)).count() as f32;
        let partial = a
            .genres
            .iter()
            .filter(|g| !b.genres.contains(g) && b.genres.iter().any(|h| h.contains(g.as_str()) || g.contains(h.as_str())))
            .count() as f32;
        part(3.0, Some(((shared + partial * 0.5) / a.genres.len().max(b.genres.len()) as f32).min(1.0)));
    }
    // Artist: the same one, or one you play with it.
    let artist = if a.artist == b.artist {
        0.9
    } else {
        related.get(&a.artist).and_then(|m| m.get(&b.artist)).copied().unwrap_or(0.0)
    };
    part(2.0, Some(artist));
    // Era.
    if let (Some(x), Some(y)) = (a.year, b.year) {
        part(1.5, Some((-((x - y).abs() as f32) / 8.0).exp()));
    }
    // Tempo, counting half and double time as close.
    if let (Some(x), Some(y)) = (a.bpm, b.bpm) {
        let d = [(x - y).abs(), (x - 2.0 * y).abs(), (2.0 * x - y).abs()]
            .into_iter()
            .fold(f32::MAX, f32::min)
            / x.max(1.0);
        part(1.0, Some((-d / 0.08).exp()));
    }
    if let (Some(x), Some(y)) = (&a.key, &b.key) {
        part(0.5, Some(key_match(x, y)));
    }
    if let (Some(x), Some(y)) = (a.energy, b.energy) {
        part(1.0, Some(1.0 - (x - y).abs()));
    }
    if weight == 0.0 {
        return 0.0;
    }
    score / weight
}

/// How much you seem to like a song (0–0.3), added to its score.
fn taste(s: &Song) -> f32 {
    let mut t = 0.0;
    if s.favorite {
        t += 0.15;
    }
    t += s.rating as f32 / 5.0 * 0.1;
    t += ((s.plays as f32 + 1.0).ln() / 5.0).min(0.1);
    t
}

/// A small random number generator with a seed, so a day's mixes stay the same all day.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

pub struct Picker<'a> {
    pub songs: &'a [Song],
    pub related: &'a HashMap<String, HashMap<String, f32>>,
}

impl Picker<'_> {
    /// Up to `count` songs like the seeds, best matches first in likelihood
    /// but in a fresh order, leaving out `skip`. `same_artist` is how many
    /// songs of each artist are allowed.
    pub fn pick(&self, seeds: &[&Song], count: usize, skip: &HashSet<i64>, seed: u64, same_artist: usize) -> Vec<i64> {
        if seeds.is_empty() {
            return vec![];
        }
        let now = now_secs();
        let mut scored: Vec<(f32, &Song)> = self
            .songs
            .iter()
            .filter(|s| !skip.contains(&s.id) && !seeds.iter().any(|x| x.id == s.id))
            .map(|s| {
                let sim = seeds.iter().map(|x| similarity(x, s, self.related)).sum::<f32>() / seeds.len() as f32;
                // Songs played in the last two hours wait their turn.
                let recent = s.last_played.is_some_and(|t| now - t < 7200);
                (if recent { sim * 0.3 } else { sim } + taste(s), s)
            })
            .collect();
        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
        scored.truncate((count * 6).max(60));
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut out: Vec<i64> = Vec::with_capacity(count);
        let mut per_artist: HashMap<&str, usize> = HashMap::new();
        let mut last_artist = "";
        while out.len() < count && !scored.is_empty() {
            // Weighted pick: a good match is much more likely, a weak one still possible.
            let total: f32 = scored.iter().map(|(w, _)| w.max(0.01).powi(3)).sum();
            let mut r = rng.next() * total;
            let mut at = scored.len() - 1;
            for (i, (w, _)) in scored.iter().enumerate() {
                r -= w.max(0.01).powi(3);
                if r <= 0.0 {
                    at = i;
                    break;
                }
            }
            let (_, s) = scored.remove(at);
            let n = per_artist.get(s.artist.as_str()).copied().unwrap_or(0);
            if n >= same_artist || (s.artist == last_artist && scored.len() > count) {
                continue;
            }
            per_artist.insert(&s.artist, n + 1);
            last_artist = &s.artist;
            out.push(s.id);
        }
        out
    }
}

fn seed_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(7)
}

/// A radio from one song: that song, then 49 like it.
pub fn song_radio(db: &Db, id: i64) -> rusqlite::Result<Vec<i64>> {
    let songs = songs(db)?;
    let related = related_artists(db);
    let Some(seed) = songs.iter().find(|s| s.id == id) else { return Ok(vec![id]) };
    let picker = Picker { songs: &songs, related: &related };
    let mut out = vec![id];
    out.extend(picker.pick(&[seed], 49, &HashSet::new(), seed_now(), 4));
    Ok(out)
}

/// A radio from an artist: their most played songs as seeds, and some of their songs among the rest.
pub fn artist_radio(db: &Db, artist: &str) -> rusqlite::Result<Vec<i64>> {
    let songs = songs(db)?;
    let related = related_artists(db);
    let key = artist_key(artist);
    let mut theirs: Vec<&Song> = songs.iter().filter(|s| s.artist == key).collect();
    if theirs.is_empty() {
        return Ok(vec![]);
    }
    theirs.sort_by_key(|s| std::cmp::Reverse((s.plays, s.favorite)));
    let seeds: Vec<&Song> = theirs.iter().take(5).copied().collect();
    let picker = Picker { songs: &songs, related: &related };
    let mut rng = Rng(seed_now() | 1);
    let first = theirs[(rng.next() * theirs.len().min(5) as f32) as usize % theirs.len().min(5)].id;
    let mut out = vec![first];
    out.extend(picker.pick(&seeds, 49, &HashSet::from([first]), seed_now(), 12));
    Ok(out)
}

/// Autoplay: songs like the last few in the queue, leaving out what's in it.
pub fn autoplay(db: &Db, queue: &[i64], count: usize) -> Vec<i64> {
    let Ok(songs) = songs(db) else { return vec![] };
    let related = related_artists(db);
    let seeds: Vec<&Song> = queue
        .iter()
        .rev()
        .take(5)
        .filter_map(|id| songs.iter().find(|s| s.id == *id))
        .collect();
    let skip: HashSet<i64> = queue.iter().copied().collect();
    Picker { songs: &songs, related: &related }.pick(&seeds, count, &skip, seed_now(), 2)
}

#[derive(Serialize, Clone, Debug)]
pub struct Mix {
    /// "daily-1", "on-repeat", "time-capsule" or "forgotten".
    pub id: String,
    pub title: String,
    /// Artists in it, for the subtitle.
    pub artists: Vec<String>,
    pub track_ids: Vec<i64>,
    /// Album ids for a 2×2 cover.
    pub covers: Vec<i64>,
}

const DAY: i64 = 86_400;

/// Today's mixes: a few Daily Mixes (each around one kind of music you play),
/// On Repeat, Time Capsule and Forgotten favorites.
pub fn mixes(db: &Db) -> rusqlite::Result<Vec<Mix>> {
    let songs = songs(db)?;
    if songs.len() < 20 {
        return Ok(vec![]);
    }
    let related = related_artists(db);
    let by_id: HashMap<i64, &Song> = songs.iter().map(|s| (s.id, s)).collect();
    let now = now_secs();
    let today = (now / DAY) as u64;
    let mut out = vec![];

    // Plays per song: in the last 30 days, and from long ago.
    let (recent, old, before): (HashMap<i64, i64>, HashMap<i64, i64>, HashMap<i64, i64>) = {
        let c = db.conn.lock();
        let count = |sql: &str, a: i64, b: i64| -> HashMap<i64, i64> {
            c.prepare(sql)
                .and_then(|mut st| {
                    st.query_map(rusqlite::params![a, b], |r| Ok((r.get(0)?, r.get(1)?)))
                        .map(|r| r.flatten().collect())
                })
                .unwrap_or_default()
        };
        let q = "SELECT track_id, COUNT(*) FROM plays WHERE at >= ?1 AND at < ?2 GROUP BY track_id";
        (count(q, now - 30 * DAY, now + DAY), count(q, 0, now - 365 * DAY), count(q, 0, now - 180 * DAY))
    };
    let covers = |ids: &[i64]| -> Vec<i64> {
        let mut seen = vec![];
        for id in ids {
            if let Some(s) = by_id.get(id) {
                if !seen.contains(&s.album_id) {
                    seen.push(s.album_id);
                }
            }
            if seen.len() == 4 {
                break;
            }
        }
        seen
    };
    let artists_of = |ids: &[i64]| -> Vec<String> {
        let mut count: HashMap<&str, usize> = HashMap::new();
        for id in ids {
            if let Some(s) = by_id.get(id) {
                *count.entry(&s.artist_name).or_default() += 1;
            }
        }
        let mut v: Vec<(&str, usize)> = count.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        v.into_iter().take(3).map(|(a, _)| a.to_string()).collect()
    };
    let mut push = |id: &str, title: &str, ids: Vec<i64>| {
        if ids.len() >= 8 {
            out.push(Mix { id: id.into(), title: title.into(), artists: artists_of(&ids), covers: covers(&ids), track_ids: ids });
        }
    };

    // Daily Mixes: the genres you play most (or, without genres, your top
    // artists), each with your songs from it and similar ones.
    let liked: Vec<&Song> = {
        let mut v: Vec<&Song> = songs.iter().filter(|s| s.plays > 0 || s.favorite || s.rating >= 4).collect();
        if v.len() < 20 {
            v = songs.iter().collect();
        }
        v
    };
    let mut groups: HashMap<String, Vec<&Song>> = HashMap::new();
    for s in &liked {
        let g = s.genres.first().cloned().unwrap_or_else(|| format!("artist:{}", s.artist));
        groups.entry(g).or_default().push(s);
    }
    let mut groups: Vec<(String, Vec<&Song>)> = groups.into_iter().filter(|(_, v)| v.len() >= 3).collect();
    groups.sort_by_key(|(g, v)| (std::cmp::Reverse(v.iter().map(|s| s.plays + 1 + s.favorite as i64 * 5).sum::<i64>()), g.clone()));
    let picker = Picker { songs: &songs, related: &related };
    let mut used: HashSet<i64> = HashSet::new();
    for (n, (_, group)) in groups.iter().take(6).enumerate() {
        let mut rng = Rng(today * 31 + n as u64 + 1);
        let mut mine: Vec<&Song> = group.clone();
        mine.sort_by(|a, b| taste(b).partial_cmp(&taste(a)).unwrap());
        mine.truncate(40);
        // Half from what you play, half like it.
        let mut ids: Vec<i64> = vec![];
        while ids.len() < 25 && !mine.is_empty() {
            let i = (rng.next() * mine.len() as f32) as usize % mine.len();
            let s = mine.remove(i);
            if used.insert(s.id) {
                ids.push(s.id);
            }
        }
        let seeds: Vec<&Song> = ids.iter().take(5).filter_map(|id| by_id.get(id).copied()).collect();
        let skip: HashSet<i64> = used.iter().copied().collect();
        let more = picker.pick(&seeds, 25, &skip, today * 97 + n as u64, 4);
        used.extend(more.iter().copied());
        // Mixed together, in a fresh order for the day.
        let mut all: Vec<i64> = ids.into_iter().chain(more).collect();
        for i in (1..all.len()).rev() {
            let j = (rng.next() * (i + 1) as f32) as usize % (i + 1);
            all.swap(i, j);
        }
        push(&format!("daily-{}", n + 1), &format!("Daily Mix {}", n + 1), all);
    }

    // On Repeat: what you played most in the last 30 days.
    let mut rep: Vec<(i64, i64)> = recent.iter().map(|(k, v)| (*k, *v)).filter(|(k, _)| by_id.contains_key(k)).collect();
    rep.sort_by_key(|(id, n)| (std::cmp::Reverse(*n), *id));
    push("on-repeat", "On Repeat", rep.into_iter().take(30).map(|(id, _)| id).collect());

    // Time Capsule: songs you played a lot over a year ago, and rarely since.
    let mut cap: Vec<(i64, i64)> = old
        .iter()
        .filter(|(id, n)| **n >= 3 && by_id.contains_key(id) && recent.get(id).copied().unwrap_or(0) == 0)
        .map(|(k, v)| (*k, *v))
        .collect();
    cap.sort_by_key(|(id, n)| (std::cmp::Reverse(*n), *id));
    push("time-capsule", "Time Capsule", cap.into_iter().take(30).map(|(id, _)| id).collect());

    // Forgotten favorites: liked or often played, but not for six months.
    let mut forgot: Vec<&Song> = songs
        .iter()
        .filter(|s| {
            (s.favorite || s.rating >= 4 || before.get(&s.id).copied().unwrap_or(0) >= 3 || s.plays >= 5)
                && s.last_played.is_some_and(|t| now - t > 180 * DAY)
        })
        .collect();
    let mut rng = Rng(today * 13 + 5);
    for i in (1..forgot.len()).rev() {
        let j = (rng.next() * (i + 1) as f32) as usize % (i + 1);
        forgot.swap(i, j);
    }
    push("forgotten", "Forgotten Favorites", forgot.into_iter().take(30).map(|s| s.id).collect());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: i64, artist: &str, genre: &str, year: i64, bpm: f32, key: &str, energy: f32) -> Song {
        Song {
            id,
            artist: artist.into(),
            artist_name: artist.into(),
            album_id: id,
            genres: genres(genre),
            year: Some(year),
            bpm: Some(bpm),
            key: Some(key.into()),
            energy: Some(energy),
            ..Default::default()
        }
    }

    #[test]
    fn alike_songs_score_higher() {
        let related = HashMap::new();
        let seed = song(1, "a", "Jazz", 1960, 120.0, "C", 0.4);
        let close = song(2, "b", "Jazz / Bebop", 1962, 121.0, "G", 0.45);
        let half_time = song(3, "c", "Jazz", 1965, 60.5, "Am", 0.4);
        let far = song(4, "d", "Metal", 2010, 180.0, "F#", 0.95);
        let s = |x: &Song| similarity(&seed, x, &related);
        assert!(s(&close) > s(&far) + 0.4, "{} vs {}", s(&close), s(&far));
        assert!(s(&half_time) > s(&far));
        assert!(s(&close) <= 1.0);
    }

    #[test]
    fn related_artists_count() {
        let mut related: HashMap<String, HashMap<String, f32>> = HashMap::new();
        related.entry("a".into()).or_default().insert("b".into(), 1.0);
        let seed = song(1, "a", "", 2000, 100.0, "C", 0.5);
        let friend = song(2, "b", "", 2000, 100.0, "C", 0.5);
        let stranger = song(3, "z", "", 2000, 100.0, "C", 0.5);
        assert!(similarity(&seed, &friend, &related) > similarity(&seed, &stranger, &related));
    }

    #[test]
    fn picks_are_varied_and_skip_what_they_should() {
        let related = HashMap::new();
        let mut songs: Vec<Song> = (0..200)
            .map(|i| song(i, &format!("artist{}", i % 20), if i % 2 == 0 { "Jazz" } else { "Rock" }, 1990, 120.0, "C", 0.5))
            .collect();
        songs[0].genres = genres("Jazz");
        let picker = Picker { songs: &songs, related: &related };
        let seed = &songs[0];
        let skip = HashSet::from([2, 4]);
        let a = picker.pick(&[seed], 30, &skip, 42, 2);
        assert_eq!(a.len(), 30);
        assert!(!a.contains(&0) && !a.contains(&2) && !a.contains(&4));
        // Mostly the seed's genre: its 10 artists, two songs each at most.
        let jazz = a.iter().filter(|id| *id % 2 == 0).count();
        assert!(jazz >= 18, "{jazz} of 30");
        // No artist more than twice.
        let mut per: HashMap<i64, usize> = HashMap::new();
        for id in &a {
            *per.entry(id % 20).or_default() += 1;
        }
        assert!(per.values().all(|n| *n <= 2));
        // Another seed, another order; the same seed, the same list.
        assert_ne!(a, picker.pick(&[seed], 30, &skip, 43, 2));
        assert_eq!(a, picker.pick(&[seed], 30, &skip, 42, 2));
    }
}
