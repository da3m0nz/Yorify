//! Plugins: other YoRHa Software apps that can run inside Yorify, so people
//! who don't want a second app still get them. The first one is YoRHa FM.
//!
//! A plugin is a web build of the app, published with each of its releases as
//! `<App>-Plugin.zip` plus a signature (`.zip.sig`, made with the app's updater
//! key). Yorify downloads both from the app's latest GitHub release, checks the
//! signature against the public key below, and unpacks the zip into
//! `<app data>/plugins/<id>`. The interface shows it in a frame served from
//! `plugin://localhost/<id>/…` (`http://plugin.localhost/<id>/…` on Windows), a
//! separate origin with no access to Yorify's own commands. It talks to Yorify
//! only through window messages (see `src/lib/plugins.svelte.ts`).

use base64::Engine;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read;
use std::net::IpAddr;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

struct Known {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    repo: &'static str,
    asset: &'static str,
    /// The app's updater public key (from its `tauri.conf.json`).
    pubkey: &'static str,
}

const KNOWN: &[Known] = &[Known {
    id: "yorha-fm",
    name: "YoRHa FM",
    description: "Radio for coding and deep work: hand-picked stations, live video, stations from around the world, podcasts, ambient sounds and a focus timer.",
    repo: "da3m0nz/YoRHa-FM",
    asset: "YoRHa-FM-Plugin.zip",
    pubkey: "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDkxMUMzMkUyMTE0Q0JFREEKUldUYXZrd1I0aklja2JReUZ5d1A0UVdUSmliZGRvRDBnWUtKSVQwZThFVno0Y3lsdElrNUUvVVIK",
}];

/// Largest download and largest unpacked plugin.
const MAX_ZIP: u64 = 64 << 20;
const MAX_UNPACKED: u64 = 160 << 20;
/// Largest answer to a plugin's fetch request.
const MAX_FETCH: usize = 32 << 20;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub min_host: String,
    pub entry: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct PluginInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    /// The installed version, if any.
    pub installed: Option<String>,
    pub entry: Option<String>,
    /// Size on disk, in bytes.
    pub size: u64,
}

#[derive(Serialize, Clone, Debug)]
pub struct Latest {
    pub version: String,
    pub size: u64,
    /// The release page.
    pub url: String,
}

fn known(id: &str) -> Result<&'static Known, String> {
    KNOWN.iter().find(|k| k.id == id).ok_or_else(|| format!("unknown plugin: {id}"))
}

pub fn dir(root: &Path) -> PathBuf {
    root.join("plugins")
}

fn read_manifest(dir: &Path) -> Option<Manifest> {
    let text = std::fs::read_to_string(dir.join("plugin.json")).ok()?;
    serde_json::from_str(&text).ok()
}

fn dir_size(p: &Path) -> u64 {
    walk(p).iter().filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum()
}

fn walk(p: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![p.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let path = e.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                out.push(path);
            }
        }
    }
    out
}

pub fn list(root: &Path) -> Vec<PluginInfo> {
    KNOWN
        .iter()
        .map(|k| {
            let d = dir(root).join(k.id);
            let m = read_manifest(&d);
            PluginInfo {
                id: k.id.into(),
                name: k.name.into(),
                description: k.description.into(),
                installed: m.as_ref().map(|m| m.version.clone()),
                entry: m.map(|m| m.entry),
                size: if d.is_dir() { dir_size(&d) } else { 0 },
            }
        })
        .collect()
}

/// "1.10.2" → [1, 10, 2], for comparing versions.
fn version_parts(v: &str) -> Vec<u64> {
    v.trim_start_matches('v')
        .split(['.', '-', '+'])
        .take(3)
        .map(|p| p.parse().unwrap_or(0))
        .collect()
}

pub fn newer(a: &str, b: &str) -> bool {
    version_parts(a) > version_parts(b)
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    browser_download_url: String,
}

async fn release(k: &Known) -> Result<(String, Asset, String), String> {
    let client = crate::online::client()?;
    let r: Release = client
        .get(format!("https://api.github.com/repos/{}/releases/latest", k.repo))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let sig_name = format!("{}.sig", k.asset);
    let sig = r
        .assets
        .iter()
        .find(|a| a.name == sig_name)
        .map(|a| a.browser_download_url.clone());
    let zip = r.assets.into_iter().find(|a| a.name == k.asset);
    match (zip, sig) {
        (Some(zip), Some(sig)) => Ok((r.tag_name.trim_start_matches('v').to_string(), zip, sig)),
        _ => Err(format!("The latest {} release has no plugin yet.", k.name)),
    }
}

