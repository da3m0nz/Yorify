//! Last.fm scrobbling.
//!
//! Yorify's API key and shared secret are injected at build time from the
//! LASTFM_API_KEY and LASTFM_API_SECRET environment variables (GitHub Actions
//! secrets), so they never live in the repository. Builds without them report
//! Last.fm as unavailable. The user's session key is stored in the library database.
//!
//! Scrobbling follows Last.fm's rules: songs longer than 30 seconds, once half of the
//! song or 4 minutes have played, whichever comes first.

use crate::db::{now_secs, Db};
use crate::player::PlayerState;
use md5::{Digest, Md5};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

const API_KEY: Option<&str> = option_env!("LASTFM_API_KEY");
const API_SECRET: Option<&str> = option_env!("LASTFM_API_SECRET");
const API_URL: &str = "https://ws.audioscrobbler.com/2.0/";

#[derive(Serialize, Deserialize, Clone)]
struct Session {
    name: String,
    key: String,
}

#[derive(Serialize)]
pub struct LastfmInfo {
    pub available: bool,
    pub user: Option<String>,
}

/// The song being listened to, for deciding when to scrobble.
struct Listening {
    track_id: i64,
    started_at: i64,
    last_pos: u64,
    scrobbled: bool,
}

pub struct Lastfm {
    db: Arc<Db>,
    session: Mutex<Option<Session>>,
    pending_token: Mutex<Option<String>>,
    listening: Mutex<Option<Listening>>,
}

fn keys() -> Result<(&'static str, &'static str), String> {
    match (
        API_KEY.filter(|k| !k.is_empty()),
        API_SECRET.filter(|s| !s.is_empty()),
    ) {
        (Some(k), Some(s)) => Ok((k, s)),
        _ => Err("Last.fm isn't set up in this build".into()),
    }
}

/// Last.fm's request signature: md5 of the sorted key/value pairs, then the secret.
pub fn sign(params: &BTreeMap<&str, String>, secret: &str) -> String {
    let mut s = String::new();
    for (k, v) in params {
        if *k != "format" && *k != "callback" {
            s.push_str(k);
            s.push_str(v);
        }
    }
    s.push_str(secret);
    format!("{:x}", Md5::digest(s.as_bytes()))
}

async fn call(mut params: BTreeMap<&str, String>) -> Result<serde_json::Value, String> {
    let (key, secret) = keys()?;
    params.insert("api_key", key.to_string());
    let sig = sign(&params, secret);
    params.insert("api_sig", sig);
    params.insert("format", "json".into());
    let v: serde_json::Value = crate::online::client()?
        .post(API_URL)
        .form(&params)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    if let Some(msg) = v
        .get("message")
        .and_then(|m| m.as_str())
        .filter(|_| v.get("error").is_some())
    {
        return Err(msg.to_string());
    }
    Ok(v)
}

impl Lastfm {
    pub fn new(db: Arc<Db>) -> Arc<Self> {
        let session = db
            .get_setting("lastfm")
            .and_then(|v| serde_json::from_str(&v).ok());
        Arc::new(Lastfm {
            db,
            session: Mutex::new(session),
            pending_token: Mutex::new(None),
            listening: Mutex::new(None),
        })
    }

    pub fn info(&self) -> LastfmInfo {
        LastfmInfo {
            available: keys().is_ok(),
            user: self.session.lock().as_ref().map(|s| s.name.clone()),
        }
    }

    /// Step 1: returns the address where the listener allows Yorify to scrobble.
    pub async fn begin_auth(&self) -> Result<String, String> {
        let (key, _) = keys()?;
        let mut p = BTreeMap::new();
        p.insert("method", "auth.getToken".to_string());
        let v = call(p).await?;
        let token = v["token"]
            .as_str()
            .ok_or("Last.fm didn't answer")?
            .to_string();
        *self.pending_token.lock() = Some(token.clone());
        Ok(format!(
            "https://www.last.fm/api/auth/?api_key={key}&token={token}"
        ))
    }

