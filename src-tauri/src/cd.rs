//! Audio CDs: reading the table of contents and the audio, playing the songs,
//! naming them from MusicBrainz (disc ID) and ripping them to FLAC, checked
//! against AccurateRip.
//!
//! * Linux: the drive's ioctls (/dev/sr0 and up).
//! * Windows: IOCTL_CDROM_READ_TOC and IOCTL_CDROM_RAW_READ on \\.\D: and so on.
//! * macOS: the system mounts audio CDs as folders of AIFF files under /Volumes;
//!   those files are played and ripped, and the TOC is worked out from their lengths.
//!
//! A song on a CD is played through a path like "/dev/sr0#cdda/3" (Linux, Windows).
//! Such songs are kept in the library as "external" songs until the disc is gone.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Bytes in one CD sector of audio: 588 stereo frames of 16 bits.
pub const SECTOR: usize = 2352;
pub const FRAMES: usize = 588;
const MARK: &str = "#cdda/";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TocTrack {
    pub number: u8,
    /// First sector (LBA, without the 2-second lead-in).
    pub lba: u32,
    pub audio: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Toc {
    pub tracks: Vec<TocTrack>,
    /// First sector after the last track.
    pub leadout: u32,
}

impl Toc {
    /// The audio part of the disc. On an enhanced CD the data track comes last,
    /// and the audio ends 11,400 sectors before it (the gap between sessions).
    pub fn audio(&self) -> Toc {
        let mut tracks: Vec<TocTrack> = self.tracks.clone();
        let mut leadout = self.leadout;
        while let Some(last) = tracks.last() {
            if last.audio {
                break;
            }
            leadout = last.lba.saturating_sub(11_400);
            tracks.pop();
        }
        tracks.retain(|t| t.audio);
        Toc { tracks, leadout }
    }

    /// Sectors of a track: (first, end).
    pub fn span(&self, number: u8) -> Option<(u32, u32)> {
        let i = self.tracks.iter().position(|t| t.number == number)?;
        let end = self.tracks.get(i + 1).map(|t| t.lba).unwrap_or(self.leadout);
        Some((self.tracks[i].lba, end))
    }

    pub fn seconds(&self, number: u8) -> f64 {
        self.span(number).map(|(a, b)| (b - a) as f64 / 75.0).unwrap_or(0.0)
    }
}

/// The path that plays a track of the disc in a drive.
pub fn track_path(device: &str, number: u8) -> String {
    format!("{device}{MARK}{number}")
}

/// A CD track path: (drive, track number).
pub fn split(path: &str) -> Option<(&str, u8)> {
    let i = path.rfind(MARK)?;
    Some((&path[..i], path[i + MARK.len()..].parse().ok()?))
}

// ------------------------------------------------------------ MusicBrainz disc ID

/// The MusicBrainz disc ID: SHA-1 of the TOC in hexadecimal, in a URL-safe Base64.
pub fn disc_id(toc: &Toc) -> String {
    use base64::Engine as _;
    let toc = toc.audio();
    let first = toc.tracks.first().map(|t| t.number).unwrap_or(1);
    let last = toc.tracks.last().map(|t| t.number).unwrap_or(1);
    let mut text = format!("{first:02X}{last:02X}{:08X}", toc.leadout + 150);
    for n in 1..=99u8 {
        let off = toc.tracks.iter().find(|t| t.number == n).map(|t| t.lba + 150).unwrap_or(0);
        text.push_str(&format!("{off:08X}"));
    }
    let hash = sha1_smol::Sha1::from(text.as_bytes()).digest().bytes();
    base64::engine::general_purpose::STANDARD
        .encode(hash)
        .replace('+', ".")
        .replace('/', "_")
        .replace('=', "-")
}

/// The TOC as MusicBrainz's "toc" parameter: first, last, lead-out, offsets.
pub fn toc_string(toc: &Toc) -> String {
    let toc = toc.audio();
    let first = toc.tracks.first().map(|t| t.number).unwrap_or(1);
    let last = toc.tracks.last().map(|t| t.number).unwrap_or(1);
    let mut s = format!("{first} {last} {}", toc.leadout + 150);
    for t in &toc.tracks {
        s.push_str(&format!(" {}", t.lba + 150));
    }
    s
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct DiscInfo {
    pub album: String,
    pub artist: String,
    pub year: Option<i64>,
    pub disc: Option<i64>,
    /// (title, artist) for each audio track, in order.
    pub tracks: Vec<(String, String)>,
    pub release_id: String,
}

/// Reads MusicBrainz's answer for a disc ID.
pub fn parse_disc(v: &Value, id: &str, count: usize) -> Option<DiscInfo> {
    for rel in v["releases"].as_array()? {
        let media = rel["media"].as_array()?;
        let found = media
            .iter()
            .position(|m| m["discs"].as_array().is_some_and(|d| d.iter().any(|d| d["id"] == id)))
            .or_else(|| media.iter().position(|m| m["tracks"].as_array().is_some_and(|t| t.len() == count)));
        let Some(mi) = found else { continue };
        let m = &media[mi];
        let artist = crate::online::credit(&rel["artist-credit"]);
        let tracks: Vec<(String, String)> = m["tracks"]
            .as_array()?
            .iter()
            .map(|t| {
                let a = crate::online::credit(&t["artist-credit"]);
                (
                    t["title"].as_str().unwrap_or("").to_string(),
                    if a.is_empty() { artist.clone() } else { a },
                )
            })
            .collect();
        let year = rel["date"].as_str().and_then(|d| d.get(..4)).and_then(|y| y.parse().ok());
        return Some(DiscInfo {
            album: rel["title"].as_str().unwrap_or("").to_string(),
            artist,
            year,
            disc: if media.len() > 1 { m["position"].as_i64() } else { None },
            tracks,
            release_id: rel["id"].as_str().unwrap_or("").to_string(),
        });
    }
    None
}

pub async fn lookup(toc: &Toc) -> Result<Option<DiscInfo>, String> {
    let id = disc_id(toc);
    let url = format!("https://musicbrainz.org/ws/2/discid/{id}");
    let toc_s = toc_string(toc);
    let v = crate::online::mb_get(&url, &[("inc", "recordings artist-credits"), ("toc", &toc_s), ("fmt", "json")]).await;
    match v {
        Ok(v) => Ok(parse_disc(&v, &id, toc.audio().tracks.len())),
        // Not in MusicBrainz.
        Err(e) if e.contains("404") => Ok(None),
        Err(e) => Err(e),
    }
}

// ------------------------------------------------------------ AccurateRip

/// AccurateRip's three disc IDs: (id1, id2, FreeDB id).
pub fn accuraterip_ids(toc: &Toc) -> (u32, u32, u32) {
    let toc = toc.audio();
    let n = toc.tracks.len() as u32;
    let mut id1 = toc.leadout;
    let mut id2 = toc.leadout.wrapping_mul(n + 1);
    for (i, t) in toc.tracks.iter().enumerate() {
        id1 = id1.wrapping_add(t.lba);
        id2 = id2.wrapping_add(t.lba.max(1).wrapping_mul(i as u32 + 1));
    }
    let digits = |mut x: u32| {
        let mut s = 0;
        while x > 0 {
            s += x % 10;
            x /= 10;
        }
        s
    };
    let secs = |lba: u32| (lba + 150) / 75;
    let sum: u32 = toc.tracks.iter().map(|t| digits(secs(t.lba))).sum();
    let first = toc.tracks.first().map(|t| t.lba).unwrap_or(0);
    let length = secs(toc.leadout) - secs(first);
    let cddb = ((sum % 0xff) << 24) | (length << 8) | n;
    (id1, id2, cddb)
}

pub fn accuraterip_url(toc: &Toc) -> String {
    let (id1, id2, cddb) = accuraterip_ids(toc);
    let n = toc.audio().tracks.len();
    format!(
        "http://www.accuraterip.com/accuraterip/{:x}/{:x}/{:x}/dBAR-{n:03}-{id1:08x}-{id2:08x}-{cddb:08x}.bin",
        id1 & 0xf,
        (id1 >> 4) & 0xf,
        (id1 >> 8) & 0xf
    )
}

/// The checksums in AccurateRip's database: for each track, every (confidence, CRC)
/// from every pressing.
pub fn parse_accuraterip(data: &[u8], tracks: usize) -> Vec<Vec<(u8, u32)>> {
    let mut out = vec![vec![]; tracks];
    let mut p = 0;
    let u32_at = |p: usize| u32::from_le_bytes([data[p], data[p + 1], data[p + 2], data[p + 3]]);
    while p + 13 <= data.len() {
        let count = data[p] as usize;
        p += 13;
        for t in 0..count {
            if p + 9 > data.len() {
                return out;
            }
            if t < tracks {
                out[t].push((data[p], u32_at(p + 1)));
            }
            p += 9;
        }
    }
    out
}

/// AccurateRip checksums of one track, (v1, v2). `samples` are interleaved
/// 16-bit stereo; the first and last tracks leave out 5 sectors at the disc's ends.
pub fn accuraterip_crc(samples: &[i16], first: bool, last: bool) -> (u32, u32) {
    let frames = samples.len() / 2;
    let skip = (SECTOR * 5 / 4) as u32; // 2940 frames
    let from = if first { skip } else { 0 };
    let to = if last { (frames as u32).saturating_sub(skip) } else { frames as u32 };
    let (mut v1, mut v2) = (0u32, 0u32);
    for i in 0..frames {
        let mul = i as u32 + 1;
        if mul < from || mul > to {
            continue;
        }
        let value = (samples[2 * i] as u16 as u32) | ((samples[2 * i + 1] as u16 as u32) << 16);
        v1 = v1.wrapping_add(value.wrapping_mul(mul));
        let p = value as u64 * mul as u64;
        v2 = v2.wrapping_add((p & 0xffff_ffff) as u32).wrapping_add((p >> 32) as u32);
    }
    (v1, v2)
}

pub async fn fetch_accuraterip(toc: &Toc) -> Result<Vec<Vec<(u8, u32)>>, String> {
    let n = toc.audio().tracks.len();
    let r = crate::online::client()?.get(accuraterip_url(toc)).send().await.map_err(|e| e.to_string())?;
    if r.status().as_u16() == 404 {
        return Ok(vec![vec![]; n]);
    }
    let data = r.error_for_status().map_err(|e| e.to_string())?.bytes().await.map_err(|e| e.to_string())?;
    Ok(parse_accuraterip(&data, n))
}

// ------------------------------------------------------------ drives

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Drive {
    /// What opens it: "/dev/sr0", "D:", or the disc's folder on macOS.
    pub device: String,
    pub name: String,
}

/// Reads raw audio sectors from a drive.
pub trait SectorReader: Send {
    /// `count` sectors from `lba`; 2352 bytes each.
    fn read(&mut self, lba: u32, count: u32) -> Result<Vec<u8>, String>;
}

#[cfg(target_os = "linux")]
mod sys {
    use super::*;
    use std::os::fd::AsRawFd;

    const CDROMREADTOCHDR: libc::c_ulong = 0x5305;
    const CDROMREADTOCENTRY: libc::c_ulong = 0x5306;
    const CDROMREADAUDIO: libc::c_ulong = 0x530e;
    const CDROM_LBA: u8 = 0x01;
    const CDROM_LEADOUT: u8 = 0xAA;

    #[repr(C)]
    #[derive(Default)]
    struct TocHdr {
        first: u8,
        last: u8,
    }
    #[repr(C)]
    #[derive(Default)]
    struct TocEntry {
        track: u8,
        adr_ctrl: u8,
        format: u8,
        addr: i32,
        datamode: u8,
    }
    #[repr(C)]
    struct ReadAudio {
        addr: i32,
        addr_format: u8,
        nframes: i32,
        buf: *mut u8,
    }

    pub fn drives() -> Vec<Drive> {
        (0..10)
            .filter_map(|i| {
                let dev = format!("/dev/sr{i}");
                std::path::Path::new(&dev).exists().then(|| {
                    let sys = format!("/sys/block/sr{i}/device");
                    let read = |f: &str| std::fs::read_to_string(format!("{sys}/{f}")).unwrap_or_default().trim().to_string();
                    let name = format!("{} {}", read("vendor"), read("model")).trim().to_string();
                    Drive { device: dev.clone(), name: if name.is_empty() { dev } else { name } }
                })
            })
            .collect()
    }

    fn open(dev: &str) -> Result<std::fs::File, String> {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(dev)
            .map_err(|e| format!("{dev}: {e}"))
    }

    pub fn read_toc(dev: &str) -> Result<Toc, String> {
        let f = open(dev)?;
        let fd = f.as_raw_fd();
        let mut hdr = TocHdr::default();
        if unsafe { libc::ioctl(fd, CDROMREADTOCHDR as _, &mut hdr) } != 0 {
            return Err("No audio CD in the drive.".into());
        }
        let entry = |n: u8| -> Result<TocEntry, String> {
            let mut e = TocEntry { track: n, format: CDROM_LBA, ..Default::default() };
            if unsafe { libc::ioctl(fd, CDROMREADTOCENTRY as _, &mut e) } != 0 {
                return Err(format!("Can't read track {n} of the disc."));
            }
            Ok(e)
        };
        let mut tracks = vec![];
        for n in hdr.first..=hdr.last {
            let e = entry(n)?;
            tracks.push(TocTrack { number: n, lba: e.addr.max(0) as u32, audio: (e.adr_ctrl >> 4) & 0x04 == 0 });
        }
        let leadout = entry(CDROM_LEADOUT)?.addr.max(0) as u32;
        Ok(Toc { tracks, leadout })
    }

    pub struct Reader(std::fs::File);

    pub fn reader(dev: &str) -> Result<Reader, String> {
        Ok(Reader(open(dev)?))
    }

    impl SectorReader for Reader {
        fn read(&mut self, lba: u32, count: u32) -> Result<Vec<u8>, String> {
            let mut buf = vec![0u8; count as usize * SECTOR];
            let mut ra = ReadAudio { addr: lba as i32, addr_format: CDROM_LBA, nframes: count as i32, buf: buf.as_mut_ptr() };
            if unsafe { libc::ioctl(self.0.as_raw_fd(), CDROMREADAUDIO as _, &mut ra) } != 0 {
                return Err(format!("read error at sector {lba}: {}", std::io::Error::last_os_error()));
            }
            Ok(buf)
        }
    }
}

#[cfg(windows)]
mod sys {
    use super::*;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, HANDLE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, GetDriveTypeW, GetLogicalDrives, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows::Win32::System::IO::DeviceIoControl;

    const IOCTL_CDROM_READ_TOC: u32 = 0x0002_4000;
    const IOCTL_CDROM_RAW_READ: u32 = 0x0002_403E;
    const DRIVE_CDROM: u32 = 5;
    const CDDA: u32 = 2;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct TrackData {
        reserved: u8,
        control_adr: u8,
        number: u8,
        reserved1: u8,
        address: [u8; 4],
    }
    #[repr(C)]
    struct CdromToc {
        length: [u8; 2],
        first: u8,
        last: u8,
        tracks: [TrackData; 100],
    }
    #[repr(C)]
    struct RawReadInfo {
        offset: i64,
        count: u32,
        mode: u32,
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn drives() -> Vec<Drive> {
        let mask = unsafe { GetLogicalDrives() };
        (0..26u8)
            .filter(|i| mask & (1 << i) != 0)
            .filter_map(|i| {
                let letter = (b'A' + i) as char;
                let root = wide(&format!("{letter}:\\"));
                (unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } == DRIVE_CDROM)
                    .then(|| Drive { device: format!("{letter}:"), name: format!("Drive {letter}:") })
            })
            .collect()
    }

    pub struct Reader(HANDLE);
    unsafe impl Send for Reader {}
    impl Drop for Reader {
        fn drop(&mut self) {
            let _ = unsafe { CloseHandle(self.0) };
        }
    }

    pub fn reader(dev: &str) -> Result<Reader, String> {
        let path = wide(&format!("\\\\.\\{}", dev.trim_end_matches('\\')));
        let h = unsafe {
            CreateFileW(
                PCWSTR(path.as_ptr()),
                GENERIC_READ.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            )
        }
        .map_err(|e| format!("{dev}: {e}"))?;
        Ok(Reader(h))
    }

    pub fn read_toc(dev: &str) -> Result<Toc, String> {
        let r = reader(dev)?;
        let mut toc: CdromToc = unsafe { std::mem::zeroed() };
        let mut got = 0u32;
        unsafe {
            DeviceIoControl(
                r.0,
                IOCTL_CDROM_READ_TOC,
                None,
                0,
                Some(&mut toc as *mut _ as *mut _),
                std::mem::size_of::<CdromToc>() as u32,
                Some(&mut got),
                None,
            )
        }
        .map_err(|_| "No audio CD in the drive.".to_string())?;
        let lba = |a: [u8; 4]| ((a[1] as u32 * 60 + a[2] as u32) * 75 + a[3] as u32).saturating_sub(150);
        let count = (toc.last.saturating_sub(toc.first) as usize + 1).min(99);
        let mut tracks = vec![];
        for t in &toc.tracks[..count] {
            tracks.push(TocTrack { number: t.number, lba: lba(t.address), audio: t.control_adr & 0x04 == 0 });
        }
        let leadout = lba(toc.tracks[count].address);
        Ok(Toc { tracks, leadout })
    }

    impl SectorReader for Reader {
        fn read(&mut self, lba: u32, count: u32) -> Result<Vec<u8>, String> {
            let mut buf = vec![0u8; count as usize * SECTOR];
            let info = RawReadInfo { offset: lba as i64 * 2048, count, mode: CDDA };
            let mut got = 0u32;
            unsafe {
                DeviceIoControl(
                    self.0,
                    IOCTL_CDROM_RAW_READ,
                    Some(&info as *const _ as *const _),
                    std::mem::size_of::<RawReadInfo>() as u32,
                    Some(buf.as_mut_ptr() as *mut _),
                    buf.len() as u32,
                    Some(&mut got),
                    None,
                )
            }
            .map_err(|e| format!("read error at sector {lba}: {e}"))?;
            Ok(buf)
        }
    }
}

#[cfg(target_os = "macos")]
mod sys {
    use super::*;

    /// The AIFF files of the disc in a folder, in track order.
    pub fn files(dir: &str) -> Vec<(u8, std::path::PathBuf)> {
        let mut out: Vec<(u8, std::path::PathBuf)> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                if !name.to_ascii_lowercase().ends_with(".aiff") || name.starts_with('.') {
                    return None;
                }
                let n: u8 = name.split_whitespace().next()?.parse().ok()?;
                Some((n, e.path()))
            })
            .collect();
        out.sort();
        out
    }

    pub fn drives() -> Vec<Drive> {
        std::fs::read_dir("/Volumes")
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().join(".TOC.plist").exists())
            .map(|e| Drive { device: e.path().to_string_lossy().into(), name: e.file_name().to_string_lossy().into() })
            .collect()
    }

    /// The TOC from the files' lengths: each file runs to the start of the next track.
    pub fn read_toc(dir: &str) -> Result<Toc, String> {
        let mut tracks = vec![];
        let mut lba = 0u32;
        for (n, f) in files(dir) {
            let dec = crate::decoder::AudioFile::open(&f)?;
            let frames = rodio::Source::total_duration(&dec).map(|d| (d.as_secs_f64() * 44_100.0).round() as u32).unwrap_or(0);
            tracks.push(TocTrack { number: n, lba, audio: true });
            lba += frames.div_ceil(FRAMES as u32);
        }
        if tracks.is_empty() {
            return Err("No audio CD in the drive.".into());
        }
        Ok(Toc { tracks, leadout: lba })
    }
}

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
mod sys {
    use super::*;
    pub fn drives() -> Vec<Drive> {
        vec![]
    }
    pub fn read_toc(_: &str) -> Result<Toc, String> {
        Err("Audio CDs aren't supported here.".into())
    }
}

