//! Best-effort, read-only detection of embedded subtitle tracks. No media bytes are cached,
//! decoded or extracted here. The media probe can therefore skip subtitle-site lookups when a
//! local file already carries a Chinese text subtitle track. Unknown tracks are reported conservatively.
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmbeddedSubtitle {
    pub codec: String,
    pub language: Option<String>,
    pub title: Option<String>,
    pub is_default: bool,
    pub is_forced: bool,
}

/// Inspect a local video container. Return an empty list when unsupported, incomplete or unreadable.
pub fn detect(path: &std::path::Path) -> Vec<EmbeddedSubtitle> {
    let Ok(mut file) = File::open(path) else { return Vec::new(); };
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "mp4" | "m4v" | "mov" | "3gp" | "3g2" => detect_mp4(&mut file),
        "mkv" | "mka" | "webm" => detect_ebml(&mut file),
        _ => Vec::new(),
    }
}

fn read_bytes_at(file: &mut File, pos: u64, len: usize) -> Option<Vec<u8>> {
    file.seek(SeekFrom::Start(pos)).ok()?;
    let mut buf = vec![0u8; len];
    let mut done = 0;
    while done < len {
        match file.read(&mut buf[done..]) { Ok(0) => return None, Ok(n) => done += n, Err(_) => return None }
    }
    Some(buf)
}

fn be32(b: &[u8]) -> u32 { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) }

/// Child boxes inside an ISO BMFF range: (fourcc, payload_start, box_end).
fn boxes(file: &mut File, start: u64, end: u64) -> Vec<([u8; 4], u64, u64)> {
    let mut out = Vec::new();
    let mut pos = start;
    while pos + 8 <= end && out.len() < 4096 {
        let Some(h) = read_bytes_at(file, pos, 8) else { break; };
        let mut size = be32(&h[0..4]) as u64;
        let typ = [h[4], h[5], h[6], h[7]];
        let mut header = 8u64;
        if size == 1 {
            let Some(x) = read_bytes_at(file, pos + 8, 8) else { break; };
            size = u64::from_be_bytes([x[0], x[1], x[2], x[3], x[4], x[5], x[6], x[7]]);
            header = 16;
        } else if size == 0 { size = end.saturating_sub(pos); }
        if size < header || size > end.saturating_sub(pos) { break; }
        out.push((typ, pos + header, pos + size));
        pos += size;
    }
    out
}

fn child_range(file: &mut File, start: u64, end: u64, name: &[u8; 4]) -> Option<(u64, u64)> {
    boxes(file, start, end).into_iter().find(|b| &b.0 == name).map(|b| (b.1, b.2))
}

fn mp4_codec(format: &[u8; 4]) -> &'static str {
    match format {
        b"tx3g" | b"text" => "mov_text",
        b"wvtt" => "vtt",
        b"stpp" | b"ttml" => "ttml",
        b"c608" | b"c708" | b"clcp" => "eia_608",
        b"subp" | b"dvd " => "dvd_subtitle",
        b"sbtl" | b"sub " => "embedded",
        _ => "embedded",
    }
}

fn is_subtitle_format(f: &[u8; 4]) -> bool {
    matches!(f, b"tx3g" | b"text" | b"wvtt" | b"stpp" | b"ttml" | b"c608" | b"c708" | b"clcp" | b"subp" | b"dvd " | b"sbtl" | b"sub ")
}

fn is_subtitle_handler(h: &[u8]) -> bool { matches!(h, b"sbtl" | b"subt" | b"text" | b"clcp" | b"subp") }

fn mp4_language(raw: u16) -> Option<String> {
    if raw == 0 || raw == 0x7fff { return None; }
    let mut out = String::new();
    for shift in [10u16, 5, 0] {
        let c = ((raw >> shift) & 0x1f) as u8;
        if !(1..=26).contains(&c) { return None; }
        out.push((c + 0x60) as char);
    }
    if out == "und" { None } else if out == "zho" { Some("chi".into()) } else { Some(out) }
}

