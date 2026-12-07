//! SACD disc images (`.iso`, Scarlet Book). An image holds a stereo area, a
//! multichannel area, or both; each area has its own track list. Yorify plays
//! the stereo area, or the multichannel one when there is no stereo area.
//!
//! Layout, in 2048-byte sectors:
//! * sector 510: the master TOC ("SACDMTOC"), with where each area's TOC starts;
//!   sector 511: the album text ("SACDText").
//! * each area TOC ("TWOCHTOC" / "MULCHTOC"): channel count and frame format
//!   (plain DSD, or DST-compressed), followed by the track list ("SACDTRL1":
//!   first sector and length of each track; "SACDTRL2": start time and length)
//!   and the track text ("SACDTTxt": titles and performers).
//! * audio sectors: a header byte (DST flag, frame-info count, packet count),
//!   2-byte packet infos (frame start flag, data type, length), 3- or 4-byte
//!   frame infos (time code), then the packets. Audio packets make up frames of
//!   1/75 s; plain DSD frames interleave one byte per channel, most significant
//!   bit first, like DSDIFF.
//!
//! Plain DSD plays (and goes out as DoP) directly. DST-compressed areas are
//! unpacked into a DSDIFF file that ffmpeg decodes, so they need ffmpeg.

use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

pub const SECTOR: u64 = 2048;
const MASTER_TOC: u64 = 510;
/// Frames per second, in every area.
pub const FRAME_RATE: u64 = 75;
/// SACD's only sample rate: 64 × 44.1 kHz.
pub const DSD64: u32 = 2_822_400;

#[derive(Debug, Clone, Default)]
pub struct Disc {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub year: Option<i64>,
    pub areas: Vec<Area>,
}

#[derive(Debug, Clone)]
pub struct Area {
    pub multichannel: bool,
    pub channels: u16,
    pub dst: bool,
    pub rate: u32,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Default)]
pub struct Track {
    /// First sector and number of sectors.
    pub start: u64,
    pub sectors: u64,
    /// Length in frames (1/75 s).
    pub frames: u64,
    pub title: Option<String>,
    pub performer: Option<String>,
}

impl Disc {
    /// The area Yorify plays: stereo when there is one.
    pub fn main_area(&self) -> Option<(usize, &Area)> {
        self.areas
            .iter()
            .enumerate()
            .find(|(_, a)| !a.multichannel)
            .or_else(|| self.areas.iter().enumerate().next())
    }
}

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_be_bytes([b[i], b[i + 1]])
}
fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

fn read_sector(f: &mut File, lsn: u64) -> std::io::Result<Vec<u8>> {
    let mut s = vec![0u8; SECTOR as usize];
    f.seek(SeekFrom::Start(lsn * SECTOR))?;
    f.read_exact(&mut s)?;
    Ok(s)
}

/// A text from a text sector: NUL-terminated, in UTF-8 or a legacy code page.
fn text_at(b: &[u8], at: usize) -> Option<String> {
    if at == 0 || at >= b.len() {
        return None;
    }
    let end = b[at..].iter().position(|&c| c == 0).map(|e| at + e).unwrap_or(b.len());
    let raw = &b[at..end];
    let s = crate::lyrics::decode(raw).trim().to_string();
    (!s.is_empty() && s.chars().all(|c| !c.is_control())).then_some(s)
}

/// Time code (minutes, seconds, frames) as frames.
fn time_code(b: &[u8], i: usize) -> u64 {
    (b[i] as u64 * 60 + b[i + 1] as u64) * FRAME_RATE + b[i + 2] as u64
}

