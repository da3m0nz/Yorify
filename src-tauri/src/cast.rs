//! Playing on other devices: Chromecast and other Google Cast speakers and TVs.
//!
//! Devices announce themselves over mDNS (`_googlecast._tcp`). Playing uses the
//! Cast v2 protocol: a TLS connection to the device, length-prefixed protobuf
//! messages carrying JSON, the Default Media Receiver app, and a LOAD with the
//! address of the song. Yorify serves the song over HTTP on the local network
//! (with Range support, so the device can seek); formats a Cast device can't
//! play (APE, DSD, WavPack, CUE ranges, songs inside archives…) are decoded
//! to a WAV file first.
//!
//! The player keeps its queue: while casting, it sends each song here instead
//! of playing it (see `RemoteCtl` in player.rs).

use crate::db::Db;
use crate::player::{RemoteCmd, RemoteCtl, RemoteStatus};
use parking_lot::Mutex;
use rodio::Source;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

const DEFAULT_RECEIVER: &str = "CC1AD845";
const NS_CONNECTION: &str = "urn:x-cast:com.google.cast.tp.connection";
const NS_HEARTBEAT: &str = "urn:x-cast:com.google.cast.tp.heartbeat";
const NS_RECEIVER: &str = "urn:x-cast:com.google.cast.receiver";
const NS_MEDIA: &str = "urn:x-cast:com.google.cast.media";

#[derive(Clone, Serialize, serde::Deserialize, Debug, PartialEq)]
pub struct CastDevice {
    pub name: String,
    pub host: String,
    pub port: u16,
    /// "Chromecast Audio", "Google Nest Mini"…
    pub model: String,
}

// ---------------------------------------------------------------- protobuf

// The CastMessage protobuf, by hand (six simple fields).
fn varint(mut v: u64, out: &mut Vec<u8>) {
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

fn field_str(tag: u8, s: &str, out: &mut Vec<u8>) {
    out.push(tag);
    varint(s.len() as u64, out);
    out.extend_from_slice(s.as_bytes());
}

/// A CastMessage (string payload) with its 4-byte length prefix.
pub fn encode(source: &str, dest: &str, namespace: &str, payload: &str) -> Vec<u8> {
    let mut m = Vec::with_capacity(payload.len() + 128);
    m.extend_from_slice(&[0x08, 0x00]); // protocol_version = CASTV2_1_0
    field_str(0x12, source, &mut m);
    field_str(0x1a, dest, &mut m);
    field_str(0x22, namespace, &mut m);
    m.extend_from_slice(&[0x28, 0x00]); // payload_type = STRING
    field_str(0x32, payload, &mut m);
    let mut out = (m.len() as u32).to_be_bytes().to_vec();
    out.extend_from_slice(&m);
    out
}

/// A CastMessage body as (namespace, payload).
pub fn decode(buf: &[u8]) -> Option<(String, String)> {
    let mut i = 0;
    let (mut ns, mut payload) = (String::new(), String::new());
    let read_varint = |i: &mut usize| -> Option<u64> {
        let mut v = 0u64;
        let mut shift = 0;
        loop {
            let b = *buf.get(*i)?;
            *i += 1;
            v |= ((b & 0x7f) as u64) << shift;
            if b & 0x80 == 0 {
                return Some(v);
            }
            shift += 7;
            if shift > 63 {
                return None;
            }
        }
    };
    while i < buf.len() {
        let key = read_varint(&mut i)?;
        let (field, wire) = (key >> 3, key & 7);
        match wire {
            0 => {
                read_varint(&mut i)?;
            }
            2 => {
                let len = read_varint(&mut i)? as usize;
                let bytes = buf.get(i..i + len)?;
                i += len;
                match field {
                    4 => ns = String::from_utf8_lossy(bytes).into_owned(),
                    6 => payload = String::from_utf8_lossy(bytes).into_owned(),
                    _ => {}
                }
            }
            _ => return None,
        }
    }
    Some((ns, payload))
}

// ---------------------------------------------------------------- TLS

// Cast devices use self-signed certificates, so the certificate isn't checked
// (the connection only ever goes to a device on the local network).
mod tls {
    use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
    use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
    use rustls::{DigitallySignedStruct, SignatureScheme};
    use std::sync::Arc;

    #[derive(Debug)]
    struct AnyCert(Arc<rustls::crypto::CryptoProvider>);
    impl ServerCertVerifier for AnyCert {
        fn verify_server_cert(
            &self,
            _: &CertificateDer<'_>,
            _: &[CertificateDer<'_>],
            _: &ServerName<'_>,
            _: &[u8],
            _: UnixTime,
        ) -> Result<ServerCertVerified, rustls::Error> {
            Ok(ServerCertVerified::assertion())
        }
        fn verify_tls12_signature(
            &self,
            m: &[u8],
            c: &CertificateDer<'_>,
            d: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
            rustls::crypto::verify_tls12_signature(m, c, d, &self.0.signature_verification_algorithms)
        }
        fn verify_tls13_signature(
            &self,
            m: &[u8],
            c: &CertificateDer<'_>,
            d: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
            rustls::crypto::verify_tls13_signature(m, c, d, &self.0.signature_verification_algorithms)
        }
        fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
            self.0.signature_verification_algorithms.supported_schemes()
        }
    }

    pub fn config() -> Arc<rustls::ClientConfig> {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let cfg = rustls::ClientConfig::builder_with_provider(provider.clone())
            .with_safe_default_protocol_versions()
            .expect("tls versions")
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(AnyCert(provider)))
            .with_no_client_auth();
        Arc::new(cfg)
    }
}