pub fn drives() -> Vec<Drive> {
    sys::drives()
}

pub fn read_toc(device: &str) -> Result<Toc, String> {
    sys::read_toc(device)
}

/// Where a track plays from: a drive path, or on macOS the disc's AIFF file.
pub fn play_path(device: &str, number: u8) -> String {
    #[cfg(target_os = "macos")]
    {
        if let Some((_, f)) = sys::files(device).into_iter().find(|(n, _)| *n == number) {
            return f.to_string_lossy().into();
        }
    }
    track_path(device, number)
}

/// Reads sectors, retrying a few times; a sector that can't be read becomes
/// silence. Returns the bytes and the number of sectors that failed.
fn read_retry(r: &mut dyn SectorReader, lba: u32, count: u32) -> (Vec<u8>, u32) {
    for _ in 0..3 {
        if let Ok(b) = r.read(lba, count) {
            return (b, 0);
        }
    }
    // Sector by sector, to keep what can be read.
    let mut out = Vec::with_capacity(count as usize * SECTOR);
    let mut bad = 0;
    for i in 0..count {
        match (0..5).find_map(|_| r.read(lba + i, 1).ok()) {
            Some(b) => out.extend_from_slice(&b),
            None => {
                out.resize(out.len() + SECTOR, 0);
                bad += 1;
            }
        }
    }
    (out, bad)
}