/// The newest version on GitHub.
pub async fn latest(id: &str) -> Result<Latest, String> {
    let k = known(id)?;
    let (version, zip, _) = release(k).await?;
    Ok(Latest {
        version,
        size: zip.size,
        url: format!("https://github.com/{}/releases/latest", k.repo),
    })
}

async fn download(url: &str, max: u64) -> Result<Vec<u8>, String> {
    let client = crate::online::client()?;
    let mut resp = client
        .get(url)
        .timeout(Duration::from_secs(300))
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
        out.extend_from_slice(&chunk);
        if out.len() as u64 > max {
            return Err("The download is too large.".into());
        }
    }
    Ok(out)
}

/// Checks a Tauri updater signature (`tauri signer sign`): both the key and the
/// `.sig` file are base64 of minisign's text format.
pub fn verify(pubkey_b64: &str, sig_b64: &str, data: &[u8]) -> Result<(), String> {
    let b64 = base64::engine::general_purpose::STANDARD;
    let key = String::from_utf8(b64.decode(pubkey_b64.trim()).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let sig = String::from_utf8(b64.decode(sig_b64.trim()).map_err(|_| "The signature is damaged.")?)
        .map_err(|_| "The signature is damaged.")?;
    let key = minisign_verify::PublicKey::decode(&key).map_err(|e| e.to_string())?;
    let sig = minisign_verify::Signature::decode(&sig).map_err(|_| "The signature is damaged.")?;
    key.verify(data, &sig, true)
        .map_err(|_| "The plugin's signature doesn't match. It was not installed.".to_string())
}

/// Unpacks a verified zip into `dest` and returns its manifest.
fn unpack(bytes: &[u8], dest: &Path, id: &str, host_version: &str) -> Result<Manifest, String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(dest);
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let mut total = 0u64;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| e.to_string())?;
        // enclosed_name refuses absolute paths and "..", so nothing lands outside `dest`.
        let Some(rel) = f.enclosed_name() else {
            return Err("The plugin has an unsafe file name.".into());
        };
        let out = dest.join(rel);
        if f.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut buf = Vec::new();
        f.by_ref()
            .take(MAX_UNPACKED - total + 1)
            .read_to_end(&mut buf)
            .map_err(|e| e.to_string())?;
        total += buf.len() as u64;
        if total > MAX_UNPACKED {
            return Err("The plugin is too large.".into());
        }
        std::fs::write(&out, buf).map_err(|e| e.to_string())?;
    }
    let m = read_manifest(dest).ok_or("The plugin has no plugin.json.")?;
    if m.id != id {
        return Err(format!("This is the {} plugin, not {id}.", m.id));
    }
    if newer(&m.min_host, host_version) {
        return Err(format!(
            "This version of {} needs Yorify {} or newer. Update Yorify first.",
            m.name, m.min_host
        ));
    }
    if !dest.join(&m.entry).is_file() || resolve(dest, &m.entry).is_none() {
        return Err("The plugin is missing its start page.".into());
    }
    Ok(m)
}

/// Downloads, checks and installs (or updates) a plugin.
pub async fn install(root: &Path, id: &str, host_version: &str) -> Result<Manifest, String> {
    let k = known(id)?;
    let (_, zip, sig_url) = release(k).await?;
    if zip.size > MAX_ZIP {
        return Err("The plugin is too large.".into());
    }
    let sig = download(&sig_url, 16 << 10).await?;
    let bytes = download(&zip.browser_download_url, MAX_ZIP).await?;
    install_bytes(root, k.id, k.pubkey, &bytes, &String::from_utf8_lossy(&sig), host_version)
}

fn install_bytes(
    root: &Path,
    id: &str,
    pubkey: &str,
    bytes: &[u8],
    sig: &str,
    host_version: &str,
) -> Result<Manifest, String> {
    verify(pubkey, sig, bytes)?;
    let base = dir(root);
    std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    let fresh = base.join(format!(".{id}.new"));
    let m = match unpack(bytes, &fresh, id, host_version) {
        Ok(m) => m,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&fresh);
            return Err(e);
        }
    };
    // Swap the new copy in; the old one is only removed once the new one is in place.
    let target = base.join(id);
    let old = base.join(format!(".{id}.old"));
    let _ = std::fs::remove_dir_all(&old);
    if target.exists() {
        std::fs::rename(&target, &old).map_err(|e| e.to_string())?;
    }
    if let Err(e) = std::fs::rename(&fresh, &target) {
        let _ = std::fs::rename(&old, &target);
        return Err(e.to_string());
    }
    let _ = std::fs::remove_dir_all(&old);
    Ok(m)
}

