//! Smart playlists you make yourself: a list of rules ("Genre contains Jazz",
//! "Rating is at least 4", "Added in the last 30 days") turned into SQL with
//! bound values, so a rule can never change the query itself.

use rusqlite::types::Value;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Rules {
    /// Songs must match every rule (true) or any rule (false).
    pub all: bool,
    pub rules: Vec<Rule>,
    /// "artist", "album", "title", "year", "added", "played", "most-played", "rating" or "random".
    pub order: String,
    /// The most songs to show; 0 means no limit.
    pub limit: u32,
}

impl Default for Rules {
    fn default() -> Self {
        Rules {
            all: true,
            rules: vec![],
            order: "artist".into(),
            limit: 0,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Rule {
    pub field: String,
    pub op: String,
    pub value: String,
}

enum Kind {
    Text,
    Number,
    /// A Unix time in seconds; compared in days before now.
    Date,
}

fn column(field: &str) -> Option<(&'static str, Kind)> {
    Some(match field {
        "title" => ("t.title", Kind::Text),
        "artist" => ("t.artist", Kind::Text),
        "album" => ("t.album", Kind::Text),
        "album_artist" => ("COALESCE(t.album_artist, t.artist)", Kind::Text),
        "genre" => ("COALESCE(t.genre, '')", Kind::Text),
        "format" => ("COALESCE(t.codec, '')", Kind::Text),
        "path" => ("t.path", Kind::Text),
        "year" => ("t.year", Kind::Number),
        "rating" => ("t.rating", Kind::Number),
        "plays" => ("t.play_count", Kind::Number),
        // Minutes, so people don't have to think in milliseconds.
        "length" => ("(t.duration_ms / 60000.0)", Kind::Number),
        "bitrate" => ("t.bitrate", Kind::Number),
        "sample_rate" => ("t.sample_rate", Kind::Number),
        "bit_depth" => ("t.bit_depth", Kind::Number),
        "favorite" => ("t.favorite", Kind::Number),
        "added" => ("t.added_at", Kind::Date),
        "played" => ("t.last_played", Kind::Date),
        _ => return None,
    })
}

fn like(s: &str) -> String {
    s.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

/// The WHERE clause, its values, the ORDER BY and the LIMIT.
pub fn to_sql(r: &Rules, now: i64) -> (String, Vec<Value>, String, i64) {
    let mut parts = vec![];
    let mut args: Vec<Value> = vec![];
    for rule in &r.rules {
        let Some((col, kind)) = column(&rule.field) else {
            continue;
        };
        let v = rule.value.trim();
        let part = match kind {
            Kind::Text => {
                let (sql, arg) = match rule.op.as_str() {
                    "is" => (format!("{col} = ? COLLATE NOCASE"), v.to_string()),
                    "is_not" => (format!("{col} != ? COLLATE NOCASE"), v.to_string()),
                    "starts" => (format!("{col} LIKE ? ESCAPE '\\'"), format!("{}%", like(v))),
                    "not_contains" => (
                        format!("{col} NOT LIKE ? ESCAPE '\\'"),
                        format!("%{}%", like(v)),
                    ),
                    _ => (format!("{col} LIKE ? ESCAPE '\\'"), format!("%{}%", like(v))),
                };
                args.push(Value::Text(arg));
                sql
            }
            Kind::Number => {
                let Ok(n) = v.parse::<f64>() else { continue };
                let op = match rule.op.as_str() {
                    "is_not" => "!=",
                    "gt" => ">",
                    "lt" => "<",
                    "gte" => ">=",
                    "lte" => "<=",
                    _ => "=",
                };
                args.push(Value::Real(n));
                format!("COALESCE({col}, 0) {op} ?")
            }
            Kind::Date => {
                let Ok(days) = v.parse::<f64>() else { continue };
                let since = now - (days * 86_400.0) as i64;
                args.push(Value::Integer(since));
                if rule.op == "not_within" {
                    format!("({col} IS NULL OR {col} < ?)")
                } else {
                    format!("{col} >= ?")
                }
            }
        };
        parts.push(part);
    }
    let filter = if parts.is_empty() {
        "1".to_string()
    } else {
        parts.join(if r.all { " AND " } else { " OR " })
    };
    let order = match r.order.as_str() {
        "album" => "t.album COLLATE NOCASE, t.album_id, t.disc_no, t.track_no",
        "title" => "t.title COLLATE NOCASE",
        "year" => "t.year DESC, t.album_id, t.disc_no, t.track_no",
        "added" => "t.added_at DESC, t.album_id, t.disc_no, t.track_no",
        "played" => "t.last_played DESC",
        "most-played" => "t.play_count DESC, t.last_played DESC",
        "rating" => "t.rating DESC, t.play_count DESC",
        "random" => "RANDOM()",
        _ => "t.artist COLLATE NOCASE, t.album_id, t.disc_no, t.track_no",
    };
    let limit = if r.limit == 0 { 10_000 } else { r.limit.min(10_000) as i64 };
    (format!("({filter})"), args, order.to_string(), limit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_bound_sql() {
        let r = Rules {
            all: false,
            rules: vec![
                Rule {
                    field: "genre".into(),
                    op: "contains".into(),
                    value: "50%_off".into(),
                },
                Rule {
                    field: "rating".into(),
                    op: "gte".into(),
                    value: "4".into(),
                },
                Rule {
                    field: "added".into(),
                    op: "within".into(),
                    value: "30".into(),
                },
                Rule {
                    field: "nonsense".into(),
                    op: "is".into(),
                    value: "x".into(),
                },
            ],
            order: "random".into(),
            limit: 25,
        };
        let (w, args, order, limit) = to_sql(&r, 100 * 86_400);
        assert_eq!(
            w,
            "(COALESCE(t.genre, '') LIKE ? ESCAPE '\\' OR COALESCE(t.rating, 0) >= ? OR t.added_at >= ?)"
        );
        assert_eq!(args[0], Value::Text("%50\\%\\_off%".into()));
        assert_eq!(args[2], Value::Integer(70 * 86_400));
        assert_eq!((order.as_str(), limit), ("RANDOM()", 25));
    }
}