/// The samples of a track (interleaved 16-bit stereo), shifted by the drive's
/// read offset in samples. Returns the samples and the sectors that failed.
pub fn read_track(
    device: &str,
    toc: &Toc,
    number: u8,
    offset: i32,
    progress: &mut dyn FnMut(f32),
    cancel: &dyn Fn() -> bool,
) -> Result<(Vec<i16>, u32), String> {
    let (start, end) = toc.span(number).ok_or("No such track")?;
    #[cfg(target_os = "macos")]
    {
        let _ = (offset, start, end, &cancel);
        let path = play_path(device, number);
        let dec = crate::decoder::AudioFile::open(std::path::Path::new(&path))?;
        let s: Vec<i16> = dec.map(|x| (x * 32768.0).round().clamp(-32768.0, 32767.0) as i16).collect();
        progress(1.0);
        return Ok((s, 0));
    }
    #[cfg(any(target_os = "linux", windows))]
    {
        let _ = (start, end);
        let mut r = sys::reader(device)?;
        read_span(&mut r, toc, number, offset, progress, cancel)
    }
    #[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
    {
        let _ = (device, offset, progress, cancel, start, end);
        Err("Audio CDs aren't supported here.".into())
    }
}

/// The samples of a track from a drive, shifted by the read offset; frames
/// outside the disc are silence.
pub fn read_span(
    r: &mut dyn SectorReader,
    toc: &Toc,
    number: u8,
    offset: i32,
    progress: &mut dyn FnMut(f32),
    cancel: &dyn Fn() -> bool,
) -> Result<(Vec<i16>, u32), String> {
    let (start, end) = toc.span(number).ok_or("No such track")?;
    let first = start as i64 * FRAMES as i64 + offset as i64;
    let frames = (end - start) as usize * FRAMES;
    let mut out = vec![0i16; frames * 2];
    // Sectors that hold the wanted frames, inside the disc.
    let s0 = first.div_euclid(FRAMES as i64).max(0);
    let s1 = (first + frames as i64 + FRAMES as i64 - 1).div_euclid(FRAMES as i64).min(toc.leadout as i64);
    let mut bad = 0;
    let mut lba = s0;
    const CHUNK: i64 = 20;
    while lba < s1 {
        if cancel() {
            return Err("Cancelled".into());
        }
        let n = CHUNK.min(s1 - lba) as u32;
        let (bytes, b) = read_retry(r, lba as u32, n);
        bad += b;
        for (k, fr) in bytes.chunks_exact(4).enumerate() {
            let pos = lba * FRAMES as i64 + k as i64 - first;
            if pos >= 0 && (pos as usize) < frames {
                out[pos as usize * 2] = i16::from_le_bytes([fr[0], fr[1]]);
                out[pos as usize * 2 + 1] = i16::from_le_bytes([fr[2], fr[3]]);
            }
        }
        lba += n as i64;
        progress((lba - s0) as f32 / (s1 - s0).max(1) as f32);
    }
    Ok((out, bad))
}