pub fn remove(root: &Path, id: &str) -> Result<(), String> {
    let k = known(id)?;
    let d = dir(root).join(k.id);
    if d.exists() {
        std::fs::remove_dir_all(&d).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// The file for a `plugin://localhost/<id>/<path>` request, if it's inside an installed plugin.
pub fn resolve(plugin_dir: &Path, rel: &str) -> Option<PathBuf> {
    let mut out = plugin_dir.to_path_buf();
    for part in Path::new(rel).components() {
        match part {
            Component::Normal(p) => out.push(p),
            Component::CurDir => {}
            _ => return None,
        }
    }
    out.is_file().then_some(out)
}

pub fn serve(root: &Path, uri_path: &str) -> Option<(Vec<u8>, &'static str)> {
    let path = percent_decode(uri_path.trim_start_matches('/'));
    let (id, rel) = path.split_once('/').unwrap_or((&path, ""));
    let k = known(id).ok()?;
    let d = dir(root).join(k.id);
    let rel = if rel.is_empty() { "index.html" } else { rel };
    let file = resolve(&d, rel)?;
    let bytes = std::fs::read(&file).ok()?;
    Some((bytes, mime(&file)))
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 3 <= b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn mime(p: &Path) -> &'static str {
    match p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "wav" => "audio/wav",
        "wasm" => "application/wasm",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// The plugin's page rules: its own files, plus what a radio player needs from
/// the internet (streams, artwork, station lists, YouTube's player).
pub const PLUGIN_CSP: &str = "default-src 'self'; script-src 'self' 'unsafe-inline' https://www.youtube.com https://s.ytimg.com; style-src 'self' 'unsafe-inline'; img-src * data: blob:; media-src * data: blob:; connect-src *; font-src 'self' data:; frame-src https://www.youtube.com https://www.youtube-nocookie.com; worker-src 'self' blob:; object-src 'none'; base-uri 'self'";

/// A request may not reach this computer or the local network.
fn private_host(host: &str) -> bool {
    let h = host.trim_start_matches('[').trim_end_matches(']').to_ascii_lowercase();
    if h == "localhost" || h.ends_with(".localhost") || h.ends_with(".local") || h.is_empty() {
        return true;
    }
    match h.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => {
            ip.is_loopback() || ip.is_private() || ip.is_link_local() || ip.is_unspecified() || ip.is_broadcast()
        }
        Ok(IpAddr::V6(ip)) => {
            ip.is_loopback() || ip.is_unspecified() || (ip.segments()[0] & 0xfe00) == 0xfc00 || (ip.segments()[0] & 0xffc0) == 0xfe80
        }
        Err(_) => false,
    }
}

fn check_url(url: &str) -> Result<reqwest::Url, String> {
    let u = reqwest::Url::parse(url).map_err(|_| "bad address")?;
    if !matches!(u.scheme(), "http" | "https") {
        return Err("only web addresses".into());
    }
    if private_host(u.host_str().unwrap_or("")) {
        return Err("local addresses are not allowed".into());
    }
    Ok(u)
}

#[derive(Serialize)]
pub struct Fetched {
    pub status: u16,
    pub headers: HashMap<String, String>,
    /// The body, base64.
    pub body: String,
}

/// A GET request for a plugin, for servers that don't allow requests from a web page.
pub async fn fetch(url: &str, headers: HashMap<String, String>) -> Result<Fetched, String> {
    let u = check_url(url)?;
    let client = crate::online::client()?;
    let mut req = client.get(u).timeout(Duration::from_secs(45));
    for (k, v) in headers {
        let k = k.to_ascii_lowercase();
        if matches!(k.as_str(), "accept" | "accept-language" | "range" | "if-none-match" | "if-modified-since") {
            req = req.header(k, v);
        }
    }
    let mut resp = req.send().await.map_err(|e| e.to_string())?;
    let status = resp.status().as_u16();
    let mut out_headers = HashMap::new();
    for k in ["content-type", "last-modified", "etag", "content-language"] {
        if let Some(v) = resp.headers().get(k).and_then(|v| v.to_str().ok()) {
            out_headers.insert(k.to_string(), v.to_string());
        }
    }
    let mut body = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
        body.extend_from_slice(&chunk);
        if body.len() > MAX_FETCH {
            return Err("too large".into());
        }
    }
    Ok(Fetched {
        status,
        headers: out_headers,
        body: base64::engine::general_purpose::STANDARD.encode(body),
    })
}

/// The song title inside a SHOUTcast or Icecast stream ("ICY" metadata).
pub async fn icy_title(url: &str) -> Result<Option<String>, String> {
    const MAX_METAINT: usize = 256 * 1024;
    let u = check_url(url)?;
    let client = crate::online::client()?;
    let mut resp = client
        .get(u)
        .timeout(Duration::from_secs(12))
        .header("Icy-MetaData", "1")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let metaint = match resp
        .headers()
        .get("icy-metaint")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<usize>().ok())
    {
        Some(n) if n > 0 && n <= MAX_METAINT => n,
        _ => return Ok(None),
    };
    let mut buf: Vec<u8> = Vec::with_capacity(metaint + 4096);
    while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
        buf.extend_from_slice(&chunk);
        if buf.len() > metaint {
            let len = buf[metaint] as usize * 16;
            if len == 0 {
                return Ok(None);
            }
            let end = metaint + 1 + len;
            if buf.len() >= end {
                return Ok(stream_title(&buf[metaint + 1..end]));
            }
        }
    }
    Ok(None)
}