// ---------------------------------------------------------------- discovery

/// Cast devices on the local network (listens for a few seconds).
pub fn discover(wait: Duration) -> Vec<CastDevice> {
    let Ok(daemon) = mdns_sd::ServiceDaemon::new() else { return Vec::new() };
    let Ok(rx) = daemon.browse("_googlecast._tcp.local.") else { return Vec::new() };
    let mut found: Vec<CastDevice> = Vec::new();
    let until = Instant::now() + wait;
    while let Some(left) = until.checked_duration_since(Instant::now()) {
        match rx.recv_timeout(left) {
            Ok(mdns_sd::ServiceEvent::ServiceResolved(info)) => {
                let name = info
                    .get_property_val_str("fn")
                    .map(str::to_string)
                    .unwrap_or_else(|| info.get_hostname().trim_end_matches('.').to_string());
                let model = info.get_property_val_str("md").unwrap_or("").to_string();
                let Some(addr) = info.get_addresses_v4().into_iter().next() else { continue };
                let host = addr.to_string();
                if !found.iter().any(|d| d.host == host && d.port == info.get_port()) {
                    found.push(CastDevice { name, host, port: info.get_port(), model });
                }
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    let _ = daemon.shutdown();
    found.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    found
}

// ---------------------------------------------------------------- media server

/// Files the devices may fetch, by token (a random path, so nothing else on
/// the computer can be read through the server).
struct Served {
    path: PathBuf,
    mime: &'static str,
}

struct Server {
    port: u16,
    files: Mutex<HashMap<String, Served>>,
}

static SERVER: OnceLock<Option<Arc<Server>>> = OnceLock::new();

fn server() -> Option<Arc<Server>> {
    SERVER
        .get_or_init(|| {
            let listener = TcpListener::bind(("0.0.0.0", 0)).ok()?;
            let port = listener.local_addr().ok()?.port();
            let srv = Arc::new(Server { port, files: Mutex::new(HashMap::new()) });
            let s2 = srv.clone();
            std::thread::Builder::new()
                .name("cast-http".into())
                .spawn(move || {
                    for conn in listener.incoming().flatten() {
                        let s3 = s2.clone();
                        std::thread::spawn(move || {
                            if let Err(e) = serve(&s3, conn) {
                                log::debug!("cast http: {e}");
                            }
                        });
                    }
                })
                .ok()?;
            Some(srv)
        })
        .clone()
}

/// Parses "bytes=START-END" (END optional, or "-N" for the last N bytes).
fn parse_range(v: &str, len: u64) -> Option<(u64, u64)> {
    let r = v.trim().strip_prefix("bytes=")?.split(',').next()?.trim();
    let (a, b) = r.split_once('-')?;
    if a.is_empty() {
        let n: u64 = b.parse().ok()?;
        return (n > 0 && len > 0).then(|| (len.saturating_sub(n), len - 1));
    }
    let start: u64 = a.parse().ok()?;
    let end = if b.is_empty() { len.checked_sub(1)? } else { b.parse::<u64>().ok()?.min(len.checked_sub(1)?) };
    (start <= end).then_some((start, end))
}

fn serve(srv: &Server, mut conn: TcpStream) -> std::io::Result<()> {
    conn.set_read_timeout(Some(Duration::from_secs(20)))?;
    let mut reader = BufReader::new(conn.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("").to_string();
    let mut range = None;
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h)? == 0 || h.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            if k.trim().eq_ignore_ascii_case("range") {
                range = Some(v.trim().to_string());
            }
        }
    }
    let token = target.trim_start_matches("/media/").split(['?', '.']).next().unwrap_or("").to_string();
    let found = srv.files.lock().get(&token).map(|f| (f.path.clone(), f.mime));
    let cors = "Access-Control-Allow-Origin: *\r\n";
    let Some((path, mime)) = found.filter(|_| method == "GET" || method == "HEAD") else {
        conn.write_all(format!("HTTP/1.1 404 Not Found\r\n{cors}Content-Length: 0\r\nConnection: close\r\n\r\n").as_bytes())?;
        return Ok(());
    };
    let mut file = std::fs::File::open(&path)?;
    let len = file.metadata()?.len();
    let (status, start, end) = match range.as_deref().and_then(|r| parse_range(r, len)) {
        Some((a, b)) => ("206 Partial Content", a, b),
        None if range.is_some() && len > 0 => {
            conn.write_all(
                format!("HTTP/1.1 416 Range Not Satisfiable\r\n{cors}Content-Range: bytes */{len}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .as_bytes(),
            )?;
            return Ok(());
        }
        None => ("200 OK", 0, len.saturating_sub(1)),
    };
    let count = if len == 0 { 0 } else { end - start + 1 };
    let mut head = format!(
        "HTTP/1.1 {status}\r\n{cors}Content-Type: {mime}\r\nAccept-Ranges: bytes\r\nContent-Length: {count}\r\nConnection: close\r\n"
    );
    if status.starts_with("206") {
        head += &format!("Content-Range: bytes {start}-{end}/{len}\r\n");
    }
    head += "\r\n";
    conn.write_all(head.as_bytes())?;
    if method == "HEAD" {
        return Ok(());
    }
    file.seek(SeekFrom::Start(start))?;
    std::io::copy(&mut file.take(count), &mut conn)?;
    Ok(())
}

/// This computer's address on the network that leads to `device`.
fn local_ip_towards(device: &str) -> Option<IpAddr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect((device, 9)).ok()?;
    Some(s.local_addr().ok()?.ip())
}

fn token() -> String {
    (0..24).map(|_| fastrand::alphanumeric()).collect()
}

/// The type a Cast device needs for a file it can play as it is, if it can.
fn direct_mime(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "mp3" => "audio/mpeg",
        "flac" => "audio/flac",
        "m4a" | "mp4" | "aac" => "audio/mp4",
        "ogg" | "oga" => "audio/ogg",
        "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "webm" => "audio/webm",
        _ => return None,
    })
}