/// Streams a track for playback (Linux and Windows).
pub struct CdPcm {
    #[cfg(any(target_os = "linux", windows))]
    reader: sys::Reader,
    start: u32,
    end: u32,
    next: u32,
}

impl CdPcm {
    pub fn open(device: &str, number: u8) -> Result<Self, String> {
        let toc = read_toc(device)?;
        let (start, end) = toc.span(number).ok_or("This track isn't on the disc in the drive.")?;
        if !toc.tracks.iter().any(|t| t.number == number && t.audio) {
            return Err("This track holds data, not music.".into());
        }
        #[cfg(any(target_os = "linux", windows))]
        {
            Ok(CdPcm { reader: sys::reader(device)?, start, end, next: start })
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        {
            let _ = (start, end);
            Err("Play this CD from its folder.".into())
        }
    }

    pub fn total_frames(&self) -> u64 {
        (self.end - self.start) as u64 * FRAMES as u64
    }

    /// The next stretch of samples (about a third of a second), as floats.
    pub fn read(&mut self, out: &mut Vec<f32>) -> bool {
        if self.next >= self.end {
            return false;
        }
        let n = 25.min(self.end - self.next);
        #[cfg(any(target_os = "linux", windows))]
        let (bytes, _) = read_retry(&mut self.reader, self.next, n);
        #[cfg(not(any(target_os = "linux", windows)))]
        let bytes = vec![0u8; n as usize * SECTOR];
        self.next += n;
        out.extend(bytes.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0));
        true
    }