fn detect_mp4(file: &mut File) -> Vec<EmbeddedSubtitle> {
    let mut out = Vec::new();
    let end = file.seek(SeekFrom::End(0)).unwrap_or(0);
    let top = boxes(file, 0, end);
    for moov in top.into_iter().filter(|b| &b.0 == b"moov") {
        for trak in boxes(file, moov.1, moov.2).into_iter().filter(|b| &b.0 == b"trak") {
            let Some((mdia_s, mdia_e)) = child_range(file, trak.1, trak.2, b"mdia") else { continue; };
            let Some((hdlr_s, hdlr_e)) = child_range(file, mdia_s, mdia_e, b"hdlr") else { continue; };
            let Some(h) = read_bytes_at(file, hdlr_s, 12.min((hdlr_e - hdlr_s) as usize)) else { continue; };
            if h.len() < 12 { continue; }
            let handler = [h[8], h[9], h[10], h[11]];
            let mut format = None;
            if let Some((minf_s, minf_e)) = child_range(file, mdia_s, mdia_e, b"minf") {
                if let Some((stbl_s, stbl_e)) = child_range(file, minf_s, minf_e, b"stbl") {
                    if let Some((stsd_s, _)) = child_range(file, stbl_s, stbl_e, b"stsd") {
                        if let Some(v) = read_bytes_at(file, stsd_s, 16) {
                            if v.len() == 16 { format = Some([v[12], v[13], v[14], v[15]]); }
                        }
                    }
                }
            }
            let fmt = format.unwrap_or(*b"sbtl");
            if !is_subtitle_handler(&handler) && !format.map(|f| is_subtitle_format(&f)).unwrap_or(false) { continue; }
            // A text/image codec format is only meaningful on a subtitle handler. Unknown handlers are skipped.
            if !is_subtitle_handler(&handler) { continue; }
            let language = child_range(file, mdia_s, mdia_e, b"mdhd")
                .and_then(|(s, e)| read_bytes_at(file, s, 34.min((e - s) as usize)))
                .and_then(|v| {
                    let version = *v.first()?;
                    let off = if version == 1 { 32 } else { 20 };
                    if v.len() < off + 2 { return None; }
                    mp4_language(u16::from_be_bytes([v[off], v[off + 1]]))
                });
            out.push(EmbeddedSubtitle { codec: mp4_codec(&fmt).into(), language, title: None, is_default: false, is_forced: false });
        }
    }
    out
}

// ---- EBML / Matroska ----
const ID_SEGMENT: u32 = 0x18538067;
const ID_TRACKS: u32 = 0x1654ae6b;
const ID_TRACK_ENTRY: u32 = 0xae;
const ID_CLUSTER: u32 = 0x1f43b675;

fn read_id<R: Read>(r: &mut R) -> Option<u32> {
    let mut first = [0u8; 1]; r.read_exact(&mut first).ok()?;
    let len = first[0].leading_zeros() as usize + 1;
    if len > 4 { return None; }
    let mut value = first[0] as u32;
    for _ in 1..len { let mut b = [0u8; 1]; r.read_exact(&mut b).ok()?; value = (value << 8) | b[0] as u32; }
    Some(value)
}

/// Returns (value, unknown_size). Unknown-size VINTs are used by streaming Matroska masters.
fn read_size<R: Read>(r: &mut R) -> Option<(u64, bool)> {
    let mut first = [0u8; 1]; r.read_exact(&mut first).ok()?;
    let len = first[0].leading_zeros() as usize + 1;
    if len > 8 { return None; }
    let marker = 1u16 << (8 - len);
    let mut value = (first[0] as u64) & ((marker as u64) - 1);
    for _ in 1..len { let mut b = [0u8; 1]; r.read_exact(&mut b).ok()?; value = (value << 8) | b[0] as u64; }
    let all_ones = if len == 8 { u64::MAX } else { (1u64 << (7 * len)) - 1 };
    Some((value, value == all_ones))
}

fn skip<R: Read + Seek>(r: &mut R, len: u64) -> Option<()> {
    let cur = r.stream_position().ok()?;
    let target = cur.checked_add(len)?;
    let end = r.seek(SeekFrom::End(0)).ok()?;
    if target > end { return None; }
    r.seek(SeekFrom::Start(target)).ok()?; Some(())
}

