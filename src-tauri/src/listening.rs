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
}