/// Cast devices play up to 96 kHz.
const MAX_RATE: u32 = 96_000;

/// Decodes a song to a 16-bit WAV file that any Cast device plays.
fn transcode(src: &crate::db::TrackSource, out: &Path) -> Result<(), String> {
    let dec = std::panic::catch_unwind(|| src.open()).unwrap_or_else(|_| Err("decoder crashed".into()))?;
    let channels = dec.channels().clamp(1, 8) as usize;
    let rate = dec.sample_rate();
    // DSD and other very high rates: average groups of samples down to ≤ 96 kHz.
    let factor = (1..=16).find(|f| rate / f <= MAX_RATE && rate % f == 0).unwrap_or(1);
    let out_rate = rate / factor;
    // Keep stereo at most; more channels are folded into two.
    let out_ch = channels.min(2);
    let mut w = std::io::BufWriter::new(std::fs::File::create(out).map_err(|e| e.to_string())?);
    let header = |data: u32| -> Vec<u8> {
        let mut h = Vec::with_capacity(44);
        h.extend_from_slice(b"RIFF");
        h.extend_from_slice(&(36 + data).to_le_bytes());
        h.extend_from_slice(b"WAVEfmt ");
        h.extend_from_slice(&16u32.to_le_bytes());
        h.extend_from_slice(&1u16.to_le_bytes());
        h.extend_from_slice(&(out_ch as u16).to_le_bytes());
        h.extend_from_slice(&out_rate.to_le_bytes());
        h.extend_from_slice(&(out_rate * out_ch as u32 * 2).to_le_bytes());
        h.extend_from_slice(&((out_ch * 2) as u16).to_le_bytes());
        h.extend_from_slice(&16u16.to_le_bytes());
        h.extend_from_slice(b"data");
        h.extend_from_slice(&data.to_le_bytes());
        h
    };
    w.write_all(&header(0)).map_err(|e| e.to_string())?;
    let mut frame = vec![0f32; channels];
    let mut acc = vec![0f32; out_ch];
    let mut n = 0usize;
    let mut i = 0usize;
    let mut bytes: u64 = 0;
    for s in dec {
        frame[i] = s;
        i += 1;
        if i < channels {
            continue;
        }
        i = 0;
        if out_ch == channels {
            for c in 0..out_ch {
                acc[c] += frame[c];
            }
        } else {
            // Fold extra channels into left and right.
            for (c, v) in frame.iter().enumerate() {
                acc[c % 2] += v / (channels as f32 / 2.0);
            }
        }
        n += 1;
        if n == factor as usize {
            for a in acc.iter_mut() {
                let v = (*a / n as f32).clamp(-1.0, 1.0);
                w.write_all(&((v * 32767.0).round() as i16).to_le_bytes()).map_err(|e| e.to_string())?;
                *a = 0.0;
            }
            bytes += out_ch as u64 * 2;
            n = 0;
        }
        if bytes > u32::MAX as u64 - 64 {
            break;
        }
    }
    w.flush().map_err(|e| e.to_string())?;
    let mut f = w.into_inner().map_err(|e| e.to_string())?;
    f.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    f.write_all(&header(bytes as u32)).map_err(|e| e.to_string())?;
    Ok(())
}