    /// Step 2: after the listener allowed it in the browser.
    pub async fn complete_auth(&self) -> Result<String, String> {
        let token = self
            .pending_token
            .lock()
            .clone()
            .ok_or("Start connecting first")?;
        let mut p = BTreeMap::new();
        p.insert("method", "auth.getSession".to_string());
        p.insert("token", token);
        let v = call(p).await?;
        let s = &v["session"];
        let session = Session {
            name: s["name"]
                .as_str()
                .ok_or("Last.fm didn't confirm yet")?
                .to_string(),
            key: s["key"]
                .as_str()
                .ok_or("Last.fm didn't confirm yet")?
                .to_string(),
        };
        let _ = self.db.set_setting(
            "lastfm",
            &serde_json::to_string(&session).unwrap_or_default(),
        );
        let name = session.name.clone();
        *self.session.lock() = Some(session);
        *self.pending_token.lock() = None;
        Ok(name)
    }

    pub fn logout(&self) {
        *self.session.lock() = None;
        let _ = self.db.set_setting("lastfm", "");
    }

    fn track_params(&self, id: i64) -> Option<BTreeMap<&'static str, String>> {
        let t = self.db.tracks_by_ids(&[id]).ok()?.into_iter().next()?;
        let mut p = BTreeMap::new();
        p.insert("artist", t.artist);
        p.insert("track", t.title);
        if !t.album.is_empty() {
            p.insert("album", t.album);
        }
        if t.duration_ms > 0 {
            p.insert("duration", (t.duration_ms / 1000).to_string());
        }
        Some(p)
    }

    /// Called with every player update.
    pub fn on_state(self: &Arc<Self>, s: &PlayerState) {
        let Some(sk) = self.session.lock().as_ref().map(|x| x.key.clone()) else {
            return;
        };
        let Some(id) = s.track_id else { return };
        let mut l = self.listening.lock();
        // A new song, or the same song started again (repeat one).
        let restarted = l
            .as_ref()
            .map(|x| x.track_id != id || (s.position_ms + 5000 < x.last_pos))
            .unwrap_or(true);
        if restarted && s.playing {
            *l = Some(Listening {
                track_id: id,
                started_at: now_secs() - (s.position_ms / 1000) as i64,
                last_pos: s.position_ms,
                scrobbled: false,
            });
            if let Some(mut p) = self.track_params(id) {
                p.insert("method", "track.updateNowPlaying".into());
                p.insert("sk", sk.clone());
                tauri::async_runtime::spawn(async move {
                    if let Err(e) = call(p).await {
                        log::warn!("Last.fm now playing: {e}");
                    }
                });
            }
            return;
        }
        let Some(cur) = l.as_mut() else { return };
        cur.last_pos = s.position_ms;
        let due = s.duration_ms > 30_000 && s.position_ms >= (s.duration_ms / 2).min(240_000);
        if !cur.scrobbled && due {
            cur.scrobbled = true;
            if let Some(mut p) = self.track_params(id) {
                p.insert("method", "track.scrobble".into());
                p.insert("timestamp", cur.started_at.to_string());
                p.insert("sk", sk);
                tauri::async_runtime::spawn(async move {
                    if let Err(e) = call(p).await {
                        log::warn!("Last.fm scrobble: {e}");
                    }
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_is_md5_of_sorted_pairs_plus_secret() {
        let mut p = BTreeMap::new();
        p.insert("method", "auth.getSession".to_string());
        p.insert("api_key", "k".to_string());
        p.insert("token", "t".to_string());
        p.insert("format", "json".to_string());
        // "api_keykmethodauth.getSessiontokent" + "secret"
        let want = format!(
            "{:x}",
            Md5::digest(b"api_keykmethodauth.getSessiontokentsecret")
        );
        assert_eq!(sign(&p, "secret"), want);
    }
}
