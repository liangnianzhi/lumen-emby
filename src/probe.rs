use crate::models::{MediaFile, StoredStream};
use crate::timeutil::ticks_from_seconds;
use crate::util::mime_for_media;
use serde_json::Value;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

#[derive(Debug, Clone, Default)]
pub struct ProbeOutput {
    pub duration_seconds: Option<f64>,
    pub bitrate: Option<i64>,
    pub streams: Vec<StoredStream>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub width: Option<i64>,
    pub height: Option<i64>,
}

fn as_i64(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
}

fn as_f64(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok())).filter(|n| n.is_finite())
}

fn as_string(v: &Value) -> Option<String> {
    v.as_str().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn parse_rate(v: Option<&Value>) -> Option<f64> {
    let raw = match v? {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    let rate = if let Some((a, b)) = raw.split_once('/') {
        let a: f64 = a.trim().parse().ok()?;
        let b: f64 = b.trim().parse().ok()?;
        if b == 0.0 { 0.0 } else { a / b }
    } else {
        raw.trim().parse::<f64>().ok()?
    };
    if rate.is_finite() && rate > 0.0 { Some(rate) } else { None }
}

/// Convert ffprobe JSON (-show_format -show_streams) into our compact persisted model.
pub fn parse_probe_json(root: &Value) -> ProbeOutput {
    let mut out = ProbeOutput::default();
    if let Some(format) = root.get("format") {
        out.duration_seconds = format.get("duration").and_then(as_f64);
        out.bitrate = format.get("bit_rate").and_then(as_i64);
    }
    let mut max_stream_duration = 0.0f64;
    if let Some(streams) = root.get("streams").and_then(|v| v.as_array()) {
        for s in streams {
            let codec_type = s.get("codec_type").and_then(as_string).unwrap_or_default();
            let stream_type = match codec_type.as_str() {
                "video" => "Video",
                "audio" => "Audio",
                "subtitle" => "Subtitle",
                _ => continue,
            };
            // Cover art attached to audio files appears as a video stream; skip tiny embedded pictures.
            if stream_type == "Video" && s.get("disposition").and_then(|d| d.get("attached_pic")).and_then(as_i64).unwrap_or(0) == 1 {
                continue;
            }
            let tags = s.get("tags");
            let disposition = s.get("disposition");
            let stream = StoredStream {
                index: s.get("index").and_then(as_i64).unwrap_or(out.streams.len() as i64),
                stream_type: stream_type.to_string(),
                codec: s.get("codec_name").and_then(as_string),
                codec_tag: s.get("codec_tag_string").and_then(as_string),
                language: tags.and_then(|t| t.get("language")).and_then(as_string),
                title: tags.and_then(|t| t.get("title")).and_then(as_string),
                width: s.get("width").and_then(as_i64),
                height: s.get("height").and_then(as_i64),
                bit_rate: s.get("bit_rate").and_then(as_i64),
                channels: s.get("channels").and_then(as_i64),
                sample_rate: s.get("sample_rate").and_then(as_i64),
                channel_layout: s.get("channel_layout").and_then(as_string),
                profile: s.get("profile").and_then(as_string),
                level: s.get("level").and_then(as_f64),
                pixel_format: s.get("pix_fmt").and_then(as_string),
                bit_depth: s.get("bits_per_raw_sample").and_then(as_i64).or_else(|| s.get("bits_per_sample").and_then(as_i64)).filter(|b| *b > 0),
                real_frame_rate: parse_rate(s.get("r_frame_rate")),
                average_frame_rate: parse_rate(s.get("avg_frame_rate")),
                aspect_ratio: s.get("display_aspect_ratio").and_then(as_string),
                is_default: disposition.and_then(|d| d.get("default")).and_then(as_i64).unwrap_or(0) == 1,
                is_forced: disposition.and_then(|d| d.get("forced")).and_then(as_i64).unwrap_or(0) == 1,
            };
            if stream_type == "Video" && out.video_codec.is_none() {
                out.video_codec = stream.codec.clone();
                out.width = stream.width;
                out.height = stream.height;
            } else if stream_type == "Audio" && out.audio_codec.is_none() {
                out.audio_codec = stream.codec.clone();
            }
            if let Some(d) = s.get("duration").and_then(as_f64) {
                if d > max_stream_duration { max_stream_duration = d; }
            }
            out.streams.push(stream);
        }
    }
    if out.duration_seconds.is_none() && max_stream_duration > 0.0 {
        out.duration_seconds = Some(max_stream_duration);
    }
    out
}

pub async fn run_ffprobe(ffprobe: &Path, path: &Path) -> Option<ProbeOutput> {
    let mut cmd = Command::new(ffprobe);
    cmd.arg("-v").arg("error").arg("-print_format").arg("json").arg("-show_format").arg("-show_streams").arg("--").arg(path);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    let result = tokio::time::timeout(Duration::from_secs(45), cmd.output()).await;
    let output = match result {
        Ok(Ok(o)) => o,
        Ok(Err(e)) => { log::warn!("ffprobe failed to start for {}: {e}", path.display()); return None; }
        Err(_) => { log::warn!("ffprobe timed out for {}", path.display()); return None; }
    };
    if !output.status.success() {
        log::warn!("ffprobe rejected {}: {}", path.display(), String::from_utf8_lossy(&output.stderr).chars().take(300).collect::<String>());
        return None;
    }
    let value: Value = match serde_json::from_slice(&output.stdout) {
        Ok(v) => v,
        Err(e) => { log::warn!("ffprobe returned invalid JSON for {}: {e}", path.display()); return None; }
    };
    Some(parse_probe_json(&value))
}

/// Analyze one media file. Without ffprobe the item is still fully playable via direct Range streaming,
/// with unknown technical fields left empty and zero duration (clients fall back gracefully).
pub async fn analyze_media(path: &Path, ffprobe: Option<&Path>, etag: &str) -> MediaFile {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let size = std::fs::metadata(path).map(|m| m.len() as i64).unwrap_or(0);
    let mut media = MediaFile {
        path: crate::util::clean_path(path),
        size_bytes: size,
        container: ext.clone(),
        etag: etag.to_string(),
        ..Default::default()
    };
    if let Some(tool) = ffprobe {
        if let Some(probe) = run_ffprobe(tool, path).await {
            media.duration_ticks = ticks_from_seconds(probe.duration_seconds.unwrap_or(0.0));
            media.bitrate = probe.bitrate;
            media.video_codec = probe.video_codec;
            media.audio_codec = probe.audio_codec;
            media.width = probe.width;
            media.height = probe.height;
            media.streams = probe.streams;
            return media;
        }
    }
    // Heuristics: infer codecs from well-known containers so clients at least see a sensible media source.
    if crate::util::is_video_extension(&ext) {
        media.video_codec = Some(match ext.as_str() {
            "webm" => "vp9".to_string(),
            "ogv" => "theora".to_string(),
            "avi" => "mpeg4".to_string(),
            _ => "h264".to_string(),
        });
    }
    if crate::util::is_audio_extension(&ext) {
        media.audio_codec = Some(match ext.as_str() {
            "mp3" => "mp3".to_string(),
            "flac" => "flac".to_string(),
            "wav" => "pcm_s16le".to_string(),
            "ogg" | "oga" | "opus" => "opus".to_string(),
            "aac" => "aac".to_string(),
            _ => "aac".to_string(),
        });
    }
    media
}

/// The HTTP Content-Type used for direct playback of a stored media file.
pub fn content_type_for_media(media: &MediaFile, fallback_path: &Path) -> &'static str {
    let p = Path::new(&media.path);
    let mime = mime_for_media(if media.path.is_empty() { fallback_path } else { p });
    if mime == "application/octet-stream" { mime_for_media(fallback_path) } else { mime }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_ffprobe_json() {
        let v = json!({
            "format": {"duration": "125.5", "bit_rate": "6000000"},
            "streams": [
                {"index": 0, "codec_type": "video", "codec_name": "h264", "width": 1920, "height": 1080, "pix_fmt": "yuv420p", "r_frame_rate": "24000/1001", "avg_frame_rate": "24000/1001", "bit_rate": "5000000", "profile": "High", "level": 41, "disposition": {"default": 1}},
                {"index": 1, "codec_type": "audio", "codec_name": "aac", "channels": 2, "sample_rate": "48000", "channel_layout": "stereo", "disposition": {"default": 1}, "tags": {"language": "eng", "title": "English"}},
                {"index": 2, "codec_type": "subtitle", "codec_name": "subrip", "disposition": {"default": 0, "forced": 1}, "tags": {"language": "eng"}},
                {"index": 3, "codec_type": "video", "codec_name": "mjpeg", "disposition": {"attached_pic": 1}},
                {"index": 4, "codec_type": "data"}
            ]
        });
        let p = parse_probe_json(&v);
        assert_eq!(p.duration_seconds, Some(125.5));
        assert_eq!(p.bitrate, Some(6_000_000));
        assert_eq!(p.streams.len(), 3);
        assert_eq!(p.video_codec.as_deref(), Some("h264"));
        assert_eq!(p.audio_codec.as_deref(), Some("aac"));
        assert_eq!(p.width, Some(1920));
        assert!((p.streams[0].real_frame_rate.unwrap() - 23.976).abs() < 0.01);
        assert!(p.streams[1].is_default);
        assert!(p.streams[2].is_forced);
        assert_eq!(p.streams[2].stream_type, "Subtitle");
    }
}