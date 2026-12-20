//! Listening statistics from the play history: totals, top songs, artists,
//! albums and genres, and listening per month. A play is counted when half a
//! song (or four minutes) has been heard; its time counts as the whole song.

use crate::db::{row_to_track, Db, Track, TRACK_COLS};
use rusqlite::params;
use serde::Serialize;

#[derive(Serialize, Clone, Debug, Default)]
pub struct Ranked {
    pub name: String,
    pub plays: i64,
    pub ms: i64,
    pub cover_album_id: Option<i64>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Month {
    /// "2026-03"
    pub month: String,
    pub plays: i64,
    pub ms: i64,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Listening {
    pub plays: i64,
    pub ms: i64,
    pub songs: i64,
    pub artists: i64,
    pub top_songs: Vec<(Track, i64)>,
    pub top_artists: Vec<Ranked>,
    pub top_albums: Vec<(Ranked, i64)>,
    pub top_genres: Vec<Ranked>,
    pub months: Vec<Month>,
    /// Years that have plays, newest first.
    pub years: Vec<i64>,
}

/// Statistics for plays from `from` up to (not including) `to`, in Unix seconds.
/// `utc_offset` (seconds) puts plays in the listener's own months.
pub fn listening(db: &Db, from: i64, to: i64, utc_offset: i64) -> rusqlite::Result<Listening> {
    let c = db.conn.lock();
    let mut out = Listening::default();
    let range = "p.at >= ?1 AND p.at < ?2";

    c.query_row(
        &format!(
            "SELECT COUNT(*), COALESCE(SUM(t.duration_ms), 0), COUNT(DISTINCT t.id),
                    COUNT(DISTINCT lower(t.artist))
             FROM plays p JOIN tracks t ON t.id = p.track_id WHERE {range}"
        ),
        params![from, to],
        |r| {
            out.plays = r.get(0)?;
            out.ms = r.get(1)?;
            out.songs = r.get(2)?;
            out.artists = r.get(3)?;
            Ok(())
        },
    )?;

    {
        let mut st = c.prepare(&format!(
            "SELECT {TRACK_COLS}, x.n FROM (
                 SELECT p.track_id AS id, COUNT(*) AS n FROM plays p WHERE {range}
                 GROUP BY p.track_id ORDER BY n DESC, MAX(p.at) DESC LIMIT 10
             ) x JOIN tracks t ON t.id = x.id LEFT JOIN albums a ON a.id = t.album_id
             ORDER BY x.n DESC"
        ))?;
        let rows = st.query_map(params![from, to], |r| {
            Ok((row_to_track(r)?, r.get::<_, i64>(19)?))
        })?;
        out.top_songs = rows.collect::<Result<_, _>>()?;
    }

    let ranked = |sql: &str| -> rusqlite::Result<Vec<Ranked>> {
        let mut st = c.prepare(sql)?;
        let rows = st.query_map(params![from, to], |r| {
            Ok(Ranked {
                name: r.get(0)?,
                plays: r.get(1)?,
                ms: r.get(2)?,
                cover_album_id: r.get(3)?,
            })
        })?;
        rows.collect()
    };
    out.top_artists = ranked(&format!(
        "SELECT MIN(t.artist), COUNT(*), SUM(t.duration_ms),
                MAX(CASE WHEN a.has_cover = 1 THEN a.id END)
         FROM plays p JOIN tracks t ON t.id = p.track_id LEFT JOIN albums a ON a.id = t.album_id
         WHERE {range} GROUP BY lower(t.artist) ORDER BY COUNT(*) DESC LIMIT 10"
    ))?;
    out.top_genres = ranked(&format!(
        "SELECT MIN(t.genre), COUNT(*), SUM(t.duration_ms), NULL
         FROM plays p JOIN tracks t ON t.id = p.track_id
         WHERE {range} AND t.genre IS NOT NULL AND t.genre != ''
         GROUP BY lower(t.genre) ORDER BY COUNT(*) DESC LIMIT 8"
    ))?;
    {
        let mut st = c.prepare(&format!(
            "SELECT MIN(t.album), COUNT(*), SUM(t.duration_ms), t.album_id, MIN(a.artist)
             FROM plays p JOIN tracks t ON t.id = p.track_id LEFT JOIN albums a ON a.id = t.album_id
             WHERE {range} GROUP BY t.album_id ORDER BY COUNT(*) DESC LIMIT 10"
        ))?;
        let rows = st.query_map(params![from, to], |r| {
            Ok((
                Ranked {
                    name: r.get(0)?,
                    plays: r.get(1)?,
                    ms: r.get(2)?,
                    cover_album_id: r.get(3)?,
                },
                r.get::<_, i64>(3)?,
            ))
        })?;
        out.top_albums = rows.collect::<Result<_, _>>()?;
    }
    {
        let mut st = c.prepare(&format!(
            "SELECT strftime('%Y-%m', p.at + ?3, 'unixepoch') AS m, COUNT(*), SUM(t.duration_ms)
             FROM plays p JOIN tracks t ON t.id = p.track_id WHERE {range}
             GROUP BY m ORDER BY m"
        ))?;
        let rows = st.query_map(params![from, to, utc_offset], |r| {
            Ok(Month {
                month: r.get(0)?,
                plays: r.get(1)?,
                ms: r.get(2)?,
            })
        })?;
        out.months = rows.collect::<Result<_, _>>()?;
    }
    {
        let mut st = c.prepare(
            "SELECT DISTINCT CAST(strftime('%Y', at + ?1, 'unixepoch') AS INTEGER) AS y
             FROM plays ORDER BY y DESC",
        )?;
        let rows = st.query_map([utc_offset], |r| r.get(0))?;
        out.years = rows.collect::<Result<_, _>>()?;
    }
    Ok(out)
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Day {
    /// Days since 1970-01-01 in the listener's time zone.
    pub day: i64,
    pub plays: i64,
    pub ms: i64,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Activity {
    /// Days with plays among the last `days` days, oldest first.
    pub days: Vec<Day>,
    /// Days in a row with at least one play, up to today (or yesterday, so a
    /// streak doesn't look broken before the first song of the day).
    pub current_streak: i64,
    pub longest_streak: i64,
    /// Today, in the same day numbers.
    pub today: i64,
}

/// Plays per day for the activity grid, and listening streaks.
pub fn activity(db: &Db, days: i64, now: i64, utc_offset: i64) -> rusqlite::Result<Activity> {
    let c = db.conn.lock();
    let today = (now + utc_offset).div_euclid(86_400);
    let mut out = Activity { today, ..Default::default() };
    {
        let mut st = c.prepare(
            "SELECT (p.at + ?1) / 86400 AS d, COUNT(*), COALESCE(SUM(t.duration_ms), 0)
             FROM plays p JOIN tracks t ON t.id = p.track_id
             WHERE p.at + ?1 >= ?2 * 86400 GROUP BY d ORDER BY d",
        )?;
        let rows = st.query_map(params![utc_offset, today - days + 1], |r| {
            Ok(Day { day: r.get(0)?, plays: r.get(1)?, ms: r.get(2)? })
        })?;
        out.days = rows.collect::<Result<_, _>>()?;
    }
    let all: Vec<i64> = {
        let mut st = c.prepare("SELECT DISTINCT (at + ?1) / 86400 AS d FROM plays ORDER BY d")?;
        let rows = st.query_map([utc_offset], |r| r.get(0))?;
        rows.collect::<Result<_, _>>()?
    };
    let mut run = 0;
    let mut prev = i64::MIN;
    for &d in &all {
        run = if prev != i64::MIN && d == prev + 1 { run + 1 } else { 1 };
        out.longest_streak = out.longest_streak.max(run);
        prev = d;
    }
    if prev >= today - 1 {
        out.current_streak = run;
    }
    Ok(out)
}

/// Extra numbers for the year in music.
#[derive(Serialize, Clone, Debug, Default)]
pub struct YearExtra {
    /// The 50 songs played most, for a playlist.
    pub top_ids: Vec<i64>,
    /// Artists first heard in this period.
    pub new_artists: i64,
    /// Days with at least one play.
    pub days: i64,
    /// The hour (0–23, local) with the most plays.
    pub top_hour: Option<i64>,
}

pub fn year_extra(db: &Db, from: i64, to: i64, utc_offset: i64) -> rusqlite::Result<YearExtra> {
    let c = db.conn.lock();
    let mut st = c.prepare(
        "SELECT track_id FROM plays WHERE at >= ?1 AND at < ?2
         GROUP BY track_id ORDER BY COUNT(*) DESC, MAX(at) DESC LIMIT 50",
    )?;
    let top_ids = st.query_map(params![from, to], |r| r.get(0))?.collect::<Result<Vec<i64>, _>>()?;
    let new_artists = c.query_row(
        "SELECT COUNT(*) FROM (SELECT MIN(p.at) AS first FROM plays p JOIN tracks t ON t.id = p.track_id
         GROUP BY lower(t.artist)) WHERE first >= ?1 AND first < ?2",
        params![from, to],
        |r| r.get(0),
    )?;
    let days = c.query_row(
        "SELECT COUNT(DISTINCT (at + ?3) / 86400) FROM plays WHERE at >= ?1 AND at < ?2",
        params![from, to, utc_offset],
        |r| r.get(0),
    )?;
    let top_hour = c
        .query_row(
            "SELECT ((at + ?3) % 86400) / 3600 AS h FROM plays WHERE at >= ?1 AND at < ?2
             GROUP BY h ORDER BY COUNT(*) DESC LIMIT 1",
            params![from, to, utc_offset],
            |r| r.get(0),
        )
        .ok();
    Ok(YearExtra { top_ids, new_artists, days, top_hour })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_and_ranks_plays() {
        let dir = std::env::temp_dir().join(format!("yorify-listen-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Db::open(&dir.join("t.db")).unwrap();
        {
            let c = db.conn.lock();
            for (id, title, artist, genre) in [
                (1, "One", "Alpha", "Jazz"),
                (2, "Two", "Alpha", "Jazz"),
                (3, "Three", "Beta", "Folk"),
            ] {
                c.execute(
                    "INSERT INTO tracks (id, path, mtime, size, title, artist, album, genre, duration_ms, album_id, added_at)
                     VALUES (?1, ?2, 0, 0, ?3, ?4, 'Al', ?5, 60000, 7, 0)",
                    params![id, format!("/m/{id}.flac"), title, artist, genre],
                )
                .unwrap();
            }
            // Jan 2026: song 1 three times, song 3 once. Feb 2026: song 2 once.
            for (id, at) in [
                (1, 1_767_300_000),
                (1, 1_767_400_000),
                (1, 1_767_500_000),
                (3, 1_767_600_000),
                (2, 1_770_100_000),
            ] {
                c.execute(
                    "INSERT INTO plays (track_id, at) VALUES (?, ?)",
                    params![id, at],
                )
                .unwrap();
            }
        }
        let all = listening(&db, 0, i64::MAX, 0).unwrap();
        assert_eq!(
            (all.plays, all.ms, all.songs, all.artists),
            (5, 300_000, 3, 2)
        );
        assert_eq!(all.top_songs[0].0.title, "One");
        assert_eq!(all.top_songs[0].1, 3);
        assert_eq!(all.top_artists[0].name, "Alpha");
        assert_eq!(all.top_artists[0].plays, 4);
        assert_eq!(all.top_genres[0].name, "Jazz");
        assert_eq!(
            all.months
                .iter()
                .map(|m| (m.month.as_str(), m.plays))
                .collect::<Vec<_>>(),
            [("2026-01", 4), ("2026-02", 1)]
        );
        assert_eq!(all.years, [2026]);
        let feb = listening(&db, 1_769_904_000, 1_772_323_200, 0).unwrap();
        assert_eq!(feb.plays, 1);
        assert_eq!(feb.top_songs[0].0.title, "Two");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn days_and_streaks() {
        let dir = std::env::temp_dir().join(format!("yorify-streak-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Db::open(&dir.join("t.db")).unwrap();
        let day = 86_400;
        let today = 20_000;
        {
            let c = db.conn.lock();
            c.execute(
                "INSERT INTO tracks (id, path, mtime, size, title, artist, album, duration_ms, album_id, added_at)
                 VALUES (1, '/m/1.flac', 0, 0, 'One', 'A', 'Al', 60000, 1, 0)",
                [],
            )
            .unwrap();
            // Four days in a row long ago, then yesterday and the day before
            // (twice), and nothing yet today.
            for d in [today - 30, today - 29, today - 28, today - 27, today - 2, today - 2, today - 1] {
                c.execute("INSERT INTO plays (track_id, at) VALUES (1, ?)", [d * day + 3600]).unwrap();
            }
        }
        let a = activity(&db, 7, today * day + 7200, 0).unwrap();
        assert_eq!(a.today, today);
        assert_eq!(a.longest_streak, 4);
        assert_eq!(a.current_streak, 2);
        assert_eq!(
            a.days,
            [
                Day { day: today - 2, plays: 2, ms: 120_000 },
                Day { day: today - 1, plays: 1, ms: 60_000 }
            ]
        );
        // Two days without music end the streak.
        let later = activity(&db, 7, (today + 1) * day + 7200, 0).unwrap();
        assert_eq!(later.current_streak, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
