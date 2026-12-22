//! Pure-Rust lightweight container inspection. No external media tools are launched.
use crate::models::{MediaFile, StoredStream};
use crate::timeutil::ticks_from_seconds;
use crate::util::{is_audio_extension, is_video_extension};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProbeOutput {
    pub duration_seconds: Option<f64>,
    pub sample_rate: Option<i64>,
    pub channels: Option<i64>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub audio_sample_rate: Option<i64>,
    pub audio_channels: Option<i64>,
}

fn read_at(file: &mut File, offset: u64, len: usize) -> Option<Vec<u8>> {
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut buf = vec![0u8; len];
    file.read_exact(&mut buf).ok()?;
    Some(buf)
}

fn be32(b: &[u8], at: usize) -> Option<u64> { Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?) as u64) }

/// Locate an ISO-BMFF box along a simple container path such as [moov, mvhd].
fn find_box(file: &mut File, mut start: u64, end: u64, path: &[&[u8; 4]]) -> Option<(u64, u64)> {
    let wanted = *path.first()?;
    let mut hops = 0u32;
    while start + 8 <= end && hops < 100_000 {
        hops += 1;
        let head = read_at(file, start, 16)?;
        let mut size = be32(&head, 0)?;
        let mut header = 8u64;
        if size == 1 { size = u64::from_be_bytes(head.get(8..16)?.try_into().ok()?); header = 16; }
        else if size == 0 { size = end.saturating_sub(start); }
        if size < header || start.checked_add(size)? > end { return None; }
        if &head[4..8] == wanted {
            let payload = start + header;
            if path.len() == 1 { return Some((payload, size - header)); }
            return find_box(file, payload, start + size, &path[1..]);
        }
        start += size;
    }
    None
}

fn mp4_duration(file: &mut File) -> Option<f64> {
    let end = file.metadata().ok()?.len();
    let (at, len) = find_box(file, 0, end, &[b"moov", b"mvhd"])?;
    let p = read_at(file, at, len.min(32) as usize)?;
    let (scale, duration) = match p.first()? {
        0 => (be32(&p, 12)?, be32(&p, 16)?),
        1 => (be32(&p, 20)?, u64::from_be_bytes(p.get(24..32)?.try_into().ok()?)),
        _ => return None,
    };
    if scale == 0 || duration == 0 || duration == u64::MAX { return None; }
    let secs = duration as f64 / scale as f64;
    (secs.is_finite() && secs > 0.0 && secs < 1.0e10).then_some(secs)
}

fn box_children(file: &mut File, mut start: u64, end: u64) -> Vec<( [u8; 4], u64, u64 )> {
    let mut out = Vec::new();
    for _ in 0..4096 {
        if start + 8 > end { break; }
        let Some(head) = read_at(file, start, 16) else { break; };
        let mut size = be32(&head, 0).unwrap_or(0);
        let mut header = 8u64;
        if size == 1 { size = u64::from_be_bytes(head[8..16].try_into().unwrap_or([0; 8])); header = 16; }
        else if size == 0 { size = end.saturating_sub(start); }
        if size < header || start.checked_add(size).map(|e| e > end).unwrap_or(true) { break; }
        let kind = [head[4], head[5], head[6], head[7]];
        out.push((kind, start + header, start + size));
        start += size;
    }
    out
}

fn video_codec_for(format: &[u8; 4]) -> Option<&'static str> {
    match format { b"avc1" | b"avc3" => Some("h264"), b"hvc1" | b"hev1" => Some("hevc"), b"vp09" => Some("vp9"), b"av01" => Some("av1"), b"mp4v" => Some("mpeg4"), _ => None }
}

fn audio_codec_for(format: &[u8; 4]) -> Option<&'static str> {
    match format { b"mp4a" => Some("aac"), b"ac-3" => Some("ac3"), b"ec-3" => Some("eac3"), b"Opus" => Some("opus"), b"fLaC" => Some("flac"), b"alac" => Some("alac"), _ => None }
}