/// Reads the image's areas, tracks and texts.
pub fn read(path: &Path) -> Result<Disc, String> {
    let mut f = File::open(path).map_err(|e| e.to_string())?;
    let master = read_sector(&mut f, MASTER_TOC).map_err(|_| "not an SACD image".to_string())?;
    if &master[..8] != b"SACDMTOC" {
        return Err("not an SACD image".into());
    }
    let mut disc = Disc::default();
    let year = u16_at(&master, 120) as i64;
    if (1990..=2100).contains(&year) {
        disc.year = Some(year);
    }
    if let Ok(text) = read_sector(&mut f, MASTER_TOC + 1) {
        if &text[..8] == b"SACDText" {
            disc.title = text_at(&text, u16_at(&text, 16) as usize);
            disc.artist = text_at(&text, u16_at(&text, 18) as usize);
        }
    }
    // Where the master TOC says the areas are; if that doesn't hold, look for them.
    let mut starts: Vec<u64> = [64usize, 72]
        .iter()
        .map(|&i| u32_at(&master, i) as u64)
        .filter(|&l| l > MASTER_TOC)
        .collect();
    let found = |f: &mut File, l: u64| {
        read_sector(f, l)
            .map(|s| &s[..8] == b"TWOCHTOC" || &s[..8] == b"MULCHTOC")
            .unwrap_or(false)
    };
    starts.retain(|&l| found(&mut f, l));
    if starts.is_empty() {
        starts = (MASTER_TOC + 1..MASTER_TOC + 4096).filter(|&l| found(&mut f, l)).collect();
    }
    for lsn in starts {
        if let Some(a) = read_area(&mut f, lsn) {
            // Each area TOC is stored twice; keep one of each kind.
            if !disc.areas.iter().any(|x| x.multichannel == a.multichannel) {
                disc.areas.push(a);
            }
        }
    }
    if disc.areas.is_empty() {
        return Err("this SACD image has no audio areas".into());
    }
    Ok(disc)
}

fn read_area(f: &mut File, lsn: u64) -> Option<Area> {
    let s = read_sector(f, lsn).ok()?;
    let multichannel = match &s[..8] {
        b"TWOCHTOC" => false,
        b"MULCHTOC" => true,
        _ => return None,
    };
    let size = match u16_at(&s, 10) as u64 {
        n @ 1..=64 => n,
        _ => 32,
    };
    let channels = match s[32] {
        n @ 1..=6 => n as u16,
        _ if multichannel => 6,
        _ => 2,
    };
    let rate = match s[20] {
        8 => DSD64 * 2,
        _ => DSD64,
    };
    let mut area = Area { multichannel, channels, dst: s[21] & 0x0f == 0, rate, tracks: vec![] };
    let mut times: Vec<u64> = vec![];
    let mut text: Option<Vec<u8>> = None;
    for l in lsn + 1..lsn + size {
        let Ok(t) = read_sector(f, l) else { break };
        match &t[..8] {
            b"SACDTRL1" => {
                for i in 0..255 {
                    let (start, len) = (u32_at(&t, 8 + 4 * i) as u64, u32_at(&t, 8 + 1020 + 4 * i) as u64);
                    if start == 0 || len == 0 {
                        break;
                    }
                    area.tracks.push(Track { start, sectors: len, ..Default::default() });
                }
            }
            b"SACDTRL2" => times = (0..255).map(|i| time_code(&t, 8 + 1020 + 4 * i)).collect(),
            b"SACDTTxt" => {
                // The text can run on into the next sectors of the TOC.
                let mut all = t.clone();
                for m in l + 1..lsn + size {
                    match read_sector(f, m) {
                        Ok(more) if &more[..4] != b"SACD" => all.extend(more),
                        _ => break,
                    }
                }
                text = Some(all);
            }
            _ => {}
        }
    }
    let frame_bytes = (area.rate as u64 / FRAME_RATE / 8) * area.channels as u64;
    for (i, tr) in area.tracks.iter_mut().enumerate() {
        tr.frames = match times.get(i) {
            Some(&n) if n > 0 => n,
            // No time list: plain DSD fills sectors almost completely.
            _ => tr.sectors * SECTOR / frame_bytes.max(1),
        };
        if let Some(t) = &text {
            let at = u16_at(t, 8 + 2 * i) as usize;
            if at > 0 {
                let (title, performer) = track_text(t, at);
                tr.title = title;
                tr.performer = performer;
            }
        }
    }
    (!area.tracks.is_empty()).then_some(area)
}

