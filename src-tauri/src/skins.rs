//! Skins: files that change Yorify's colours and corner radius.
//!
//! A skin is a `.json` file in the `skins` folder of Yorify's data folder:
//!
//! ```json
//! { "name": "Night Blue", "author": "…",
//!   "light": { "--bg": "#f4f6ff", "--accent": "#3b4fd2" },
//!   "dark":  { "--bg": "#0d1020" } }
//! ```
//!
//! Only the interface's own variables are accepted, with plain colours,
//! shadows or pixel sizes as values, so a skin can't load anything from
//! outside or break the layout. A skin with only one of "light" and "dark"
//! uses it for both. See docs/skins.md.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Variables a skin may set, and what kind of value each takes.
pub const VARIABLES: &[(&str, Kind)] = &[
    ("--bg", Kind::Color),
    ("--bg-elev", Kind::Color),
    ("--bg-hover", Kind::Color),
    ("--bg-active", Kind::Color),
    ("--material", Kind::Color),
    ("--material-solid", Kind::Color),
    ("--border", Kind::Color),
    ("--text", Kind::Color),
    ("--text-2", Kind::Color),
    ("--text-3", Kind::Color),
    ("--accent", Kind::Color),
    ("--accent-text", Kind::Color),
    ("--on-accent", Kind::Color),
    ("--danger", Kind::Color),
    ("--scrim", Kind::Color),
    ("--shadow", Kind::Shadow),
    ("--radius-sm", Kind::Size),
    ("--radius", Kind::Size),
    ("--radius-lg", Kind::Size),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Color,
    Shadow,
    Size,
}

#[derive(Deserialize)]
struct SkinFile {
    name: Option<String>,
    author: Option<String>,
    #[serde(default)]
    light: BTreeMap<String, String>,
    #[serde(default)]
    dark: BTreeMap<String, String>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Skin {
    /// The file name without `.json`.
    pub id: String,
    pub name: String,
    pub author: Option<String>,
    pub light: BTreeMap<String, String>,
    pub dark: BTreeMap<String, String>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Skins {
    pub folder: String,
    pub skins: Vec<Skin>,
    /// Files that couldn't be used, with the reason.
    pub problems: Vec<(String, String)>,
}

fn is_color(v: &str) -> bool {
    let v = v.trim().to_ascii_lowercase();
    if let Some(hex) = v.strip_prefix('#') {
        return matches!(hex.len(), 3 | 4 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit());
    }
    for f in ["rgb(", "rgba(", "hsl(", "hsla("] {
        if let Some(inner) = v.strip_prefix(f).and_then(|r| r.strip_suffix(')')) {
            return !inner.is_empty()
                && inner
                    .chars()
                    .all(|c| c.is_ascii_digit() || " .,%/deg".contains(c));
        }
    }
    v == "transparent"
        || (!v.is_empty() && v.len() <= 20 && v.chars().all(|c| c.is_ascii_lowercase()))
}

fn is_size(v: &str) -> bool {
    v.trim()
        .strip_suffix("px")
        .and_then(|n| n.trim().parse::<f32>().ok())
        .map(|n| (0.0..=40.0).contains(&n))
        .unwrap_or(false)
}

/// Shadows: "none", or offsets in px and colours, separated by commas.
fn is_shadow(v: &str) -> bool {
    let v = v.trim();
    if v == "none" {
        return true;
    }
    let mut depth = 0;
    let mut part = String::new();
    let mut parts = vec![];
    for c in v.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(std::mem::take(&mut part));
                continue;
            }
            _ => {}
        }
        part.push(c);
    }
    parts.push(part);
    parts.iter().all(|p| {
        // Tokens split on spaces outside brackets: offsets, then the colour last.
        let mut tokens: Vec<String> = vec![String::new()];
        let mut depth = 0;
        for c in p.trim().chars() {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                ' ' if depth == 0 => {
                    if !tokens.last().unwrap().is_empty() {
                        tokens.push(String::new());
                    }
                    continue;
                }
                _ => {}
            }
            tokens.last_mut().unwrap().push(c);
        }
        let Some(color) = tokens.pop() else {
            return false;
        };
        (2..=4).contains(&tokens.len())
            && is_color(&color)
            && tokens
                .iter()
                .all(|t| t == "0" || is_size(t.trim_start_matches('-')))
    })
}