    /// Moves to a frame; returns the frames still to skip.
    pub fn seek(&mut self, frame: u64) -> u64 {
        let sector = (frame / FRAMES as u64).min((self.end - self.start) as u64) as u32;
        self.next = self.start + sector;
        frame % FRAMES as u64
    }
}

// ------------------------------------------------------------ ripping

/// File names without characters that some systems refuse.
pub fn safe_name(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c })
        .collect();
    let t = t.trim().trim_end_matches('.').trim().to_string();
    if t.is_empty() {
        "Unknown".into()
    } else {
        t.chars().take(120).collect()
    }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct RippedTrack {
    pub number: u8,
    pub file: String,
    /// Sectors that couldn't be read (filled with silence).
    pub bad_sectors: u32,
    /// How many others got the same checksum in AccurateRip (None: not in the database).
    pub accurate: Option<u32>,
    pub crc_v1: u32,
    pub crc_v2: u32,
}

/// How a track compares with AccurateRip: the summed confidence of every pressing
/// whose checksum matches; Some(0) when the disc is known but this rip differs.
pub fn verify(db: &[(u8, u32)], v1: u32, v2: u32) -> Option<u32> {
    if db.is_empty() {
        return None;
    }
    Some(db.iter().filter(|(_, c)| *c == v1 || *c == v2).map(|(n, _)| *n as u32).sum())
}