fn read_uint<R: Read>(r: &mut R, len: usize) -> Option<u64> {
    if len == 0 || len > 8 { return None; }
    let mut v = 0u64;
    for _ in 0..len { let mut b = [0u8; 1]; r.read_exact(&mut b).ok()?; v = (v << 8) | b[0] as u64; }
    Some(v)
}

fn mk_codec(id: &str) -> &'static str {
    let id = id.to_ascii_uppercase();
    if id.starts_with("S_TEXT/UTF8") || id.starts_with("S_TEXT/ASCII") { "subrip" }
    else if id.starts_with("S_TEXT/ASS") || id.starts_with("S_TEXT/SSA") { "ass" }
    else if id.starts_with("S_TEXT/WEBVTT") { "vtt" }
    else if id.starts_with("S_HDMV/PGS") || id.starts_with("S_VOBSUB") || id.starts_with("S_DVBSUB") || id.starts_with("S_IMAGE/BMP") { "dvd_subtitle" }
    else if id.starts_with("S_HDMV/TEXTST") { "hdmv_text_subtitle" }
    else if id.starts_with("S_TEXT/") { "embedded" }
    else { "embedded" }
}

fn mk_language(raw: &str) -> Option<String> {
    let l = raw.trim_matches(0 as char).trim().to_ascii_lowercase();
    if l.is_empty() || l == "und" { None } else if l == "zho" { Some("chi".into()) } else { Some(l) }
}

fn parse_track_entry<R: Read + Seek>(r: &mut R, size: u64) -> Option<EmbeddedSubtitle> {
    let end = r.stream_position().ok()?.checked_add(size)?;
    let mut track_type = 0u64;
    let mut codec_id = String::new();
    let mut language = None;
    let mut title = None;
    let mut is_default = false;
    let mut is_forced = false;
    while r.stream_position().ok()? < end {
        let id = read_id(r)?;
        let (len, unknown) = read_size(r)?;
        if unknown { return None; }
        let next = r.stream_position().ok()?.checked_add(len)?;
        if next > end { return None; }
        match id {
            0x83 => track_type = read_uint(r, len as usize).unwrap_or(0),
            0x86 => { if len <= 128 { let mut b = vec![0u8; len as usize]; r.read_exact(&mut b).ok()?; codec_id = String::from_utf8_lossy(&b).trim_matches(0 as char).to_string(); } },
            0x22b59c => { if len <= 64 { let mut b = vec![0u8; len as usize]; r.read_exact(&mut b).ok()?; language = mk_language(&String::from_utf8_lossy(&b)); } },
            0x536e => { if len <= 512 { let mut b = vec![0u8; len as usize]; r.read_exact(&mut b).ok()?; let t = String::from_utf8_lossy(&b).trim_matches(0 as char).trim().to_string(); if !t.is_empty() { title = Some(t); } } },
            0x88 => is_default = read_uint(r, len as usize).unwrap_or(0) != 0,
            0x55aa => is_forced = read_uint(r, len as usize).unwrap_or(0) != 0,
            _ => {}
        }
        r.seek(SeekFrom::Start(next)).ok()?;
    }
    if track_type == 0x11 && !codec_id.is_empty() {
        Some(EmbeddedSubtitle { codec: mk_codec(&codec_id).into(), language, title, is_default, is_forced })
    } else { None }
}

fn parse_tracks<R: Read + Seek>(r: &mut R, size: u64) -> Vec<EmbeddedSubtitle> {
    let mut out = Vec::new();
    let Ok(start) = r.stream_position() else { return out; };
    let Some(end) = start.checked_add(size) else { return out; };
    while r.stream_position().map(|p| p < end).unwrap_or(false) {
        let Some(id) = read_id(r) else { break; };
        let Some((len, unknown)) = read_size(r) else { break; };
        let Ok(pos) = r.stream_position() else { break; };
        let Some(next) = pos.checked_add(len) else { break; };
        if unknown || next > end { break; }
        if id == ID_TRACK_ENTRY {
            if let Some(t) = parse_track_entry(r, len) { out.push(t); }
        }
        if r.seek(SeekFrom::Start(next)).is_err() { break; }
    }
    out
}

