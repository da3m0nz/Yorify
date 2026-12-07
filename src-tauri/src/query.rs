//! Advanced search: the search box also understands expressions such as
//! `genre is jazz and year > 1990 and rating >= 4` or
//! `(artist has davis or artist has coltrane) and not format is mp3`.
//!
//! A query only counts as an expression when it has at least one condition
//! with a known field and an operator; anything else is an ordinary search.
//! Values are always bound, never pasted into the SQL.

use rusqlite::types::Value;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Text,
    Number,
    /// A Unix time; `within N` means in the last N days.
    Date,
}

/// The column (as an SQL expression over `t`) and kind of a field name.
fn field(name: &str) -> Option<(&'static str, Kind)> {
    Some(match name {
        "title" => ("t.title", Kind::Text),
        "artist" => ("t.artist", Kind::Text),
        "album" => ("t.album", Kind::Text),
        "albumartist" | "album_artist" => ("COALESCE(t.album_artist, t.artist)", Kind::Text),
        "genre" => ("COALESCE(t.genre, '')", Kind::Text),
        "format" | "codec" => ("COALESCE(t.codec, '')", Kind::Text),
        "path" | "file" | "folder" => ("t.path", Kind::Text),
        "year" | "date" => ("t.year", Kind::Number),
        "rating" | "stars" => ("t.rating", Kind::Number),
        "plays" | "playcount" | "play_count" => ("t.play_count", Kind::Number),
        // Minutes.
        "length" | "duration" | "minutes" => ("(t.duration_ms / 60000.0)", Kind::Number),
        "bitrate" | "kbps" => ("t.bitrate", Kind::Number),
        // kHz, so 44.1 and 96 work.
        "samplerate" | "sample_rate" | "rate" | "khz" => ("(t.sample_rate / 1000.0)", Kind::Number),
        "bits" | "bitdepth" | "bit_depth" => ("t.bit_depth", Kind::Number),
        "track" | "tracknumber" => ("t.track_no", Kind::Number),
        "disc" | "discnumber" => ("t.disc_no", Kind::Number),
        "favorite" | "loved" => ("t.favorite", Kind::Number),
        "added" => ("t.added_at", Kind::Date),
        "played" | "lastplayed" | "last_played" => ("t.last_played", Kind::Date),
        _ => return None,
    })
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Word(String),
    Quoted(String),
    Op(&'static str),
    Open,
    Close,
}

fn lex(q: &str) -> Vec<Tok> {
    let mut out = vec![];
    let mut it = q.chars().peekable();
    while let Some(&c) = it.peek() {
        match c {
            c if c.is_whitespace() => {
                it.next();
            }
            '(' => {
                it.next();
                out.push(Tok::Open);
            }
            ')' => {
                it.next();
                out.push(Tok::Close);
            }
            '"' | '\'' => {
                it.next();
                let mut s = String::new();
                for ch in it.by_ref() {
                    if ch == c {
                        break;
                    }
                    s.push(ch);
                }
                out.push(Tok::Quoted(s));
            }
            '>' | '<' | '=' | '!' | '~' => {
                it.next();
                let eq = it.peek() == Some(&'=');
                if eq {
                    it.next();
                }
                out.push(Tok::Op(match (c, eq) {
                    ('>', true) => ">=",
                    ('>', false) => ">",
                    ('<', true) => "<=",
                    ('<', false) => "<",
                    ('!', _) => "!=",
                    ('~', _) => "has",
                    _ => "=",
                }));
            }
            _ => {
                let mut s = String::new();
                while let Some(&ch) = it.peek() {
                    if ch.is_whitespace() || "()<>=!~\"".contains(ch) {
                        break;
                    }
                    s.push(ch);
                    it.next();
                }
                out.push(Tok::Word(s));
            }
        }
    }
    out
}

struct Parser {
    toks: Vec<Tok>,
    at: usize,
    args: Vec<Value>,
    now: i64,
    conditions: usize,
}

fn is_word(t: Option<&Tok>, w: &str) -> bool {
    matches!(t, Some(Tok::Word(x)) if x.eq_ignore_ascii_case(w))
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.at)
    }
    fn next(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.at).cloned();
        self.at += 1;
        t
    }

    // or := and ("or" and)*
    fn or(&mut self) -> Option<String> {
        let mut parts = vec![self.and()?];
        while is_word(self.peek(), "or") || is_word(self.peek(), "||") {
            self.next();
            parts.push(self.and()?);
        }
        Some(if parts.len() == 1 {
            parts.remove(0)
        } else {
            format!("({})", parts.join(" OR "))
        })
    }

    // and := not ("and"? not)*
    fn and(&mut self) -> Option<String> {
        let mut parts = vec![self.not()?];
        loop {
            if is_word(self.peek(), "and") || is_word(self.peek(), "&&") {
                self.next();
            } else if self.peek().is_none() || self.peek() == Some(&Tok::Close) || is_word(self.peek(), "or") {
                break;
            }
            parts.push(self.not()?);
        }
        Some(if parts.len() == 1 {
            parts.remove(0)
        } else {
            format!("({})", parts.join(" AND "))
        })
    }

    // not := "not" not | "(" or ")" | condition
    fn not(&mut self) -> Option<String> {
        if is_word(self.peek(), "not") {
            self.next();
            return Some(format!("NOT {}", self.not()?));
        }
        if self.peek() == Some(&Tok::Open) {
            self.next();
            let inner = self.or()?;
            if self.next() != Some(Tok::Close) {
                return None;
            }
            // `or` and `and` already bracket what has more than one part.
            return Some(inner);
        }
        self.condition()
    }

    fn condition(&mut self) -> Option<String> {
        let Some(Tok::Word(name)) = self.next() else {
            return None;
        };
        let (col, kind) = field(&name.to_lowercase())?;
        // The operator: a symbol, or words like "is", "is not", "has", "not has", "starts", "within".
        let mut op = match self.next()? {
            Tok::Op(o) => o.to_string(),
            Tok::Word(w) => w.to_lowercase(),
            _ => return None,
        };
        if (op == "is" || op == "does") && is_word(self.peek(), "not") {
            self.next();
            op = "!=".into();
        } else if op == "not" {
            let w = match self.next()? {
                Tok::Word(w) => w.to_lowercase(),
                _ => return None,
            };
            op = match w.as_str() {
                "has" | "contains" => "not has".into(),
                "is" => "!=".into(),
                _ => return None,
            };
        }
        let op = match op.as_str() {
            "is" | "=" | "==" | "equals" => "=",
            "!=" | "isnot" => "!=",
            "has" | "contains" | "like" => "has",
            "not has" => "not has",
            "starts" | "startswith" => "starts",
            ">" | "greater" | "over" | "after" => ">",
            "<" | "less" | "under" | "before" => "<",
            ">=" => ">=",
            "<=" => "<=",
            "within" | "last" | "during" => "within",
            "missing" | "empty" => "missing",
            "present" => "present",
            _ => return None,
        };
        self.conditions += 1;
        if op == "missing" || op == "present" {
            let test = if op == "missing" { "=" } else { "!=" };
            return Some(match kind {
                Kind::Text => format!("(NULLIF({col}, '') IS NULL) {test} 1"),
                _ => format!("({col} IS NULL) {test} 1"),
            });
        }
        let value = self.value()?;
        match kind {
            Kind::Text => {
                let esc = value.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
                let (sql, arg) = match op {
                    "=" => (format!("{col} = ? COLLATE NOCASE"), value),
                    "!=" => (format!("{col} != ? COLLATE NOCASE"), value),
                    "starts" => (format!("{col} LIKE ? ESCAPE '\\'"), format!("{esc}%")),
                    "not has" => (format!("{col} NOT LIKE ? ESCAPE '\\'"), format!("%{esc}%")),
                    "has" => (format!("{col} LIKE ? ESCAPE '\\'"), format!("%{esc}%")),
                    _ => return None,
                };
                self.args.push(Value::Text(arg));
                Some(sql)
            }
            Kind::Number => {
                let n: f64 = value.parse().ok()?;
                let sym = match op {
                    "=" | "!=" | ">" | "<" | ">=" | "<=" => op,
                    _ => return None,
                };
                self.args.push(Value::Real(n));
                Some(format!("COALESCE({col}, 0) {sym} ?"))
            }
            Kind::Date => {
                // "added within 30" (days), or "played > 2024" / "added < 2020-06-01".
                if op == "within" {
                    let days: f64 = value.trim_end_matches('d').parse().ok()?;
                    self.args.push(Value::Integer(self.now - (days * 86_400.0) as i64));
                    return Some(format!("COALESCE({col}, 0) >= ?"));
                }
                let t = date(&value)?;
                let sym = match op {
                    ">" | ">=" | "<" | "<=" => op,
                    _ => return None,
                };
                self.args.push(Value::Integer(t));
                Some(format!("COALESCE({col}, 0) {sym} ?"))
            }
        }
    }

    /// One value: a quoted string, or the words up to the next keyword or bracket.
    fn value(&mut self) -> Option<String> {
        if let Some(Tok::Quoted(s)) = self.peek() {
            let s = s.clone();
            self.next();
            return Some(s);
        }
        let mut words = vec![];
        while let Some(Tok::Word(w)) = self.peek() {
            let lw = w.to_lowercase();
            if !words.is_empty() && matches!(lw.as_str(), "and" | "or" | "&&" | "||") {
                break;
            }
            words.push(w.clone());
            self.next();
            // A field name after a value starts the next condition ("genre is jazz year > 1990").
            if let (Some(Tok::Word(n)), Some(t)) = (self.peek(), self.toks.get(self.at + 1)) {
                if field(&n.to_lowercase()).is_some() && matches!(t, Tok::Op(_)) {
                    break;
                }
            }
        }
        (!words.is_empty()).then(|| words.join(" "))
    }
}