/// A track's text items: a count, then (type, padding, NUL-terminated text) each.
fn track_text(b: &[u8], at: usize) -> (Option<String>, Option<String>) {
    let (mut title, mut performer) = (None, None);
    if at + 4 > b.len() {
        return (None, None);
    }
    let count = b[at] as usize;
    let mut p = at + 4;
    for _ in 0..count.min(16) {
        if p + 2 >= b.len() {
            break;
        }
        let kind = b[p];
        p += 2;
        let end = b[p..].iter().position(|&c| c == 0).map(|e| p + e).unwrap_or(b.len());
        let value = text_at(b, p);
        match kind {
            1 => title = title.or(value),
            2 => performer = performer.or(value),
            _ => {}
        }
        p = end;
        while p < b.len() && b[p] == 0 {
            p += 1;
        }
    }
    (title, performer)
}

/// Images already read, so playing a track doesn't parse the disc again.
pub fn disc(path: &str) -> Result<Arc<Disc>, String> {
    static CACHE: OnceLock<parking_lot::Mutex<HashMap<String, (i64, Arc<Disc>)>>> = OnceLock::new();
    let stamp = std::fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let cache = CACHE.get_or_init(Default::default);
    if let Some((s, d)) = cache.lock().get(path) {
        if *s == stamp {
            return Ok(d.clone());
        }
    }
    let d = Arc::new(read(Path::new(path))?);
    let mut c = cache.lock();
    if c.len() > 32 {
        c.clear();
    }
    c.insert(path.to_string(), (stamp, d.clone()));
    Ok(d)
}

/// The track a path points to (`disc.iso#sacd:2/3` → stereo area, track 3).
pub fn track(file: &str, area: char, n: usize) -> Result<(Arc<Disc>, usize, usize), String> {
    let disc = disc(file)?;
    let index = disc
        .areas
        .iter()
        .position(|a| a.multichannel == (area == 'm'))
        .ok_or("this SACD area is missing")?;
    if n == 0 || n > disc.areas[index].tracks.len() {
        return Err("this SACD track is missing".into());
    }
    Ok((disc, index, n - 1))
}

/// Reads a track's frames from its audio sectors.
pub struct Frames {
    file: BufReader<File>,
    lsn: u64,
    start: u64,
    end: u64,
    cur: Vec<u8>,
    cur_tc: Option<u64>,
    started: bool,
    ready: VecDeque<(Option<u64>, Vec<u8>)>,
}

impl Frames {
    pub fn open(file: &str, t: &Track) -> Result<Self, String> {
        let f = File::open(file).map_err(|e| e.to_string())?;
        let mut r = Frames {
            file: BufReader::with_capacity(64 * 1024, f),
            lsn: t.start,
            start: t.start,
            end: t.start + t.sectors,
            cur: vec![],
            cur_tc: None,
            started: false,
            ready: VecDeque::new(),
        };
        r.goto(t.start)?;
        Ok(r)
    }

    /// Moves to a sector of the track; reading starts at the next frame that begins there.
    pub fn goto(&mut self, lsn: u64) -> Result<(), String> {
        let lsn = lsn.clamp(self.start, self.end);
        self.file.seek(SeekFrom::Start(lsn * SECTOR)).map_err(|e| e.to_string())?;
        self.lsn = lsn;
        self.cur.clear();
        self.cur_tc = None;
        self.started = false;
        self.ready.clear();
        Ok(())
    }

    pub fn sectors(&self) -> (u64, u64) {
        (self.start, self.end)
    }