fn stream_title(block: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(block);
    let text = text.trim_end_matches('\0');
    let start = text.find("StreamTitle='")? + "StreamTitle='".len();
    let rest = &text[start..];
    let end = rest.find("';").unwrap_or(rest.len());
    let title = rest[..end].trim().to_string();
    (!title.is_empty()).then_some(title)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_keys_are_valid() {
        let b64 = base64::engine::general_purpose::STANDARD;
        for k in KNOWN {
            let text = String::from_utf8(b64.decode(k.pubkey).unwrap()).unwrap();
            assert!(minisign_verify::PublicKey::decode(&text).is_ok(), "{}", k.id);
        }
    }

    #[test]
    fn compares_versions() {
        assert!(newer("1.10.0", "1.9.0"));
        assert!(!newer("1.9.0", "1.10.0"));
        assert!(!newer("1.10.0", "1.10.0"));
        assert!(newer("v2.0.0", "1.99.9"));
    }

    #[test]
    fn keeps_requests_inside_the_plugin() {
        let d = std::env::temp_dir().join(format!("yorify-plugin-{}", std::process::id()));
        std::fs::create_dir_all(d.join("plugins/yorha-fm/assets")).unwrap();
        std::fs::write(d.join("plugins/yorha-fm/index.html"), "<p>hi</p>").unwrap();
        std::fs::write(d.join("plugins/yorha-fm/assets/a.js"), "1").unwrap();
        std::fs::write(d.join("secret.txt"), "no").unwrap();
        assert_eq!(serve(&d, "/yorha-fm/").unwrap().1, "text/html; charset=utf-8");
        assert_eq!(serve(&d, "/yorha-fm/assets/a.js").unwrap().0, b"1");
        assert!(serve(&d, "/yorha-fm/../../secret.txt").is_none());
        assert!(serve(&d, "/yorha-fm/%2e%2e/%2e%2e/secret.txt").is_none());
        assert!(serve(&d, "/other/index.html").is_none());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn refuses_local_addresses() {
        assert!(check_url("http://127.0.0.1:8080/").is_err());
        assert!(check_url("http://localhost/").is_err());
        assert!(check_url("http://192.168.1.4/feed").is_err());
        assert!(check_url("http://[::1]/").is_err());
        assert!(check_url("file:///etc/passwd").is_err());
        assert!(check_url("https://example.com/feed.xml").is_ok());
    }

    #[test]
    fn reads_stream_titles() {
        assert_eq!(
            stream_title(b"StreamTitle='Artist - Song';StreamUrl='';\0\0").as_deref(),
            Some("Artist - Song")
        );
    }

    #[test]
    fn installs_only_signed_plugins() {
        // A key pair made for this test only (`tauri signer generate`), and a small plugin signed with it.
        let pubkey = include_str!("../tests/fixtures/plugin/key.pub");
        let sig = include_str!("../tests/fixtures/plugin/plugin.zip.sig");
        let zip = include_bytes!("../tests/fixtures/plugin/plugin.zip").to_vec();
        let d = std::env::temp_dir().join(format!("yorify-plugin-install-{}", std::process::id()));
        let m = install_bytes(&d, "yorha-fm", pubkey, &zip, sig, "1.10.0").unwrap();
        assert_eq!(m.id, "yorha-fm");
        assert!(d.join("plugins/yorha-fm/index.html").is_file());
        assert_eq!(list(&d)[0].installed.as_deref(), Some(m.version.as_str()));
        // Too old a host.
        assert!(install_bytes(&d, "yorha-fm", pubkey, &zip, sig, "1.9.0").is_err());
        // One changed byte, or another key.
        let mut bad = zip.clone();
        let n = bad.len() / 2;
        bad[n] ^= 1;
        assert!(install_bytes(&d, "yorha-fm", pubkey, &bad, sig, "1.10.0").is_err());
        assert!(install_bytes(&d, "yorha-fm", KNOWN[0].pubkey, &zip, sig, "1.10.0").is_err());
        // The installed copy is still there after a failed update.
        assert!(d.join("plugins/yorha-fm/index.html").is_file());
        remove(&d, "yorha-fm").unwrap();
        assert!(list(&d)[0].installed.is_none());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