fn check(vars: BTreeMap<String, String>) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    for (k, v) in vars {
        let kind = VARIABLES
            .iter()
            .find(|(name, _)| *name == k)
            .map(|(_, kind)| *kind)
            .ok_or_else(|| format!("{k} isn't a variable a skin can change"))?;
        let ok = match kind {
            Kind::Color => is_color(&v),
            Kind::Size => is_size(&v),
            Kind::Shadow => is_shadow(&v),
        };
        if !ok {
            return Err(format!("{k}: “{v}” isn't a valid value"));
        }
        out.insert(k, v.trim().to_string());
    }
    Ok(out)
}

pub fn parse(id: &str, json: &str) -> Result<Skin, String> {
    let f: SkinFile = serde_json::from_str(json).map_err(|e| format!("not valid JSON: {e}"))?;
    let mut light = check(f.light)?;
    let mut dark = check(f.dark)?;
    if light.is_empty() && dark.is_empty() {
        return Err("it sets no colours (add \"light\" or \"dark\")".into());
    }
    if light.is_empty() {
        light = dark.clone();
    } else if dark.is_empty() {
        dark = light.clone();
    }
    Ok(Skin {
        id: id.to_string(),
        name: f
            .name
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| id.to_string()),
        author: f.author,
        light,
        dark,
    })
}

/// Reads every skin in `dir` (made if missing).
pub fn list(dir: &Path) -> Skins {
    let _ = std::fs::create_dir_all(dir);
    let mut out = Skins {
        folder: dir.to_string_lossy().to_string(),
        ..Default::default()
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    let mut files: Vec<_> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension()
                .map(|e| e.eq_ignore_ascii_case("json"))
                .unwrap_or(false)
        })
        .collect();
    files.sort();
    for p in files {
        let id = p
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let file = p
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let text = match std::fs::read(&p) {
            Ok(b) if b.len() <= 64 * 1024 => String::from_utf8_lossy(&b).to_string(),
            Ok(_) => {
                out.problems.push((file, "the file is too big".into()));
                continue;
            }
            Err(e) => {
                out.problems.push((file, e.to_string()));
                continue;
            }
        };
        match parse(&id, &text) {
            Ok(s) => out.skins.push(s),
            Err(e) => out.problems.push((file, e)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_plain_values_only() {
        let s = parse(
            "blue",
            r##"{"name":"Blue","light":{"--bg":"#f4f6ff","--accent":"rgb(59, 79, 210)","--radius":"6px",
                "--shadow":"0 8px 24px rgba(0, 0, 0, 0.2), 0 1px 3px #0003"}}"##,
        )
        .unwrap();
        assert_eq!(s.name, "Blue");
        assert_eq!(s.dark, s.light, "one mode is used for both");
        assert!(parse(
            "x",
            r#"{"light":{"--bg":"url(https://example.com/a.png)"}}"#
        )
        .is_err());
        assert!(parse("x", r#"{"light":{"--bg":"red; } body { display: none"}}"#).is_err());
        assert!(parse("x", r#"{"light":{"--player-h":"10px"}}"#).is_err());
        assert!(parse("x", r#"{"light":{"--radius":"999px"}}"#).is_err());
        assert!(parse("x", r#"{"light":{}}"#).is_err());
        assert!(parse("x", "not json").is_err());
    }

    #[test]
    fn lists_a_folder_and_reports_problems() {
        let dir = std::env::temp_dir().join(format!("yorify-skins-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("good.json"), r##"{"dark":{"--bg":"#000"}}"##).unwrap();
        std::fs::write(
            dir.join("bad.json"),
            r#"{"dark":{"--bg":"expression(alert(1))"}}"#,
        )
        .unwrap();
        std::fs::write(dir.join("notes.txt"), "ignored").unwrap();
        let s = list(&dir);
        assert_eq!(s.skins.len(), 1);
        assert_eq!(s.skins[0].id, "good");
        assert_eq!(s.problems.len(), 1);
        assert_eq!(s.problems[0].0, "bad.json");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