/// Read codec and basic geometry from the sample description of each MP4 track.
fn mp4_info(file: &mut File) -> Option<ProbeOutput> {
    let end = file.metadata().ok()?.len();
    let (moov_at, moov_len) = find_box(file, 0, end, &[b"moov"])?;
    let mut out = ProbeOutput { duration_seconds: mp4_duration(file), ..Default::default() };
    for (kind, trak_at, trak_end) in box_children(file, moov_at, moov_at + moov_len) {
        if &kind != b"trak" { continue; }
        let Some((hdlr_at, hdlr_len)) = find_box(file, trak_at, trak_end, &[b"mdia", b"hdlr"]) else { continue; };
        let Some(handler) = read_at(file, hdlr_at, hdlr_len.min(12) as usize) else { continue; };
        if handler.len() < 12 { continue; }
        let is_video = &handler[8..12] == b"vide";
        let is_audio = &handler[8..12] == b"soun";
        if !is_video && !is_audio { continue; }
        if is_video && out.video_codec.is_some() { continue; }
        if is_audio && out.audio_codec.is_some() { continue; }
        let Some((stsd_at, stsd_len)) = find_box(file, trak_at, trak_end, &[b"mdia", b"minf", b"stbl", b"stsd"]) else { continue; };
        let Some(entry) = read_at(file, stsd_at, stsd_len.min(160) as usize) else { continue; };
        if entry.len() < 16 || be32(&entry, 4).unwrap_or(0) == 0 { continue; }
        let format = [entry[12], entry[13], entry[14], entry[15]];
        if is_video {
            if entry.len() >= 44 {
                // stsd payload = FullBox(4) + entry_count(4), then VisualSampleEntry: width/height at entry offsets 40/42.
                let width = u16::from_be_bytes([entry[40], entry[41]]) as i64;
                let height = u16::from_be_bytes([entry[42], entry[43]]) as i64;
                if width > 0 && height > 0 { out.width = Some(width); out.height = Some(height); }
            }
            out.video_codec = Some(video_codec_for(&format).unwrap_or("unknown").to_string());
        } else {
            // AudioSampleEntry v0: channel count and 16.16 fixed-point sample rate follow the 16-byte entry header.
            let version = entry.get(24..26).map(|v| u16::from_be_bytes([v[0], v[1]])).unwrap_or(0);
            if version == 0 && entry.len() >= 44 {
                let channels = u16::from_be_bytes([entry[32], entry[33]]) as i64;
                let rate = (u32::from_be_bytes([entry[40], entry[41], entry[42], entry[43]]) >> 16) as i64;
                if channels > 0 { out.audio_channels = Some(channels); }
                if rate > 0 { out.audio_sample_rate = Some(rate); }
            }
            out.audio_codec = Some(audio_codec_for(&format).unwrap_or("unknown").to_string());
        }
    }
    if out.duration_seconds.is_none() && out.video_codec.is_none() && out.audio_codec.is_none() { return None; }
    Some(out)
}

fn wav_info(file: &mut File) -> Option<ProbeOutput> {
    let end = file.metadata().ok()?.len();
    if end < 12 || &read_at(file, 0, 12)?[..4] != b"RIFF" { return None; }
    let mut out = ProbeOutput::default();
    let mut at = 12u64;
    let mut byte_rate = 0u64;
    let mut data_size = 0u64;
    for _ in 0..64 {
        if at + 8 > end { break; }
        let h = read_at(file, at, 8)?;
        let size = be32(&h, 4)?;
        match &h[..4] {
            b"fmt " if size >= 16 => {
                let p = read_at(file, at + 8, 16)?;
                out.channels = Some(u16::from_le_bytes([p[2], p[3]]) as i64);
                out.sample_rate = Some(u32::from_le_bytes([p[4], p[5], p[6], p[7]]) as i64);
                byte_rate = u32::from_le_bytes([p[8], p[9], p[10], p[11]]) as u64;
            }
            b"data" => { data_size = size.min(end.saturating_sub(at + 8)); break; }
            _ => {}
        }
        at = at.checked_add(8 + size + (size & 1))?;
    }
    if byte_rate > 0 && data_size > 0 { out.duration_seconds = Some(data_size as f64 / byte_rate as f64); Some(out) } else { None }
}