/// Makes a song available to the device; returns its address and type.
fn publish_song(db: &Db, id: i64, device: &str, cache: &Path) -> Result<(String, &'static str), String> {
    let srv = server().ok_or("Couldn't start the local server for casting.")?;
    let ip = local_ip_towards(device).ok_or("This computer isn't on the device's network.")?;
    let src = db.track_source(id).map_err(|e| e.to_string())?.ok_or("The song is gone.")?;
    let file = PathBuf::from(&src.file);
    let direct = (src.range.is_none() && !src.hdcd && file.is_file())
        .then(|| direct_mime(&file))
        .flatten();
    let (path, mime) = match direct {
        Some(m) => (file, m),
        None => {
            std::fs::create_dir_all(cache).map_err(|e| e.to_string())?;
            // Only the song being cast is kept.
            if let Ok(rd) = std::fs::read_dir(cache) {
                for e in rd.flatten() {
                    let _ = std::fs::remove_file(e.path());
                }
            }
            let out = cache.join(format!("{id}.wav"));
            transcode(&src, &out)?;
            (out, "audio/wav")
        }
    };
    let tok = token();
    let ext = match mime {
        "audio/mpeg" => "mp3",
        "audio/flac" => "flac",
        "audio/mp4" => "m4a",
        "audio/ogg" => "ogg",
        "audio/webm" => "webm",
        _ => "wav",
    };
    {
        let mut files = srv.files.lock();
        // Keep the last few, so a device that is still reading the previous song can finish.
        if files.len() > 4 {
            files.clear();
        }
        files.insert(tok.clone(), Served { path, mime });
    }
    let host = match ip {
        IpAddr::V6(v6) => format!("[{v6}]"),
        v4 => v4.to_string(),
    };
    Ok((format!("http://{host}:{}/media/{tok}.{ext}", srv.port), mime))
}

// ---------------------------------------------------------------- session

type Tls = rustls::StreamOwned<rustls::ClientConnection, TcpStream>;

struct Session {
    tls: Tls,
    transport: String,
    session_id: String,
    media_session: Option<i64>,
    request: i64,
}

impl Session {
    fn send(&mut self, dest: &str, ns: &str, payload: Value) -> Result<(), String> {
        let m = encode("sender-0", dest, ns, &payload.to_string());
        self.tls.write_all(&m).and_then(|_| self.tls.flush()).map_err(|e| e.to_string())
    }
    fn media(&mut self, mut payload: Value) -> Result<(), String> {
        self.request += 1;
        payload["requestId"] = json!(self.request);
        if let Some(s) = self.media_session {
            payload["mediaSessionId"] = json!(s);
        }
        let t = self.transport.clone();
        self.send(&t, NS_MEDIA, payload)
    }
    /// One message, or None when nothing arrived before the read timeout.
    fn read(&mut self) -> Result<Option<(String, Value)>, String> {
        let mut len = [0u8; 4];
        match self.tls.read_exact(&mut len) {
            Ok(()) => {}
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => return Ok(None),
            Err(e) => return Err(e.to_string()),
        }
        let len = u32::from_be_bytes(len) as usize;
        if len > 1 << 20 {
            return Err("message too long".into());
        }
        let mut buf = vec![0u8; len];
        // The rest of a message arrives right after its length.
        self.tls.sock.set_read_timeout(Some(Duration::from_secs(5))).ok();
        let r = self.tls.read_exact(&mut buf);
        self.tls.sock.set_read_timeout(Some(Duration::from_millis(250))).ok();
        r.map_err(|e| e.to_string())?;
        let (ns, payload) = decode(&buf).ok_or("bad message")?;
        Ok(Some((ns, serde_json::from_str(&payload).unwrap_or(Value::Null))))
    }
}