    /// The next whole frame, with its time code when the disc gives one.
    pub fn next_frame(&mut self) -> Option<(Option<u64>, Vec<u8>)> {
        loop {
            if let Some(f) = self.ready.pop_front() {
                return Some(f);
            }
            if self.lsn >= self.end {
                if self.started && !self.cur.is_empty() {
                    self.started = false;
                    return Some((self.cur_tc.take(), std::mem::take(&mut self.cur)));
                }
                return None;
            }
            let mut s = [0u8; SECTOR as usize];
            if self.file.read_exact(&mut s).is_err() {
                self.lsn = self.end;
                continue;
            }
            self.lsn += 1;
            self.parse(&s);
        }
    }

    fn parse(&mut self, s: &[u8]) {
        let h = s[0];
        let dst = h & 0x80 != 0;
        let infos = ((h >> 3) & 7) as usize;
        let packets = (h & 7) as usize;
        let mut p = 1;
        let mut list = Vec::with_capacity(packets);
        for _ in 0..packets {
            let v = u16_at(s, p);
            list.push((v & 0x8000 != 0, (v >> 11) & 7, (v & 0x7ff) as usize));
            p += 2;
        }
        let info_len = if dst { 4 } else { 3 };
        let mut codes: VecDeque<u64> = VecDeque::new();
        for _ in 0..infos {
            if p + 3 > s.len() {
                return;
            }
            codes.push_back(time_code(s, p));
            p += info_len;
        }
        for (frame_start, kind, len) in list {
            if p + len > s.len() {
                return;
            }
            if kind == 2 {
                if frame_start {
                    if self.started && !self.cur.is_empty() {
                        let tc = self.cur_tc.take();
                        self.ready.push_back((tc, std::mem::take(&mut self.cur)));
                    }
                    self.started = true;
                    self.cur_tc = codes.pop_front();
                }
                if self.started {
                    self.cur.extend_from_slice(&s[p..p + len]);
                }
            }
            p += len;
        }
    }
}

/// Unpacks a DST-compressed track into a DSDIFF file for ffmpeg (cached).
pub fn dst_to_dff(file: &str, area: &Area, t: &Track) -> Result<PathBuf, String> {
    let key = crate::container::cache_key(&format!("{file}|{}|{}", t.start, t.sectors));
    let out = crate::container::cache_dir().join(format!("{key:016x}.dff"));
    if out.is_file() {
        return Ok(out);
    }
    let mut frames = Frames::open(file, t)?;
    let mut body: Vec<u8> = vec![];
    let mut count = 0u32;
    while let Some((_, data)) = frames.next_frame() {
        body.extend_from_slice(b"DSTF");
        body.extend_from_slice(&(data.len() as u64).to_be_bytes());
        body.extend_from_slice(&data);
        if data.len() % 2 == 1 {
            body.push(0);
        }
        count += 1;
    }
    if count == 0 {
        return Err("this SACD track has no audio".into());
    }
    let bytes = dff(area, Some(count), &body);
    crate::container::store(&out, &bytes)?;
    Ok(out)
}