fn flac_info(file: &mut File) -> Option<ProbeOutput> {
    if read_at(file, 0, 4)? != b"fLaC" { return None; }
    let h = read_at(file, 4, 4)?;
    if h[0] & 0x7f != 0 || h[1..4] != [0, 0, 34] { return None; }
    let p = read_at(file, 8, 18)?;
    let sample_rate = ((p[10] as u64) << 12) | ((p[11] as u64) << 4) | ((p[12] as u64) >> 4);
    let channels = (((p[12] >> 1) & 7) + 1) as i64;
    let total = (((p[13] & 0x0f) as u64) << 32) | ((p[14] as u64) << 24) | ((p[15] as u64) << 16) | ((p[16] as u64) << 8) | p[17] as u64;
    if sample_rate == 0 || total == 0 { return None; }
    Some(ProbeOutput { duration_seconds: Some(total as f64 / sample_rate as f64), sample_rate: Some(sample_rate as i64), channels: Some(channels), ..Default::default() })
}

fn mp3_info(file: &mut File) -> Option<ProbeOutput> {
    let end = file.metadata().ok()?.len();
    let head = read_at(file, 0, 10.min(end as usize))?;
    let mut at = if head.len() == 10 && &head[..3] == b"ID3" {
        10 + (((head[6] as u64 & 0x7f) << 21) | ((head[7] as u64 & 0x7f) << 14) | ((head[8] as u64 & 0x7f) << 7) | (head[9] as u64 & 0x7f))
    } else { 0 };
    let scan_end = (at + 65536).min(end);
    while at + 4 <= scan_end {
        let b = read_at(file, at, 4)?;
        if b[0] == 0xff && b[1] & 0xe0 == 0xe0 {
            let ver = (b[1] >> 3) & 3;
            let layer = (b[1] >> 1) & 3;
            let bi = (b[2] >> 4) as usize;
            let si = ((b[2] >> 2) & 3) as usize;
            if ver != 1 && layer == 1 && bi > 0 && bi < 15 && si < 3 {
                let kbps: u64 = match ver {
                    3 => [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0][bi],
                    2 | 0 => [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160, 0][bi],
                    _ => 0,
                };
                if kbps == 0 { return None; }
                let mut hz = [44100u64, 48000, 32000][si];
                if ver == 2 { hz /= 2; } else if ver == 0 { hz /= 4; }
                let channels = if (b[3] >> 6) == 3 { 1 } else { 2 };
                let audio_bytes = end.saturating_sub(at);
                return Some(ProbeOutput { duration_seconds: Some(audio_bytes as f64 * 8.0 / (kbps as f64 * 1000.0)), sample_rate: Some(hz as i64), channels: Some(channels), ..Default::default() });
            }
        }
        at += 1;
    }
    None
}

/// Best-effort technical hints without launching any helper process.
pub fn inspect_container(path: &Path) -> ProbeOutput {
    let Ok(mut file) = File::open(path) else { return ProbeOutput::default(); };
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "mp4" | "m4v" | "mov" | "m4a" | "m4b" | "3gp" => mp4_info(&mut file).unwrap_or_default(),
        "wav" => wav_info(&mut file).unwrap_or_default(),
        "flac" => flac_info(&mut file).unwrap_or_default(),
        "mp3" => mp3_info(&mut file).unwrap_or_default(),
        _ => ProbeOutput::default(),
    }
}