fn connect(dev: &CastDevice) -> Result<Session, String> {
    let addr = format!("{}:{}", dev.host, dev.port)
        .parse::<std::net::SocketAddr>()
        .map_err(|e| e.to_string())?;
    let tcp = TcpStream::connect_timeout(&addr, Duration::from_secs(6)).map_err(|_| "The device didn't answer.".to_string())?;
    tcp.set_read_timeout(Some(Duration::from_secs(8))).ok();
    tcp.set_nodelay(true).ok();
    let name = rustls::pki_types::ServerName::try_from(dev.host.clone()).map_err(|e| e.to_string())?;
    let conn = rustls::ClientConnection::new(tls::config(), name).map_err(|e| e.to_string())?;
    let mut s = Session {
        tls: rustls::StreamOwned::new(conn, tcp),
        transport: String::new(),
        session_id: String::new(),
        media_session: None,
        request: 0,
    };
    s.send("receiver-0", NS_CONNECTION, json!({"type": "CONNECT"}))?;
    s.send("receiver-0", NS_RECEIVER, json!({"type": "LAUNCH", "appId": DEFAULT_RECEIVER, "requestId": 1}))?;
    let until = Instant::now() + Duration::from_secs(15);
    while Instant::now() < until {
        let Some((ns, v)) = s.read()? else { continue };
        if ns == NS_HEARTBEAT && v["type"] == "PING" {
            s.send("receiver-0", NS_HEARTBEAT, json!({"type": "PONG"}))?;
        }
        if ns == NS_RECEIVER && v["type"] == "RECEIVER_STATUS" {
            if let Some(app) = v["status"]["applications"]
                .as_array()
                .and_then(|a| a.iter().find(|a| a["appId"] == DEFAULT_RECEIVER))
            {
                s.transport = app["transportId"].as_str().unwrap_or_default().to_string();
                s.session_id = app["sessionId"].as_str().unwrap_or_default().to_string();
                if !s.transport.is_empty() {
                    let t = s.transport.clone();
                    s.send(&t, NS_CONNECTION, json!({"type": "CONNECT"}))?;
                    s.tls.sock.set_read_timeout(Some(Duration::from_millis(250))).ok();
                    return Ok(s);
                }
            }
        }
        if ns == NS_RECEIVER && v["type"] == "LAUNCH_ERROR" {
            return Err("The device couldn't open its player.".into());
        }
    }
    Err("The device didn't start its player.".into())
}

/// Song details shown on the device (a TV shows the artwork too, when the
/// device can reach it).
fn metadata(db: &Db, id: i64, device: &str, covers: &Path) -> Value {
    let Some(t) = db.tracks_by_ids(&[id]).ok().and_then(|v| v.into_iter().next()) else { return json!({}) };
    let mut m = json!({
        "metadataType": 3,
        "title": t.title,
        "artist": t.artist,
        "albumName": t.album,
    });
    let cover = crate::scanner::cover_path(covers, t.album_id);
    if t.has_cover && cover.is_file() {
        if let (Some(srv), Some(ip)) = (server(), local_ip_towards(device)) {
            let tok = token();
            srv.files.lock().insert(tok.clone(), Served { path: cover, mime: "image/jpeg" });
            m["images"] = json!([{ "url": format!("http://{ip}:{}/media/{tok}.jpg", srv.port) }]);
        }
    }
    m
}

/// Connects to a device and returns the control the player uses while casting.
pub fn start(dev: CastDevice, db: Arc<Db>, cache: PathBuf, covers: PathBuf, volume: f32) -> Result<RemoteCtl, String> {
    // The CD and SACD readers don't belong to a cast session; songs from them are decoded like any other.
    let mut s = connect(&dev)?;
    let (tx, rx) = std::sync::mpsc::channel();
    let status = Arc::new(Mutex::new(RemoteStatus::default()));
    let st = status.clone();
    let name = dev.name.clone();
    let _ = s.send("receiver-0", NS_RECEIVER, json!({"type": "SET_VOLUME", "volume": {"level": volume}, "requestId": 2}));
    std::thread::Builder::new()
        .name("cast".into())
        .spawn(move || {
            if let Err(e) = run(&mut s, &dev, &db, &cache, &covers, rx, &st) {
                log::warn!("cast: {e}");
                st.lock().error = Some(e);
            }
            st.lock().closed = true;
            // Leave the device as it was: close our player there.
            let sid = s.session_id.clone();
            let _ = s.send("receiver-0", NS_RECEIVER, json!({"type": "STOP", "sessionId": sid, "requestId": 99}));
            let _ = s.tls.sock.shutdown(std::net::Shutdown::Both);
            let _ = std::fs::remove_dir_all(&cache);
        })
        .map_err(|e| e.to_string())?;
    Ok(RemoteCtl { tx, status, name })
}