/// A DSDIFF file around `sound`: DST frames (with `frames`) or plain DSD.
pub fn dff(area: &Area, frames: Option<u32>, sound: &[u8]) -> Vec<u8> {
    fn chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut c = id.to_vec();
        c.extend_from_slice(&(body.len() as u64).to_be_bytes());
        c.extend_from_slice(body);
        if body.len() % 2 == 1 {
            c.push(0);
        }
        c
    }
    let names: &[&[u8; 4]] = match area.channels {
        2 => &[b"SLFT", b"SRGT"],
        5 => &[b"MLFT", b"MRGT", b"C   ", b"LS  ", b"RS  "],
        6 => &[b"MLFT", b"MRGT", b"C   ", b"LFE ", b"LS  ", b"RS  "],
        _ => &[b"C   ", b"MLFT", b"MRGT", b"LS  ", b"RS  ", b"LFE "],
    };
    let mut chnl = (area.channels).to_be_bytes().to_vec();
    for i in 0..area.channels as usize {
        chnl.extend_from_slice(names.get(i).copied().unwrap_or(b"C   "));
    }
    let cmpr = match frames {
        Some(_) => [b"DST ".as_slice(), &[11], b"DST Encoded"].concat(),
        None => [b"DSD ".as_slice(), &[14], b"not compressed"].concat(),
    };
    let mut prop = b"SND ".to_vec();
    prop.extend(chunk(b"FS  ", &area.rate.to_be_bytes()));
    prop.extend(chunk(b"CHNL", &chnl));
    prop.extend(chunk(b"CMPR", &cmpr));
    let mut form = b"DSD ".to_vec();
    form.extend(chunk(b"FVER", &0x0105_0000u32.to_be_bytes()));
    form.extend(chunk(b"PROP", &prop));
    match frames {
        Some(n) => {
            let mut dst = chunk(b"FRTE", &[n.to_be_bytes().as_slice(), &(FRAME_RATE as u16).to_be_bytes()].concat());
            dst.extend_from_slice(sound);
            form.extend(chunk(b"DST ", &dst));
        }
        None => form.extend(chunk(b"DSD ", sound)),
    }
    chunk(b"FRM8", &form)
}