/// "2024", "2024-06" or "2024-06-01" as a Unix time (UTC midnight).
fn date(s: &str) -> Option<i64> {
    let mut p = s.split('-').map(|x| x.parse::<i64>());
    let y = p.next()?.ok()?;
    let m = p.next().map(|r| r.ok()).unwrap_or(Some(1))?;
    let d = p.next().map(|r| r.ok()).unwrap_or(Some(1))?;
    if !(1900..=3000).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // Days from 1970-01-01 (proleptic Gregorian).
    let (y2, m2) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * m2 + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some((era * 146_097 + doe - 719_468) * 86_400)
}

/// The WHERE clause and its values, if `q` is an expression.
pub fn parse(q: &str, now: i64) -> Option<(String, Vec<Value>)> {
    let toks = lex(q);
    // Cheap test first: an operator symbol or word must be there.
    let has_op = toks.iter().any(|t| match t {
        Tok::Op(_) => true,
        Tok::Word(w) => matches!(
            w.to_lowercase().as_str(),
            "is" | "has" | "contains" | "starts" | "within" | "missing" | "present"
        ),
        _ => false,
    });
    if !has_op {
        return None;
    }
    let mut p = Parser {
        toks,
        at: 0,
        args: vec![],
        now,
        conditions: 0,
    };
    let sql = p.or()?;
    (p.at >= p.toks.len() && p.conditions > 0).then_some((sql, p.args))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_words_are_not_expressions() {
        assert!(parse("miles davis", 0).is_none());
        assert!(parse("is this love", 0).is_none());
        assert!(parse("love > hate", 0).is_none());
    }

    #[test]
    fn builds_bound_sql() {
        let (sql, args) = parse("genre is jazz and year > 1990 and rating >= 4", 0).unwrap();
        assert_eq!(
            sql,
            "(COALESCE(t.genre, '') = ? COLLATE NOCASE AND COALESCE(t.year, 0) > ? AND COALESCE(t.rating, 0) >= ?)"
        );
        assert_eq!(args, vec![Value::Text("jazz".into()), Value::Real(1990.0), Value::Real(4.0)]);

        let (sql, args) = parse("(artist has miles davis or artist ~ 'Coltrane') and not format is mp3", 0).unwrap();
        assert_eq!(
            sql,
            "((t.artist LIKE ? ESCAPE '\\' OR t.artist LIKE ? ESCAPE '\\') AND NOT COALESCE(t.codec, '') = ? COLLATE NOCASE)"
        );
        assert_eq!(args[0], Value::Text("%miles davis%".into()));

        // "and" may be left out between conditions.
        let (sql, _) = parse("genre is rock year < 1980", 0).unwrap();
        assert!(sql.contains(" AND "));

        let (sql, args) = parse("added within 30", 100 * 86_400).unwrap();
        assert_eq!(sql, "COALESCE(t.added_at, 0) >= ?");
        assert_eq!(args, vec![Value::Integer(70 * 86_400)]);

        assert_eq!(date("2000-03-01"), Some(951_868_800));
        assert!(parse("genre missing", 0).is_some());
        assert!(parse("genre is", 0).is_none());
        assert!(parse("year > abc", 0).is_none());
    }
}
