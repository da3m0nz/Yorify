//! Profiles: separate libraries, each with its own folders, database, artwork,
//! lyrics and settings (for example music and audiobooks, or one per person).
//! The first profile keeps the app data folder itself, so libraries from before
//! profiles existed carry on unchanged; others live in `profiles/<id>/`.
//! Switching restarts Yorify.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const MAIN: &str = "main";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Profile {
    pub id: String,
    pub name: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Profiles {
    pub current: String,
    pub list: Vec<Profile>,
}

impl Default for Profiles {
    fn default() -> Self {
        Profiles { current: MAIN.into(), list: vec![Profile { id: MAIN.into(), name: "Music".into() }] }
    }
}

fn file(root: &Path) -> PathBuf {
    root.join("profiles.json")
}

pub fn load(root: &Path) -> Profiles {
    let mut p: Profiles = std::fs::read_to_string(file(root))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    if !p.list.iter().any(|x| x.id == MAIN) {
        p.list.insert(0, Profiles::default().list.remove(0));
    }
    if !p.list.iter().any(|x| x.id == p.current) {
        p.current = MAIN.into();
    }
    p
}

fn save(root: &Path, p: &Profiles) -> Result<(), String> {
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let tmp = root.join("profiles.json.partial");
    std::fs::write(&tmp, serde_json::to_string_pretty(p).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, file(root)).map_err(|e| e.to_string())
}

/// Where a profile keeps its library.
pub fn dir(root: &Path, id: &str) -> PathBuf {
    if id == MAIN {
        root.to_path_buf()
    } else {
        root.join("profiles").join(id)
    }
}

/// The folder of the profile in use.
pub fn current_dir(root: &Path) -> PathBuf {
    dir(root, &load(root).current)
}

fn clean(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give the profile a name.".into());
    }
    Ok(name.chars().take(60).collect())
}

pub fn create(root: &Path, name: &str) -> Result<Profile, String> {
    let name = clean(name)?;
    let mut p = load(root);
    // A short id from the time, unique among the profiles.
    let mut n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let id = loop {
        let id = format!("p{n:x}");
        if !p.list.iter().any(|x| x.id == id) && !dir(root, &id).exists() {
            break id;
        }
        n += 1;
    };
    std::fs::create_dir_all(dir(root, &id)).map_err(|e| e.to_string())?;
    let profile = Profile { id, name };
    p.list.push(profile.clone());
    save(root, &p)?;
    Ok(profile)
}

pub fn rename(root: &Path, id: &str, name: &str) -> Result<(), String> {
    let name = clean(name)?;
    let mut p = load(root);
    let entry = p.list.iter_mut().find(|x| x.id == id).ok_or("No such profile.")?;
    entry.name = name;
    save(root, &p)
}

/// Deletes a profile and its library (not the music). Not the one in use, nor the first.
pub fn delete(root: &Path, id: &str) -> Result<(), String> {
    let mut p = load(root);
    if id == MAIN {
        return Err("The first profile can't be deleted.".into());
    }
    if id == p.current {
        return Err("Switch to another profile first.".into());
    }
    p.list.retain(|x| x.id != id);
    save(root, &p)?;
    let d = dir(root, id);
    if d.starts_with(root.join("profiles")) {
        let _ = std::fs::remove_dir_all(d);
    }
    Ok(())
}

pub fn set_current(root: &Path, id: &str) -> Result<(), String> {
    let mut p = load(root);
    if !p.list.iter().any(|x| x.id == id) {
        return Err("No such profile.".into());
    }
    p.current = id.into();
    save(root, &p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_live_and_die() {
        let root = std::env::temp_dir().join(format!("yorify-profiles-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(load(&root), Profiles::default());
        assert_eq!(current_dir(&root), root);

        let books = create(&root, "  Audiobooks ").unwrap();
        assert_eq!(books.name, "Audiobooks");
        assert!(dir(&root, &books.id).is_dir());
        assert!(create(&root, "   ").is_err());

        set_current(&root, &books.id).unwrap();
        assert_eq!(current_dir(&root), root.join("profiles").join(&books.id));
        assert!(delete(&root, &books.id).is_err(), "not the one in use");
        assert!(delete(&root, MAIN).is_err());

        rename(&root, &books.id, "Books").unwrap();
        set_current(&root, MAIN).unwrap();
        delete(&root, &books.id).unwrap();
        assert!(!dir(&root, &books.id).exists());
        assert_eq!(load(&root).list.len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }
}