/// Writes a small SACD image with plain DSD, for tests: one stereo area whose
/// tracks are given as (title, frames of interleaved DSD bytes).
#[doc(hidden)]
pub fn write_test_image(out: &Path, album: &str, artist: &str, tracks: &[(&str, Vec<Vec<u8>>)]) -> std::io::Result<()> {
    let mut img = vec![0u8; 600 * SECTOR as usize];
    let put = |img: &mut Vec<u8>, lsn: usize, at: usize, b: &[u8]| {
        let o = lsn * SECTOR as usize + at;
        if img.len() < o + b.len() {
            img.resize((o + b.len()).div_ceil(SECTOR as usize) * SECTOR as usize, 0);
        }
        img[o..o + b.len()].copy_from_slice(b);
    };
    put(&mut img, 510, 0, b"SACDMTOC");
    put(&mut img, 510, 64, &540u32.to_be_bytes());
    put(&mut img, 510, 120, &2004u16.to_be_bytes());
    put(&mut img, 511, 0, b"SACDText");
    put(&mut img, 511, 16, &64u16.to_be_bytes());
    put(&mut img, 511, 18, &128u16.to_be_bytes());
    put(&mut img, 511, 64, album.as_bytes());
    put(&mut img, 511, 128, artist.as_bytes());
    put(&mut img, 540, 0, b"TWOCHTOC");
    put(&mut img, 540, 10, &5u16.to_be_bytes());
    put(&mut img, 540, 20, &[4, 2]);
    put(&mut img, 540, 32, &[2]);
    put(&mut img, 541, 0, b"SACDTRL1");
    put(&mut img, 542, 0, b"SACDTRL2");
    put(&mut img, 543, 0, b"SACDTTxt");
    // Track texts after the offset table.
    let mut at = 8 + 2 * 255 + 2;
    for (i, (title, _)) in tracks.iter().enumerate() {
        put(&mut img, 543, 8 + 2 * i, &(at as u16).to_be_bytes());
        put(&mut img, 543, at, &[1, 0, 0, 0, 1, 0x20]);
        put(&mut img, 543, at + 6, title.as_bytes());
        at += (6 + title.len() + 1).div_ceil(4) * 4;
    }
    // Audio: frames packed into sectors, starting at sector 600.
    let mut lsn = 600usize;
    let mut tc = 0u64;
    for (i, (_, frames)) in tracks.iter().enumerate() {
        let first = lsn;
        let mut queue: VecDeque<(bool, &[u8], Option<u64>)> = VecDeque::new();
        for f in frames {
            queue.push_back((true, f.as_slice(), Some(tc)));
            tc += 1;
        }
        let track_frames = frames.len() as u64;
        while !queue.is_empty() {
            let mut packets: Vec<(bool, Vec<u8>)> = vec![];
            let mut codes: Vec<u64> = vec![];
            let mut used = 1;
            while packets.len() < 7 {
                let Some((start, data, code)) = queue.pop_front() else { break };
                let overhead = 2 + if start { 3 } else { 0 };
                if start && codes.len() == 7 {
                    queue.push_front((start, data, code));
                    break;
                }
                let room = (SECTOR as usize).saturating_sub(used + overhead).min(2047);
                if room == 0 {
                    queue.push_front((start, data, code));
                    break;
                }
                let n = room.min(data.len());
                packets.push((start, data[..n].to_vec()));
                if start {
                    codes.push(code.unwrap_or(0));
                }
                used += overhead + n;
                if n < data.len() {
                    queue.push_front((false, &data[n..], None));
                }
            }
            let mut s = vec![0u8; SECTOR as usize];
            s[0] = ((codes.len() as u8) << 3) | packets.len() as u8;
            let mut p = 1;
            for (start, d) in &packets {
                let v = ((*start as u16) << 15) | (2 << 11) | d.len() as u16;
                s[p..p + 2].copy_from_slice(&v.to_be_bytes());
                p += 2;
            }
            for c in &codes {
                s[p] = (c / FRAME_RATE / 60) as u8;
                s[p + 1] = (c / FRAME_RATE % 60) as u8;
                s[p + 2] = (c % FRAME_RATE) as u8;
                p += 3;
            }
            for (_, d) in &packets {
                s[p..p + d.len()].copy_from_slice(d);
                p += d.len();
            }
            put(&mut img, lsn, 0, &s);
            lsn += 1;
        }
        put(&mut img, 541, 8 + 4 * i, &(first as u32).to_be_bytes());
        put(&mut img, 541, 8 + 1020 + 4 * i, &((lsn - first) as u32).to_be_bytes());
        let start_tc = tc - track_frames;
        let code = |c: u64| [(c / FRAME_RATE / 60) as u8, (c / FRAME_RATE % 60) as u8, (c % FRAME_RATE) as u8, 0];
        put(&mut img, 542, 8 + 4 * i, &code(start_tc));
        put(&mut img, 542, 8 + 1020 + 4 * i, &code(track_frames));
    }
    std::fs::File::create(out)?.write_all(&img)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frames(n: usize, value: u8) -> Vec<Vec<u8>> {
        (0..n).map(|i| vec![value ^ (i as u8); 4704 * 2]).collect()
    }

    #[test]
    fn reads_a_written_image() {
        let dir = std::env::temp_dir().join(format!("yorify-sacd-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let iso = dir.join("disc.iso");
        write_test_image(&iso, "Kind of Blue", "Miles Davis", &[("So What", frames(10, 0x69)), ("Blue in Green", frames(7, 0x96))]).unwrap();
        let disc = read(&iso).unwrap();
        assert_eq!(disc.title.as_deref(), Some("Kind of Blue"));
        assert_eq!(disc.artist.as_deref(), Some("Miles Davis"));
        assert_eq!(disc.year, Some(2004));
        let (_, area) = disc.main_area().unwrap();
        assert_eq!((area.channels, area.dst, area.tracks.len()), (2, false, 2));
        assert_eq!(area.tracks[1].title.as_deref(), Some("Blue in Green"));
        assert_eq!((area.tracks[0].frames, area.tracks[1].frames), (10, 7));
        // The frames come back whole and in order, with their time codes.
        let mut r = Frames::open(iso.to_str().unwrap(), &area.tracks[1]).unwrap();
        let mut got = vec![];
        while let Some((tc, f)) = r.next_frame() {
            assert_eq!(f.len(), 9408);
            got.push((tc, f[0]));
        }
        assert_eq!(got.len(), 7);
        assert_eq!(got[0], (Some(10), 0x96));
        assert_eq!(got[6], (Some(16), 0x96 ^ 6));
        std::fs::remove_dir_all(dir).ok();
    }
}