/// Writes one track to FLAC with its tags.
pub fn write_flac(samples: &[i16], out: &std::path::Path, info: &DiscInfo, number: u8, total: usize, disc_id: &str) -> Result<(), String> {
    use lofty::config::WriteOptions;
    use lofty::prelude::*;
    use lofty::tag::{ItemKey, Tag, TagType};
    let ints: Vec<i32> = samples.iter().map(|s| *s as i32).collect();
    crate::convert::write_flac_samples(&ints, 2, 16, 44_100, out)?;
    let (title, artist) = info
        .tracks
        .get(number as usize - 1)
        .cloned()
        .unwrap_or_else(|| (format!("Track {number}"), info.artist.clone()));
    let mut tag = Tag::new(TagType::VorbisComments);
    tag.set_title(title);
    tag.set_artist(artist);
    tag.set_album(info.album.clone());
    tag.insert_text(ItemKey::AlbumArtist, info.artist.clone());
    tag.set_track(number as u32);
    tag.set_track_total(total as u32);
    if let Some(d) = info.disc {
        tag.set_disk(d as u32);
    }
    if let Some(y) = info.year {
        tag.insert_text(ItemKey::Year, y.to_string());
    }
    tag.insert_text(ItemKey::Unknown("MUSICBRAINZ_DISCID".into()), disc_id.to_string());
    if !info.release_id.is_empty() {
        tag.insert_text(ItemKey::MusicBrainzReleaseId, info.release_id.clone());
    }
    tag.save_to_path(out, WriteOptions::default()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The example from MusicBrainz's disc ID documentation (libdiscid).
    fn example() -> Toc {
        let offsets = [150u32, 15363, 32314, 46592, 63414, 80489];
        Toc {
            tracks: offsets.iter().enumerate().map(|(i, o)| TocTrack { number: i as u8 + 1, lba: o - 150, audio: true }).collect(),
            leadout: 95462 - 150,
        }
    }

    #[test]
    fn musicbrainz_disc_id() {
        assert_eq!(disc_id(&example()), "49HHV7Eb8UKF3aQiNmu1GR8vKTY-");
        assert_eq!(toc_string(&example()), "1 6 95462 150 15363 32314 46592 63414 80489");
        // An enhanced CD: the data track and the gap before it are left out.
        let mut enhanced = example();
        enhanced.tracks.push(TocTrack { number: 7, lba: 95462 - 150 + 11_400, audio: false });
        enhanced.leadout = 200_000;
        assert_eq!(disc_id(&enhanced), "49HHV7Eb8UKF3aQiNmu1GR8vKTY-");
    }

    #[test]
    fn paths_of_cd_tracks() {
        assert_eq!(split(&track_path("/dev/sr0", 3)), Some(("/dev/sr0", 3)));
        assert_eq!(split("D:#cdda/12"), Some(("D:", 12)));
        assert_eq!(split("/music/a.flac"), None);
        assert_eq!(example().span(6), Some((80489 - 150, 95462 - 150)));
        assert_eq!(safe_name("AC/DC: Live?"), "AC_DC_ Live_");
    }

    #[test]
    fn accuraterip_disc_ids() {
        let (id1, id2, cddb) = accuraterip_ids(&example());
        let lbas = [0u32, 15213, 32164, 46442, 63264, 80339];
        let lead = 95312;
        assert_eq!(id1, lbas.iter().sum::<u32>() + lead);
        let want2: u32 = lbas.iter().enumerate().map(|(i, l)| l.max(&1) * (i as u32 + 1)).sum::<u32>() + lead * 7;
        assert_eq!(id2, want2);
        // FreeDB: track count in the low byte, the length in seconds in the middle.
        assert_eq!(cddb & 0xff, 6);
        assert_eq!((cddb >> 8) & 0xffff, (95462 / 75) - (150 / 75));
        let url = accuraterip_url(&example());
        assert!(url.ends_with(&format!("dBAR-006-{id1:08x}-{id2:08x}-{cddb:08x}.bin")), "{url}");
        assert!(url.contains(&format!("/accuraterip/{:x}/{:x}/{:x}/", id1 & 15, (id1 >> 4) & 15, (id1 >> 8) & 15)));
    }

    #[test]
    fn accuraterip_checksums() {
        // One frame of (L=1, R=2) at frame 10: value 0x0002_0001, multiplier 10.
        let mut s = vec![0i16; 2 * 6000];
        s[2 * 9] = 1;
        s[2 * 9 + 1] = 2;
        let (v1, v2) = accuraterip_crc(&s, false, false);
        assert_eq!(v1, 0x0002_0001 * 10);
        assert_eq!(v2, 0x0002_0001 * 10);
        // The first track leaves out its first 2939 frames, the last track its last 2940.
        assert_eq!(accuraterip_crc(&s, true, false), (0, 0));
        let mut e = vec![0i16; 2 * 6000];
        e[2 * 3059] = 1; // frame 3060 (multiplier 3060) = 6000 - 2940: still counted
        e[2 * 3060] = 1; // multiplier 3061: left out
        assert_eq!(accuraterip_crc(&e, false, true).0, 3060);
        // Negative samples are their 16-bit two's complement; v2 folds the high half in.
        let mut n = vec![0i16; 2 * 70_000];
        n[2 * 69_999] = -1;
        n[2 * 69_999 + 1] = -1;
        let (v1, v2) = accuraterip_crc(&n, false, false);
        let p = 0xffff_ffffu64 * 70_000;
        assert_eq!(v1, (0xffff_ffffu32).wrapping_mul(70_000));
        assert_eq!(v2, ((p & 0xffff_ffff) + (p >> 32)) as u32);
    }

    #[test]
    fn reads_the_accuraterip_database() {
        let mut data = vec![];
        for (conf, crc) in [(12u8, 0xdead_beefu32), (3, 0x1234_5678)] {
            data.push(2); // tracks
            data.extend_from_slice(&[0; 12]);
            for t in 0..2u32 {
                data.push(conf);
                data.extend_from_slice(&(crc + t).to_le_bytes());
                data.extend_from_slice(&0u32.to_le_bytes());
            }
        }
        let db = parse_accuraterip(&data, 2);
        assert_eq!(db[1], vec![(12, 0xdead_bef0), (3, 0x1234_5679)]);
        assert_eq!(verify(&db[0], 0x1234_5678, 7), Some(3));
        assert_eq!(verify(&db[0], 1, 2), Some(0));
        assert_eq!(verify(&[], 1, 2), None);
    }

    /// A pretend drive: each frame holds its own position on the disc; some sectors fail.
    struct FakeDrive {
        leadout: u32,
        bad: Vec<u32>,
        reads: usize,
    }
    impl SectorReader for FakeDrive {
        fn read(&mut self, lba: u32, count: u32) -> Result<Vec<u8>, String> {
            self.reads += 1;
            if lba + count > self.leadout || (lba..lba + count).any(|s| self.bad.contains(&s)) {
                return Err("read error".into());
            }
            let mut out = vec![];
            for f in lba as usize * FRAMES..(lba + count) as usize * FRAMES {
                out.extend_from_slice(&((f % 30_000) as i16).to_le_bytes());
                out.extend_from_slice(&(-((f % 30_000) as i16)).to_le_bytes());
            }
            Ok(out)
        }
    }

    #[test]
    fn reads_tracks_with_the_drive_offset() {
        let toc = Toc {
            tracks: vec![TocTrack { number: 1, lba: 0, audio: true }, TocTrack { number: 2, lba: 100, audio: true }],
            leadout: 250,
        };
        let mut d = FakeDrive { leadout: 250, bad: vec![120], reads: 0 };
        let mut last = 0.0;
        let (s, bad) = read_span(&mut d, &toc, 2, 6, &mut |f| last = f, &|| false).unwrap();
        assert_eq!(s.len(), 150 * FRAMES * 2);
        assert_eq!(last, 1.0);
        // Frame 0 of track 2 is disc frame 100 * 588 + 6.
        let v = ((100 * FRAMES + 6) % 30_000) as i16;
        assert_eq!((s[0], s[1]), (v, -v));
        // The unreadable sector is silence, and counted.
        assert_eq!(bad, 1);
        let at = (120 * FRAMES - 100 * FRAMES - 6) * 2;
        assert_eq!(s[at + 2], 0);
        // Past the lead-out (the last 6 frames with this offset): silence.
        assert_eq!(s[s.len() - 2], 0);
        assert_ne!(s[s.len() - 14], 0);
        // A negative offset reaches before the disc's start: silence there.
        let (s, _) = read_span(&mut FakeDrive { leadout: 250, bad: vec![], reads: 0 }, &toc, 1, -10, &mut |_| {}, &|| false).unwrap();
        assert_eq!(&s[..20], &[0i16; 20]);
        assert_eq!(s[20], 0); // disc frame 0 holds 0 anyway
        assert_eq!(s[22], 1);
        // Cancelling stops the rip.
        assert!(read_span(&mut FakeDrive { leadout: 250, bad: vec![], reads: 0 }, &toc, 1, 0, &mut |_| {}, &|| true).is_err());
    }

    #[test]
    fn rips_to_tagged_flac() {
        let dir = std::env::temp_dir().join(format!("yorify-rip-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("01 One.flac");
        let samples: Vec<i16> = (0..44_100 * 2).map(|i| ((i * 37) % 20_000) as i16 - 10_000).collect();
        let info = DiscInfo {
            album: "Album".into(),
            artist: "Band".into(),
            year: Some(1999),
            disc: None,
            tracks: vec![("One".into(), "Band".into())],
            release_id: "rel".into(),
        };
        write_flac(&samples, &file, &info, 1, 1, "49HHV7Eb8UKF3aQiNmu1GR8vKTY-").unwrap();
        // Lossless: decoding gives back the very same samples.
        let back: Vec<i16> = crate::decoder::AudioFile::open(&file)
            .unwrap()
            .map(|x| (x * 32768.0).round() as i16)
            .collect();
        assert_eq!(back, samples);
        use lofty::prelude::*;
        let tagged = lofty::read_from_path(&file).unwrap();
        let tag = tagged.primary_tag().unwrap();
        assert_eq!(tag.title().as_deref(), Some("One"));
        assert_eq!(tag.album().as_deref(), Some("Album"));
        assert_eq!(tag.track(), Some(1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn names_a_disc_from_musicbrainz() {
        let v = serde_json::json!({"releases": [{
            "id": "rel", "title": "Album", "date": "1999-05-01",
            "artist-credit": [{"name": "Band"}],
            "media": [
                {"position": 1, "discs": [{"id": "other"}], "tracks": [{"title": "x"}]},
                {"position": 2, "discs": [{"id": "abc"}], "tracks": [
                    {"title": "One"}, {"title": "Two", "artist-credit": [{"name": "Guest"}]}
                ]}
            ]
        }]});
        let d = parse_disc(&v, "abc", 2).unwrap();
        assert_eq!(d.album, "Album");
        assert_eq!(d.year, Some(1999));
        assert_eq!(d.disc, Some(2));
        assert_eq!(d.tracks, vec![("One".into(), "Band".into()), ("Two".into(), "Guest".into())]);
    }
}