fn run(
    s: &mut Session,
    dev: &CastDevice,
    db: &Db,
    cache: &Path,
    covers: &Path,
    rx: Receiver<RemoteCmd>,
    st: &Mutex<RemoteStatus>,
) -> Result<(), String> {
    let mut last_ping = Instant::now();
    let mut last_heard = Instant::now();
    let mut last_poll = Instant::now();
    // The song loaded last, so a FINISHED from an older one isn't taken for it.
    let mut loading: Option<i64> = None;
    // Position at the last status, and whether it is moving.
    let mut base = (0f64, Instant::now(), false);
    loop {
        // Commands from the player.
        loop {
            match rx.try_recv() {
                Ok(RemoteCmd::Load { track_id, at_ms, play }) => {
                    st.lock().ended = false;
                    let (url, mime) = publish_song(db, track_id, &dev.host, cache)?;
                    let meta = metadata(db, track_id, &dev.host, covers);
                    s.media_session = None;
                    s.media(json!({
                        "type": "LOAD",
                        "autoplay": play,
                        "currentTime": at_ms as f64 / 1000.0,
                        "media": {
                            "contentId": url,
                            "contentType": mime,
                            "streamType": "BUFFERED",
                            "metadata": meta,
                        },
                    }))?;
                    loading = Some(track_id);
                    base = (at_ms as f64 / 1000.0, Instant::now(), false);
                    let mut g = st.lock();
                    g.position_ms = at_ms;
                    g.playing = play;
                }
                Ok(RemoteCmd::Play) => {
                    s.media(json!({"type": "PLAY"}))?;
                    st.lock().playing = true;
                }
                Ok(RemoteCmd::Pause) => {
                    s.media(json!({"type": "PAUSE"}))?;
                    st.lock().playing = false;
                }
                Ok(RemoteCmd::Seek(ms)) => {
                    s.media(json!({"type": "SEEK", "currentTime": ms as f64 / 1000.0}))?;
                    base = (ms as f64 / 1000.0, Instant::now(), base.2);
                    st.lock().position_ms = ms;
                }
                Ok(RemoteCmd::Volume(v)) => {
                    s.request += 1;
                    let id = s.request;
                    s.send("receiver-0", NS_RECEIVER, json!({"type": "SET_VOLUME", "volume": {"level": v.clamp(0.0, 1.0)}, "requestId": id}))?;
                }
                Ok(RemoteCmd::Stop) | Err(TryRecvError::Disconnected) => return Ok(()),
                Err(TryRecvError::Empty) => break,
            }
        }

        if last_ping.elapsed() > Duration::from_secs(5) {
            s.send("receiver-0", NS_HEARTBEAT, json!({"type": "PING"}))?;
            last_ping = Instant::now();
        }
        if last_heard.elapsed() > Duration::from_secs(20) {
            return Err("The device stopped answering.".into());
        }
        // Ask for the position now and then; the device only reports changes.
        if s.media_session.is_some() && last_poll.elapsed() > Duration::from_secs(3) {
            s.media(json!({"type": "GET_STATUS"}))?;
            last_poll = Instant::now();
        }

        if let Some((ns, v)) = s.read()? {
            last_heard = Instant::now();
            match (ns.as_str(), v["type"].as_str().unwrap_or("")) {
                (NS_HEARTBEAT, "PING") => s.send("receiver-0", NS_HEARTBEAT, json!({"type": "PONG"}))?,
                (NS_CONNECTION, "CLOSE") => return Err("The device closed the connection.".into()),
                (NS_RECEIVER, "RECEIVER_STATUS") => {
                    // Someone else started another app on the device: casting ends.
                    let ours = v["status"]["applications"]
                        .as_array()
                        .map(|a| a.iter().any(|a| a["sessionId"] == s.session_id.as_str()))
                        .unwrap_or(false);
                    if !ours {
                        return Err("Another app took over the device.".into());
                    }
                    if let Some(level) = v["status"]["volume"]["level"].as_f64() {
                        st.lock().volume = Some(level as f32);
                    }
                }
                (NS_MEDIA, "MEDIA_STATUS") => {
                    for m in v["status"].as_array().into_iter().flatten() {
                        if let Some(id) = m["mediaSessionId"].as_i64() {
                            s.media_session = Some(id);
                        }
                        let state = m["playerState"].as_str().unwrap_or("");
                        if let Some(t) = m["currentTime"].as_f64() {
                            base = (t, Instant::now(), state == "PLAYING");
                        } else {
                            base = (base.0 + if base.2 { base.1.elapsed().as_secs_f64() } else { 0.0 }, Instant::now(), state == "PLAYING");
                        }
                        let mut g = st.lock();
                        match state {
                            "PLAYING" => g.playing = true,
                            "PAUSED" => g.playing = false,
                            "IDLE" => {
                                let reason = m["idleReason"].as_str().unwrap_or("");
                                if loading.is_some() && reason == "FINISHED" {
                                    g.ended = true;
                                    loading = None;
                                } else if reason == "ERROR" {
                                    g.error = Some("The device couldn't play this song.".into());
                                    g.ended = true;
                                    loading = None;
                                }
                            }
                            _ => {}
                        }
                    }
                }
                (NS_MEDIA, "LOAD_FAILED") | (NS_MEDIA, "LOAD_CANCELLED") => {
                    let mut g = st.lock();
                    g.error = Some("The device couldn't play this song.".into());
                    g.ended = true;
                    loading = None;
                }
                _ => {}
            }
        }
        let pos = base.0 + if base.2 { base.1.elapsed().as_secs_f64() } else { 0.0 };
        st.lock().position_ms = (pos.max(0.0) * 1000.0) as u64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_round_trip() {
        let m = encode("sender-0", "receiver-0", NS_MEDIA, r#"{"type":"PLAY"}"#);
        let len = u32::from_be_bytes([m[0], m[1], m[2], m[3]]) as usize;
        assert_eq!(len, m.len() - 4);
        let (ns, payload) = decode(&m[4..]).unwrap();
        assert_eq!(ns, NS_MEDIA);
        assert_eq!(payload, r#"{"type":"PLAY"}"#);
        // Long payloads need multi-byte lengths.
        let long = "x".repeat(300);
        let m = encode("a", "b", "c", &long);
        assert_eq!(decode(&m[4..]).unwrap().1, long);
    }

    #[test]
    fn ranges() {
        assert_eq!(parse_range("bytes=0-", 100), Some((0, 99)));
        assert_eq!(parse_range("bytes=10-19", 100), Some((10, 19)));
        assert_eq!(parse_range("bytes=90-200", 100), Some((90, 99)));
        assert_eq!(parse_range("bytes=-10", 100), Some((90, 99)));
        assert_eq!(parse_range("bytes=100-", 100), None);
        assert_eq!(parse_range("items=0-1", 100), None);
    }

    #[test]
    fn serves_files_with_ranges() {
        let dir = std::env::temp_dir().join(format!("yorify-cast-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.mp3");
        std::fs::write(&f, (0..=255u8).collect::<Vec<_>>()).unwrap();
        let srv = server().unwrap();
        srv.files.lock().insert("tok".into(), Served { path: f, mime: "audio/mpeg" });
        let get = |req: &str| {
            let mut c = TcpStream::connect(("127.0.0.1", srv.port)).unwrap();
            c.write_all(req.as_bytes()).unwrap();
            let mut out = Vec::new();
            c.read_to_end(&mut out).unwrap();
            out
        };
        let full = get("GET /media/tok.mp3 HTTP/1.1\r\nHost: x\r\n\r\n");
        let text = String::from_utf8_lossy(&full);
        assert!(text.starts_with("HTTP/1.1 200 OK"));
        assert!(text.contains("Content-Length: 256"));
        assert_eq!(&full[full.len() - 256..], &(0..=255u8).collect::<Vec<_>>()[..]);
        let part = get("GET /media/tok.mp3 HTTP/1.1\r\nRange: bytes=16-31\r\n\r\n");
        let text = String::from_utf8_lossy(&part);
        assert!(text.starts_with("HTTP/1.1 206"));
        assert!(text.contains("Content-Range: bytes 16-31/256"));
        assert_eq!(&part[part.len() - 16..], &(16..32u8).collect::<Vec<_>>()[..]);
        // Anything not handed out is refused.
        let other = get("GET /media/nope.mp3 HTTP/1.1\r\n\r\n");
        assert!(String::from_utf8_lossy(&other).starts_with("HTTP/1.1 404"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn write_wav(path: &Path, secs: f32) {
        let rate = 44_100u32;
        let frames = (rate as f32 * secs) as u32;
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + frames * 4).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&(rate * 4).to_le_bytes());
        b.extend_from_slice(&4u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(frames * 4).to_le_bytes());
        for i in 0..frames {
            let v = ((i as f32 / rate as f32 * 440.0 * std::f32::consts::TAU).sin() * 8000.0) as i16;
            b.extend_from_slice(&v.to_le_bytes());
            b.extend_from_slice(&v.to_le_bytes());
        }
        std::fs::write(path, b).unwrap();
    }

    fn http_get(url: &str) -> Vec<u8> {
        let rest = url.strip_prefix("http://").unwrap();
        let (host, path) = rest.split_once('/').unwrap();
        let mut c = TcpStream::connect(host).unwrap();
        c.write_all(format!("GET /{path} HTTP/1.1\r\nHost: {host}\r\n\r\n").as_bytes()).unwrap();
        let mut out = Vec::new();
        c.read_to_end(&mut out).unwrap();
        let at = out.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
        out[at..].to_vec()
    }

    /// What the fake device saw.
    #[derive(Default)]
    struct Seen {
        loads: Vec<(String, Vec<u8>)>,
        volume: Option<f64>,
        stopped: bool,
    }

    /// A pretend Chromecast: TLS, the receiver and media namespaces, and it
    /// "plays" each song by downloading it and reporting it finished.
    fn fake_device(seen: Arc<Mutex<Seen>>) -> u16 {
        let cert = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
        let key = rustls::pki_types::PrivateKeyDer::Pkcs8(cert.key_pair.serialize_der().into());
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let cfg = Arc::new(
            rustls::ServerConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .unwrap()
                .with_no_client_auth()
                .with_single_cert(vec![cert.cert.der().clone()], key)
                .unwrap(),
        );
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (tcp, _) = listener.accept().unwrap();
            let conn = rustls::ServerConnection::new(cfg).unwrap();
            let mut tls = rustls::StreamOwned::new(conn, tcp);
            let send = |tls: &mut rustls::StreamOwned<rustls::ServerConnection, TcpStream>, ns: &str, v: Value| {
                tls.write_all(&encode("receiver-0", "sender-0", ns, &v.to_string())).unwrap();
                tls.flush().unwrap();
            };
            loop {
                let mut len = [0u8; 4];
                if tls.read_exact(&mut len).is_err() {
                    return;
                }
                let mut buf = vec![0u8; u32::from_be_bytes(len) as usize];
                tls.read_exact(&mut buf).unwrap();
                let (ns, payload) = decode(&buf).unwrap();
                let v: Value = serde_json::from_str(&payload).unwrap();
                match v["type"].as_str().unwrap_or("") {
                    "LAUNCH" => send(&mut tls, NS_RECEIVER, json!({"type": "RECEIVER_STATUS", "status": {
                        "applications": [{"appId": DEFAULT_RECEIVER, "transportId": "web-1", "sessionId": "s-1"}],
                        "volume": {"level": 0.5}}})),
                    "PING" => send(&mut tls, NS_HEARTBEAT, json!({"type": "PONG"})),
                    "SET_VOLUME" => seen.lock().volume = v["volume"]["level"].as_f64(),
                    "STOP" => {
                        seen.lock().stopped = true;
                        return;
                    }
                    "LOAD" => {
                        let url = v["media"]["contentId"].as_str().unwrap().to_string();
                        let body = http_get(&url);
                        let mime = v["media"]["contentType"].as_str().unwrap().to_string();
                        seen.lock().loads.push((mime, body));
                        send(&mut tls, NS_MEDIA, json!({"type": "MEDIA_STATUS", "status": [
                            {"mediaSessionId": 7, "playerState": "PLAYING", "currentTime": 0.0}]}));
                        send(&mut tls, NS_MEDIA, json!({"type": "MEDIA_STATUS", "status": [
                            {"mediaSessionId": 7, "playerState": "IDLE", "idleReason": "FINISHED"}]}));
                    }
                    "GET_STATUS" => send(&mut tls, NS_MEDIA, json!({"type": "MEDIA_STATUS", "status": [
                        {"mediaSessionId": 7, "playerState": "PLAYING", "currentTime": 1.0}]})),
                    _ => {}
                }
                let _ = ns;
            }
        });
        port
    }

    fn wait_for(what: &str, mut f: impl FnMut() -> bool) {
        let until = Instant::now() + Duration::from_secs(15);
        while !f() {
            assert!(Instant::now() < until, "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn casts_songs_to_a_device() {
        let dir = std::env::temp_dir().join(format!("yorify-cast-flow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("song.wav");
        write_wav(&wav, 1.0);
        let db = Arc::new(Db::open(&dir.join("t.db")).unwrap());
        {
            let c = db.conn.lock();
            // Song 1: a whole WAV file, served as it is. Song 2: part of it
            // (as a CUE sheet would give), decoded to a WAV of its own.
            c.execute(
                "INSERT INTO tracks (id, path, mtime, size, title, artist, album, duration_ms, album_id, added_at)
                 VALUES (1, ?1, 0, 0, 'One', 'A', 'Al', 1000, 1, 0)",
                [wav.to_string_lossy()],
            )
            .unwrap();
            c.execute(
                "INSERT INTO tracks (id, path, mtime, size, title, artist, album, duration_ms, album_id, added_at, cue_start, cue_end)
                 VALUES (2, ?1, 0, 0, 'Two', 'A', 'Al', 500, 1, 0, 0, 37)",
                [format!("{}#2", wav.to_string_lossy())],
            )
            .unwrap();
        }
        let seen = Arc::new(Mutex::new(Seen::default()));
        let port = fake_device(seen.clone());
        let dev = CastDevice { name: "Test speaker".into(), host: "127.0.0.1".into(), port, model: String::new() };
        let ctl = start(dev, db, dir.join("cast"), dir.join("covers"), 0.4).unwrap();
        wait_for("the volume", || seen.lock().volume.is_some());
        assert_eq!(seen.lock().volume, Some(0.4f32 as f64));

        ctl.send(RemoteCmd::Load { track_id: 1, at_ms: 0, play: true });
        wait_for("the first song to end", || ctl.status.lock().ended);
        {
            let s = seen.lock();
            assert_eq!(s.loads[0].0, "audio/wav");
            assert_eq!(s.loads[0].1, std::fs::read(&wav).unwrap());
        }
        ctl.status.lock().ended = false;
        ctl.send(RemoteCmd::Load { track_id: 2, at_ms: 0, play: true });
        wait_for("the second song to end", || ctl.status.lock().ended);
        {
            let s = seen.lock();
            let body = &s.loads[1].1;
            assert_eq!(&body[..4], b"RIFF");
            // 37 CUE frames (37/75 s) of 44.1 kHz stereo 16-bit.
            let data = body.len() - 44;
            assert_eq!(data, 37 * 44_100 / 75 * 4);
        }
        assert!(ctl.status.lock().error.is_none());
        ctl.send(RemoteCmd::Stop);
        wait_for("the session to close", || ctl.status.lock().closed);
        wait_for("the device to be told", || seen.lock().stopped);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