fn detect_ebml(file: &mut File) -> Vec<EmbeddedSubtitle> {
    let mut r = BufReader::new(file);
    let mut found: Option<u64> = None;
    // Locate Tracks in the unencrypted top-level structure. Stop at the first cluster: later tracks are not parsed.
    let Some(id) = read_id(&mut r) else { return Vec::new(); };
    if id != 0x1a45dfa3 { return Vec::new(); }
    let Some((len, unknown)) = read_size(&mut r) else { return Vec::new(); };
    if unknown || skip(&mut r, len).is_none() { return Vec::new(); }
    loop {
        let Some(id) = read_id(&mut r) else { break; };
        let Some((len, unknown)) = read_size(&mut r) else { break; };
        match id {
            ID_SEGMENT => { /* descend into the segment payload */ }
            ID_TRACKS => { if !unknown { found = Some(len); } break; }
            ID_CLUSTER => break,
            _ => { if unknown || skip(&mut r, len).is_none() { break; } }
        }
    }
    found.map(|n| parse_tracks(&mut r, n)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn iso_language_and_codecs() {
        let eng = (5u16 << 10) | (14u16 << 5) | 7;
        assert_eq!(mp4_language(eng).as_deref(), Some("eng"));
        assert_eq!(mp4_language(0x55c4), None);
        assert_eq!(mp4_codec(b"tx3g"), "mov_text");
        assert_eq!(mp4_codec(b"wvtt"), "vtt");
    }
    #[test]
    fn matroska_codec_and_language() {
        assert_eq!(mk_codec("S_TEXT/UTF8"), "subrip");
        assert_eq!(mk_codec("S_TEXT/ASS"), "ass");
        assert_eq!(mk_codec("S_HDMV/PGS"), "dvd_subtitle");
        assert_eq!(mk_language("zho").as_deref(), Some("chi"));
        assert_eq!(mk_language("und"), None);
    }
    fn box_bytes(name: &[u8; 4], data: &[u8]) -> Vec<u8> { let mut b = ((data.len() + 8) as u32).to_be_bytes().to_vec(); b.extend(name); b.extend(data); b }
    #[test]
    fn detects_embedded_mov_text_in_synthetic_mp4() {
        let mut hdlr = vec![0u8; 24]; hdlr[8..12].copy_from_slice(b"sbtl");
        let hdlr = box_bytes(b"hdlr", &hdlr);
        let mut mdhd = vec![0u8; 32]; mdhd[20..22].copy_from_slice(&0x15c7u16.to_be_bytes());
        let mdhd = box_bytes(b"mdhd", &mdhd);
        let mut stsd = vec![0u8; 8]; let mut entry = vec![0u8; 16]; entry[4..8].copy_from_slice(b"tx3g"); entry = box_bytes(b"tx3g", &entry[8..]); stsd.extend(entry);
        let stsd = box_bytes(b"stsd", &stsd);
        let stbl = box_bytes(b"stbl", &stsd); let minf = box_bytes(b"minf", &stbl);
        let mut mdia_body = hdlr; mdia_body.extend(mdhd); mdia_body.extend(minf);
        let mdia = box_bytes(b"mdia", &mdia_body); let trak = box_bytes(b"trak", &mdia); let moov = box_bytes(b"moov", &trak);
        let mut ftyp = b"isom".to_vec(); ftyp.extend([0u8; 4]); let file_bytes = [box_bytes(b"ftyp", &ftyp), moov].concat();
        let mut path = std::env::temp_dir(); path.push(format!("lumen-embedded-{}.mp4", std::process::id())); std::fs::write(&path, file_bytes).unwrap();
        let tracks = detect(&path); let _ = std::fs::remove_file(&path);
        assert_eq!(tracks.len(), 1); assert_eq!(tracks[0].codec, "mov_text"); assert_eq!(tracks[0].language.as_deref(), Some("eng"));
    }
}