/// Analyze one media file. Technical fields are best-effort; a file is always direct-playable.
pub async fn analyze_media(path: &Path, etag: &str) -> MediaFile {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let size = std::fs::metadata(path).map(|m| m.len() as i64).unwrap_or(0);
    let mut media = MediaFile { path: crate::util::clean_path(path), size_bytes: size, container: ext.clone(), etag: etag.to_string(), ..Default::default() };
    let info = inspect_container(path);
    media.duration_ticks = ticks_from_seconds(info.duration_seconds.unwrap_or(0.0));
    if media.duration_ticks > 0 { media.bitrate = Some(((size.max(0) as i128 * 8 * 10_000_000) / media.duration_ticks as i128).min(i64::MAX as i128) as i64); }
    if is_video_extension(&ext) {
        let codec = info.video_codec.clone().unwrap_or_else(|| match ext.as_str() { "webm" => "vp9", "ogv" => "theora", "avi" => "mpeg4", _ => "h264" }.to_string());
        media.video_codec = Some(codec.clone());
        media.width = info.width;
        media.height = info.height;
        media.streams.push(StoredStream { index: 0, stream_type: "Video".into(), codec: Some(codec), width: info.width, height: info.height, is_default: true, ..Default::default() });
        if let Some(acodec) = info.audio_codec.clone() {
            let index = media.streams.len() as i64;
            let channels = info.audio_channels.or(Some(2));
            media.audio_codec = Some(acodec.clone());
            media.streams.push(StoredStream { index, stream_type: "Audio".into(), codec: Some(acodec), channels, sample_rate: info.audio_sample_rate, is_default: true, ..Default::default() });
        }
    }
    if is_audio_extension(&ext) {
        let codec = info.audio_codec.clone().unwrap_or_else(|| match ext.as_str() { "mp3" => "mp3", "flac" => "flac", "wav" => "pcm_s16le", "ogg" | "oga" | "opus" => "opus", _ => "aac" }.to_string());
        media.audio_codec = Some(codec.clone());
        let index = media.streams.len() as i64;
        let channels = info.audio_channels.or(info.channels).or(Some(2));
        let sample_rate = info.audio_sample_rate.or(info.sample_rate);
        media.streams.push(StoredStream { index, stream_type: "Audio".into(), codec: Some(codec), channels, sample_rate, is_default: true, ..Default::default() });
    }
    // Detection is read-only and best-effort. Embedded text tracks are advertised as demuxable
    // streams for direct play; they are not extracted or served as external subtitle downloads.
    for sub in crate::embedded::detect(path) {
        let index = media.streams.len() as i64;
        media.streams.push(StoredStream { index, stream_type: "Subtitle".into(), codec: Some(sub.codec), language: sub.language, title: sub.title, is_default: sub.is_default, is_forced: sub.is_forced, ..Default::default() });
    }
    media
}

/// The HTTP Content-Type used for direct playback of a stored media file.
pub fn content_type_for_media(media: &MediaFile, fallback_path: &Path) -> &'static str {
    let p = Path::new(&media.path);
    let mime = crate::util::mime_for_media(if media.path.is_empty() { fallback_path } else { p });
    if mime == "application/octet-stream" { crate::util::mime_for_media(fallback_path) } else { mime }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mp3_header_estimate() {
        // MPEG-1 Layer III, 128 kbps, 44.1 kHz, stereo; one second of bytes after the sync word.
        let mut bytes = vec![0xff, 0xfb, 0x90, 0x00];
        bytes.extend(std::iter::repeat(0u8).take(16000));
        let mut path = std::env::temp_dir(); path.push(format!("lumen-probe-{}.mp3", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        let info = inspect_container(&path);
        let _ = std::fs::remove_file(&path);
        assert!((info.duration_seconds.unwrap() - 1.0).abs() < 0.01);
        assert_eq!(info.sample_rate, Some(44100));
        assert_eq!(info.channels, Some(2));
    }
    #[test]
    fn flac_streaminfo_fields() {
        let mut bytes = b"fLaC".to_vec();
        bytes.extend([0x80, 0x00, 0x00, 34]);
        let mut p = vec![0u8; 18];
        // 48 kHz, stereo, total samples 96000. rate bits occupy p[10..13].
        p[10] = 0x0b; p[11] = 0xb8; p[12] = 0x02; p[13] = 0xf0; p[14] = 0x00; p[15] = 0x01; p[16] = 0x77; p[17] = 0x00;
        bytes.extend(p);
        let mut path = std::env::temp_dir(); path.push(format!("lumen-probe-{}.flac", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        let info = inspect_container(&path);
        let _ = std::fs::remove_file(&path);
        assert_eq!(info.sample_rate, Some(48000));
        assert_eq!(info.channels, Some(2));
        assert!((info.duration_seconds.unwrap() - 2.0).abs() < 0.001);
    }
}