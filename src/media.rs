//! Media delivery: direct-play byte streams, images, subtitles, HLS and playback reporting.
use crate::auth::AuthCtx;
use crate::dto::{media_source_dto, MediaSourceOptions};
use crate::error::{AppError, AppResult};
use crate::items::{ensure_user_access, runtime_of};
use crate::models::{MediaFile, PlaySession, StoredItem};
use crate::params::{ci_get, ci_i64, json_bool, json_get_ci, json_i64, json_str, QueryMap};
use crate::state::AppState;
use crate::timeutil::now_unix;
use crate::transcode::TranscodeOptions;
use crate::util::{content_disposition_attachment, encode_url_component, parse_range, random_hex};
use axum::body::{Body, Bytes};
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, Method, StatusCode};
use axum::response::Response;
use axum::{Extension, Json};
use serde_json::{json, Value};
use std::path::Path as FsPath;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

fn response_builder(status: StatusCode) -> axum::http::response::Builder { Response::builder().status(status) }

async fn serve_direct(state: &AppState, item_id: &str, method: &Method, headers: &HeaderMap, attachment: bool) -> AppResult<Response> {
    let item = state.db.get_item(item_id)?.ok_or_else(|| AppError::NotFound("Item not found".into()))?;
    let media = item.media.as_ref().ok_or_else(|| AppError::NotFound("Item has no playable media".into()))?;
    serve_media_file(&item, media, method, headers, attachment).await
}

async fn serve_media_file(item: &StoredItem, media: &MediaFile, method: &Method, headers: &HeaderMap, attachment: bool) -> AppResult<Response> {
    let path = FsPath::new(&media.path);
    let meta = tokio::fs::metadata(path).await.map_err(|_| AppError::NotFound("Media file is not available on disk".into()))?;
    if !meta.is_file() { return Err(AppError::NotFound("Media path is not a file".into())); }
    let total = meta.len();
    let mime = crate::probe::content_type_for_media(media, path);
    let etag = format!("\"{}\"", media.etag.trim_matches('"'));
    let last_modified = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs());
    if headers.get(header::RANGE).is_none() {
        if let Some(inm) = headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) {
            if inm.split(',').any(|v| v.trim() == etag || v.trim() == "*") {
                return response_builder(StatusCode::NOT_MODIFIED).header(header::ETAG, &etag).body(Body::empty()).map_err(|e| AppError::internal(e.to_string()));
            }
        }
    }
    let range_header = headers.get(header::RANGE).and_then(|v| v.to_str().ok());
    let (status, start, end) = match range_header {
        Some(raw) => match parse_range(raw, total) {
            Ok((s, e)) if s <= e && e < total => (StatusCode::PARTIAL_CONTENT, s, e),
            _ => {
                return response_builder(StatusCode::RANGE_NOT_SATISFIABLE)
                    .header(header::CONTENT_RANGE, format!("bytes */{total}"))
                    .header(header::ACCEPT_RANGES, "bytes")
                    .body(Body::empty()).map_err(|e| AppError::internal(e.to_string()));
            }
        },
        None => (StatusCode::OK, 0, total.saturating_sub(1)),
    };
    let length = if total == 0 { 0 } else { end.saturating_sub(start) + 1 };
    let filename = path.file_name().and_then(|s| s.to_str()).unwrap_or(&item.name);
    let mut builder = response_builder(status)
        .header(header::CONTENT_TYPE, mime)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, length.to_string())
        .header(header::ETAG, &etag)
        .header(header::CACHE_CONTROL, "private, max-age=0, must-revalidate")
        .header("x-content-type-options", "nosniff");
    if status == StatusCode::PARTIAL_CONTENT { builder = builder.header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{total}")); }
    if attachment { builder = builder.header(header::CONTENT_DISPOSITION, content_disposition_attachment(filename)); }
    if let Some(ts) = last_modified { builder = builder.header(header::LAST_MODIFIED, http_date(ts)); }
    if method == Method::HEAD || length == 0 {
        return builder.body(Body::empty()).map_err(|e| AppError::internal(e.to_string()));
    }
    let mut file = tokio::fs::File::open(path).await.map_err(|_| AppError::NotFound("Media file is not available on disk".into()))?;
    if start > 0 { file.seek(std::io::SeekFrom::Start(start)).await?; }
    let limited = file.take(length);
    let stream = ReaderStream::with_capacity(limited, 64 * 1024);
    builder.body(Body::from_stream(stream)).map_err(|e| AppError::internal(e.to_string()))
}

fn http_date(unix_secs: u64) -> String {
    // IMF-fixdate (RFC 7231), implemented without pulling in an HTTP date crate.
    let days = (unix_secs / 86400) as i64;
    let secs = unix_secs % 86400;
    let (h, m, s) = (secs / 3600, (secs % 3600) / 60, secs % 60);
    let names = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    // Howard Hinnant's civil-from-days algorithm; 1970-01-01 was a Thursday.
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if mo <= 2 { y + 1 } else { y };
    let weekday = names[((days + 4).rem_euclid(7)) as usize];
    format!("{weekday}, {d:02} {} {year:04} {h:02}:{m:02}:{s:02} GMT", months[(mo - 1) as usize])
}

/// GET|HEAD /Videos/{Id}/{file} — dispatch stream, master.m3u8 and main.m3u8.
pub async fn video_file(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path((id, file)): Path<(String, String)>, method: Method, headers: HeaderMap, Query(q): Query<QueryMap>) -> AppResult<Response> {
    let lower = file.to_ascii_lowercase();
    if lower == "master.m3u8" { return hls_master(&state, &ctx, &id, &q).await; }
    if lower == "main.m3u8" { return hls_media(&state, &ctx, &id, &q).await; }
    if lower.starts_with("stream") || lower == "universal" { return serve_direct(&state, &id, &method, &headers, false).await; }
    Err(AppError::NotFound("Unknown video delivery route".into()))
}

/// GET|HEAD /Videos/{Id}/{MediaSourceId}/stream.{Container} — client alias where source id equals item id.
pub async fn video_file_alias(State(state): State<Arc<AppState>>, Extension(_ctx): Extension<AuthCtx>, Path((id, _source, file)): Path<(String, String, String)>, method: Method, headers: HeaderMap) -> AppResult<Response> {
    if file.to_ascii_lowercase().starts_with("stream") { serve_direct(&state, &id, &method, &headers, false).await }
    else { Err(AppError::NotFound("Unknown video delivery route".into())) }
}

/// GET|HEAD /Audio/{Id}/{file} — direct-play audio.
pub async fn audio_file(State(state): State<Arc<AppState>>, Extension(_ctx): Extension<AuthCtx>, Path((id, file)): Path<(String, String)>, method: Method, headers: HeaderMap) -> AppResult<Response> {
    let lower = file.to_ascii_lowercase();
    if lower.starts_with("stream") || lower == "universal" { serve_direct(&state, &id, &method, &headers, false).await }
    else { Err(AppError::NotFound("Unknown audio delivery route".into())) }
}

/// GET /Items/{Id}/Download and /Items/{Id}/File — original bytes as an attachment.
pub async fn download_item(State(state): State<Arc<AppState>>, Extension(_ctx): Extension<AuthCtx>, Path(id): Path<String>, method: Method, headers: HeaderMap) -> AppResult<Response> {
    serve_direct(&state, &id, &method, &headers, true).await
}

// ---------------------------- images ----------------------------

fn find_image<'a>(item: &'a StoredItem, image_type: &str, index: i64) -> Option<crate::models::ImageRef> {
    item.images.iter().find(|i| i.image_type.eq_ignore_ascii_case(image_type) && i.index == index).cloned()
}

async fn image_response(image: &crate::models::ImageRef, headers: &HeaderMap, method: &Method) -> AppResult<Response> {
    let etag = format!("\"{}\"", image.tag.trim_matches('"'));
    if let Some(inm) = headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) {
        if inm.split(',').any(|v| v.trim() == etag) {
            return response_builder(StatusCode::NOT_MODIFIED).header(header::ETAG, &etag).body(Body::empty()).map_err(|e| AppError::internal(e.to_string()));
        }
    }
    let path = FsPath::new(&image.path);
    let meta = tokio::fs::metadata(path).await.map_err(|_| AppError::NotFound("Image file is not available".into()))?;
    if !meta.is_file() { return Err(AppError::NotFound("Image file is not available".into())); }
    let mime = crate::util::mime_for_image(path);
    let builder = response_builder(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CONTENT_LENGTH, meta.len().to_string())
        .header(header::ETAG, &etag)
        .header(header::CACHE_CONTROL, "public, max-age=86400")
        .header("x-content-type-options", "nosniff");
    if method == Method::HEAD { return builder.body(Body::empty()).map_err(|e| AppError::internal(e.to_string())); }
    let data = tokio::fs::read(path).await.map_err(|_| AppError::NotFound("Image file is not available".into()))?;
    builder.body(Body::from(data)).map_err(|e| AppError::internal(e.to_string()))
}

async fn serve_image(state: &AppState, id: &str, image_type: &str, index: i64, headers: &HeaderMap, method: &Method) -> AppResult<Response> {
    let item = state.db.get_item(id)?.ok_or_else(|| AppError::NotFound("Item not found".into()))?;
    let mut image = find_image(&item, image_type, index);
    if image.is_none() {
        let parent_id = item.series_id.clone().or_else(|| if item.item_type == "Season" { item.parent_id.clone() } else { None });
        if let Some(pid) = parent_id {
            if let Some(parent) = state.db.get_item(&pid)? { image = find_image(&parent, image_type, index); }
        }
    }
    let image = image.ok_or_else(|| AppError::NotFound("Image not found".into()))?;
    image_response(&image, headers, method).await
}

/// GET|HEAD /Items/{Id}/Images/{Type}
pub async fn item_image(State(state): State<Arc<AppState>>, Extension(_ctx): Extension<AuthCtx>, Path((id, image_type)): Path<(String, String)>, headers: HeaderMap, method: Method) -> AppResult<Response> {
    serve_image(&state, &id, &image_type, 0, &headers, &method).await
}

/// GET|HEAD /Items/{Id}/Images/{Type}/{Index}
pub async fn item_image_index(State(state): State<Arc<AppState>>, Extension(_ctx): Extension<AuthCtx>, Path((id, image_type, index)): Path<(String, String, String)>, headers: HeaderMap, method: Method) -> AppResult<Response> {
    let idx = index.parse::<i64>().map_err(|_| AppError::BadRequest("Invalid image index".into()))?;
    serve_image(&state, &id, &image_type, idx, &headers, &method).await
}

/// GET|HEAD /Items/{Id}/Images/{Type}/{Index}/{Tag}/{Format}/{MaxWidth}/{MaxHeight}/{PercentPlayed}/{UnPlayedCount}
pub async fn item_image_extended(State(state): State<Arc<AppState>>, Extension(_ctx): Extension<AuthCtx>, Path((id, image_type, index, _tag, _format, _mw, _mh, _pct, _unplayed)): Path<(String, String, String, String, String, String, String, String, String)>, headers: HeaderMap, method: Method) -> AppResult<Response> {
    let idx = index.parse::<i64>().map_err(|_| AppError::BadRequest("Invalid image index".into()))?;
    serve_image(&state, &id, &image_type, idx, &headers, &method).await
}

// ---------------------------- subtitles ----------------------------

fn parse_sub_timestamp(s: &str) -> Option<i64> {
    let s = s.trim().replace(',', ".");
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() != 3 { return None; }
    let h: i64 = parts[0].parse().ok()?;
    let m: i64 = parts[1].parse().ok()?;
    let sec: f64 = parts[2].parse().ok()?;
    Some((h * 3600 + m * 60) * 1000 + (sec * 1000.0).round() as i64)
}
fn format_vtt_ts(ms: i64) -> String { let ms = ms.max(0); format!("{:02}:{:02}:{:02}.{:03}", ms / 3_600_000, (ms / 60_000) % 60, (ms / 1000) % 60, ms % 1000) }
fn format_srt_ts(ms: i64) -> String { let ms = ms.max(0); format!("{:02}:{:02}:{:02},{:03}", ms / 3_600_000, (ms / 60_000) % 60, (ms / 1000) % 60, ms % 1000) }

fn shift_cues(text: &str, offset_ms: i64, to_vtt: bool) -> String {
    let mut out = String::new();
    for line in text.lines() {
        if line.contains("-->") {
            let mut parts = line.splitn(2, "-->");
            let left = parts.next().unwrap_or("");
            let right = parts.next().unwrap_or("");
            let right_core = right.trim().split_whitespace().next().unwrap_or("");
            let right_rest = right.trim().strip_prefix(right_core).unwrap_or("");
            if let (Some(a), Some(b)) = (parse_sub_timestamp(left), parse_sub_timestamp(right_core)) {
                let fmt = if to_vtt { format_vtt_ts } else { format_srt_ts };
                out.push_str(&format!("{} --> {}{}\n", fmt(a - offset_ms), fmt(b - offset_ms), right_rest));
                continue;
            }
        }
        out.push_str(line); out.push('\n');
    }
    out
}

fn convert_srt_to_vtt(text: &str) -> String {
    let body = shift_cues(text, 0, true).replace("\r\n", "\n");
    format!("WEBVTT\n\n{}", body)
}

fn ass_to_plain(text: &str, to_vtt: bool) -> String {
    // Minimal ASS dialogue extraction; styling/positioning is intentionally dropped.
    let mut out = String::new();
    if to_vtt { out.push_str("WEBVTT\n\n"); }
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("Dialogue:") {
            let fields: Vec<&str> = rest.splitn(10, ',').collect();
            if fields.len() >= 10 {
                let start = parse_sub_timestamp(fields[1]).unwrap_or(0);
                let end = parse_sub_timestamp(fields[2]).unwrap_or(0);
                let plain = fields[9].replace("\\N", "\n").replace("\\n", "\n");
                let cleaned: String = plain.chars().filter(|c| *c != '{' && *c != '}').collect();
                if to_vtt { out.push_str(&format!("{} --> {}\n{}\n\n", format_vtt_ts(start), format_vtt_ts(end), cleaned)); }
                else { out.push_str(&format!("{} --> {}\n{}\n\n", format_srt_ts(start), format_srt_ts(end), cleaned)); }
            }
        }
    }
    out
}

async fn serve_subtitle(state: &AppState, id: &str, index: &str, file: &str, q: &QueryMap, method: &Method) -> AppResult<Response> {
    let item = state.db.get_item(id)?.ok_or_else(|| AppError::NotFound("Item not found".into()))?;
    let media = item.media.as_ref().ok_or_else(|| AppError::NotFound("Item has no media".into()))?;
    let idx: i64 = index.parse().map_err(|_| AppError::BadRequest("Invalid subtitle index".into()))?;
    let track = media.subtitles.iter().find(|s| s.index == idx).ok_or_else(|| AppError::NotFound("Subtitle stream not found".into()))?;
    let requested = file.split_once('.').map(|(_, ext)| ext.to_ascii_lowercase()).or_else(|| ci_get(q, "Format").map(|s| s.to_ascii_lowercase())).unwrap_or_else(|| track.format.to_ascii_lowercase());
    let requested = match requested.as_str() { "srt" | "vtt" | "ass" | "ssa" => requested, _ => "vtt".to_string() };
    let bytes = tokio::fs::read(&track.path).await.map_err(|_| AppError::NotFound("Subtitle file is not available".into()))?;
    let text = String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}').to_string();
    let source = track.format.to_ascii_lowercase();
    let offset_ticks = ci_i64(q, "StartPositionTicks").unwrap_or(0).max(0);
    let offset_ms = offset_ticks / 10_000;
    let output = if requested == source { text }
        else if requested == "vtt" {
            if source == "vtt" { text } else if source == "srt" || source == "ass" || source == "ssa" { if source == "srt" { convert_srt_to_vtt(&text) } else { ass_to_plain(&text, true) } } else { return Err(AppError::BadRequest("Subtitle stream cannot be converted to text".into())); }
        } else if requested == "srt" {
            if source == "vtt" { let t = text.replace("WEBVTT", "").replace('.', ","); t } else if source == "srt" { text } else { ass_to_plain(&text, false) }
        } else { return Err(AppError::BadRequest("Unsupported subtitle format".into())); };
    let output = if offset_ms > 0 && matches!(requested.as_str(), "srt" | "vtt") { shift_cues(&output, offset_ms, requested == "vtt") } else { output };
    let mime = match requested.as_str() { "vtt" => "text/vtt; charset=utf-8", "srt" => "application/x-subrip; charset=utf-8", _ => "text/plain; charset=utf-8" };
    // Content-Length must describe the converted body (VTT adds a WEBVTT header, ASS is stripped to plain cues), not the source file.
    let output_len = output.len();
    let body = if method == Method::HEAD { Body::empty() } else { Body::from(output.into_bytes()) };
    response_builder(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CACHE_CONTROL, "public, max-age=3600")
        .header(header::CONTENT_LENGTH, output_len.to_string())
        .header(header::ETAG, format!("\"{}\"", track.etag.trim_matches('"')))
        .body(body).map_err(|e| AppError::internal(e.to_string()))
}

/// GET|HEAD /Videos/{Id}/{MediaSourceId}/Subtitles/{Index}/Stream.{Format}
pub async fn subtitle_for_source(State(state): State<Arc<AppState>>, Extension(_ctx): Extension<AuthCtx>, Path((id, _source, index, file)): Path<(String, String, String, String)>, Query(q): Query<QueryMap>, method: Method) -> AppResult<Response> {
    serve_subtitle(&state, &id, &index, &file, &q, &method).await
}

/// GET|HEAD /Videos/{Id}/Subtitles/{Index}/Stream.{Format}
pub async fn subtitle_direct(State(state): State<Arc<AppState>>, Extension(_ctx): Extension<AuthCtx>, Path((id, index, file)): Path<(String, String, String)>, Query(q): Query<QueryMap>, method: Method) -> AppResult<Response> {
    serve_subtitle(&state, &id, &index, &file, &q, &method).await
}

// ---------------------------- PlaybackInfo ----------------------------

fn param_str(q: &QueryMap, body: &Value, key: &str) -> Option<String> { json_str(body, key).or_else(|| ci_get(q, key).map(|s| s.to_string())) }
fn param_i64(q: &QueryMap, body: &Value, key: &str) -> Option<i64> { json_i64(body, key).or_else(|| ci_i64(q, key)) }
fn param_bool(q: &QueryMap, body: &Value, key: &str) -> Option<bool> { json_bool(body, key).or_else(|| crate::params::ci_bool(q, key)) }

async fn playback_info_impl(state: &AppState, ctx: &AuthCtx, id: &str, q: &QueryMap, body: &Value) -> AppResult<Json<Value>> {
    let uid = param_str(q, body, "UserId").unwrap_or_else(|| ctx.user_id().to_string());
    ensure_user_access(ctx, &uid)?;
    let item = state.db.get_item(id)?.ok_or_else(|| AppError::NotFound("Item not found".into()))?;
    if item.media.is_none() { return Err(AppError::NotFound("Item has no playable media".into())); }
    let psid = param_str(q, body, "PlaySessionId").unwrap_or_else(|| random_hex(12));
    let device = param_str(q, body, "DeviceId").unwrap_or_else(|| ctx.session.device_id.clone());
    let max_bitrate = param_i64(q, body, "MaxStreamingBitrate").map(|b| b.clamp(400_000, 60_000_000));
    let audio_index = param_i64(q, body, "AudioStreamIndex").filter(|i| *i >= 0);
    let allow_transcode = param_bool(q, body, "EnableTranscoding").unwrap_or(true);
    let opts = MediaSourceOptions { allow_transcode, device_id: Some(device), play_session_id: Some(psid.clone()), max_bitrate, audio_index, base_url: String::new() };
    let mut source = media_source_dto(state, &item, Some(&ctx.token), &opts).ok_or_else(|| AppError::NotFound("Item has no playable media".into()))?;
    if let Some(url) = source.get("DirectStreamUrl").and_then(Value::as_str).map(|s| s.to_string()) {
        let mut u = url;
        if !u.contains("PlaySessionId=") { u.push_str(&format!("&PlaySessionId={}", encode_url_component(&psid))); }
        source["DirectStreamUrl"] = json!(u);
    }
    if let Some(url) = source.get("TranscodingUrl").and_then(Value::as_str).map(|s| s.to_string()) {
        let start = param_i64(q, body, "StartTimeTicks").unwrap_or(0).max(0);
        let u = url.replace("StartTimeTicks=0", &format!("StartTimeTicks={start}"));
        source["TranscodingUrl"] = json!(u);
    }
    Ok(Json(json!({ "MediaSources": [source], "PlaySessionId": psid, "ErrorCode": Value::Null })))
}

/// GET /Items/{Id}/PlaybackInfo
pub async fn playback_info_get(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path(id): Path<String>, Query(q): Query<QueryMap>) -> AppResult<Json<Value>> {
    playback_info_impl(&state, &ctx, &id, &q, &json!({})).await
}

/// POST /Items/{Id}/PlaybackInfo — selectors may be in the JSON body or the query string.
pub async fn playback_info_post(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path(id): Path<String>, Query(q): Query<QueryMap>, body: Bytes) -> AppResult<Json<Value>> {
    let value: Value = if body.is_empty() { json!({}) } else { serde_json::from_slice(&body).map_err(|_| AppError::BadRequest("Request body must be valid JSON".into()))? };
    playback_info_impl(&state, &ctx, &id, &q, &value).await
}

// ---------------------------- HLS ----------------------------

fn m3u8_response(text: String) -> AppResult<Response> {
    response_builder(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/vnd.apple.mpegurl")
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::CONTENT_LENGTH, text.len().to_string())
        .body(Body::from(text)).map_err(|e| AppError::internal(e.to_string()))
}

async fn hls_master(state: &AppState, ctx: &AuthCtx, id: &str, q: &QueryMap) -> AppResult<Response> {
    let item = state.db.get_item(id)?.ok_or_else(|| AppError::NotFound("Item not found".into()))?;
    let media = item.media.as_ref().ok_or_else(|| AppError::NotFound("Item has no playable media".into()))?;
    if item.media_type.as_deref() != Some("Video") { return Err(AppError::BadRequest("HLS transcoding is only available for video items".into())); }
    let bitrate = ci_i64(q, "MaxStreamingBitrate").unwrap_or(8_000_000).clamp(400_000, 60_000_000);
    // Only honour an audio index that actually names an audio stream; otherwise fall back to the default track.
    let requested_audio = ci_i64(q, "AudioStreamIndex").filter(|i| media.streams.iter().any(|s| s.stream_type == "Audio" && s.index == *i));
    let audio_index = requested_audio.or_else(|| media.default_audio_stream_index());
    let start_ticks = ci_i64(q, "StartTimeTicks").unwrap_or(0).max(0);
    let opts = TranscodeOptions { start_ticks, audio_index, max_bitrate: bitrate };
    let job = state.transcodes.start(&item.id, FsPath::new(&media.path), &opts).await?;
    if !state.transcodes.wait_for_playlist(&job, 20_000).await {
        return Err(AppError::Unavailable("The transcoder did not produce a playable stream in time".into()));
    }
    let w = media.width.unwrap_or(1920).max(2) & !1;
    let h = media.height.unwrap_or(1080).max(2) & !1;
    let codecs = if media.streams.iter().any(|s| s.stream_type == "Audio") { "avc1.640029,mp4a.40.2" } else { "avc1.640029" };
    let variant = format!("main.m3u8?hls_job_id={}&api_key={}", encode_url_component(&job.id), encode_url_component(&ctx.token));
    let text = format!("#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-INDEPENDENT-SEGMENTS\n#EXT-X-STREAM-INF:BANDWIDTH={bitrate},RESOLUTION={w}x{h},CODECS=\"{codecs}\"\n{variant}\n");
    m3u8_response(text)
}

async fn hls_media(state: &AppState, ctx: &AuthCtx, id: &str, q: &QueryMap) -> AppResult<Response> {
    let job_id = ci_get(q, "hls_job_id").ok_or_else(|| AppError::BadRequest("Missing hls_job_id".into()))?;
    let job = state.transcodes.get_job(job_id).await.ok_or_else(|| AppError::NotFound("Transcode session has ended".into()))?;
    if job.item_id != id { return Err(AppError::NotFound("Transcode session does not match this item".into())); }
    let raw = tokio::fs::read_to_string(&job.playlist).await.map_err(|_| AppError::NotFound("Transcode playlist is not ready".into()))?;
    let token = encode_url_component(&ctx.token);
    let mut out = String::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') { out.push_str(line); out.push('\n'); }
        else if trimmed.starts_with("http://") || trimmed.starts_with("https://") { out.push_str(trimmed); out.push('\n'); }
        else {
            let sep = if trimmed.contains('?') { '&' } else { '?' };
            out.push_str(&format!("hls/{}/{}{}api_key={token}\n", job.id, trimmed, sep));
        }
    }
    m3u8_response(out)
}

/// GET /Videos/{Id}/hls/{JobId}/{Segment} — serve a transcoded MPEG-TS segment.
pub async fn hls_segment(State(state): State<Arc<AppState>>, Extension(_ctx): Extension<AuthCtx>, Path((id, job_id, segment)): Path<(String, String, String)>, method: Method) -> AppResult<Response> {
    let valid = segment.starts_with("seg_") && segment.ends_with(".ts") && segment.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.');
    if !valid { return Err(AppError::NotFound("Invalid segment name".into())); }
    let job = state.transcodes.get_job(&job_id).await.ok_or_else(|| AppError::NotFound("Transcode session has ended".into()))?;
    if job.item_id != id { return Err(AppError::NotFound("Transcode session does not match this item".into())); }
    let path = job.dir.join(&segment);
    let meta = tokio::fs::metadata(&path).await.map_err(|_| AppError::NotFound("Segment not ready".into()))?;
    let builder = response_builder(StatusCode::OK)
        .header(header::CONTENT_TYPE, "video/mp2t")
        .header(header::CONTENT_LENGTH, meta.len().to_string())
        .header(header::CACHE_CONTROL, "private, max-age=30");
    if method == Method::HEAD { return builder.body(Body::empty()).map_err(|e| AppError::internal(e.to_string())); }
    let file = tokio::fs::File::open(&path).await.map_err(|_| AppError::NotFound("Segment not ready".into()))?;
    let stream = ReaderStream::with_capacity(file, 64 * 1024);
    builder.body(Body::from_stream(stream)).map_err(|e| AppError::internal(e.to_string()))
}

// ---------------------------- playback check-ins ----------------------------

fn body_item_id(value: &Value) -> Option<String> {
    json_str(value, "ItemId").or_else(|| json_get_ci(value, "Item").and_then(|item| json_str(item, "Id")))
}

fn fresh_play_state() -> Value {
    json!({"PositionTicks": 0, "CanSeek": true, "IsPaused": false, "IsMuted": false, "VolumeLevel": 100, "PlayMethod": "DirectPlay", "RepeatMode": "RepeatNone", "PlaybackRate": 1.0})
}

fn load_play_session(state: &AppState, ctx: &AuthCtx) -> AppResult<PlaySession> {
    if let Some(s) = state.db.get_session(&ctx.session.session_id)? { return Ok(s); }
    Ok(PlaySession {
        id: ctx.session.session_id.clone(), user_id: ctx.session.user_id.clone(), device_id: ctx.session.device_id.clone(), client: ctx.session.client.clone(),
        device_name: ctx.session.device_name.clone(), version: ctx.session.version.clone(), remote_address: ctx.session.remote_address.clone(),
        created_at: ctx.session.created_at, last_activity_at: now_unix(), now_playing_item_id: None, play_state: fresh_play_state(), capabilities: json!({}),
    })
}

fn merge_play_state(existing: &Value, body: &Value) -> Value {
    let mut out = existing.clone();
    if !out.is_object() { out = fresh_play_state(); }
    if let Some(obj) = out.as_object_mut() {
        for key in ["PositionTicks", "IsPaused", "IsMuted", "VolumeLevel", "PlayMethod", "RepeatMode", "PlaybackRate", "AudioStreamIndex", "SubtitleStreamIndex", "MediaSourceId", "PlaySessionId", "PlaylistItemId", "EventName", "SubtitleOffset", "Shuffle", "CanSeek"] {
            if let Some(v) = json_get_ci(body, key) { obj.insert(key.to_string(), v.clone()); }
        }
    }
    out
}

async fn playing_start(state: &AppState, ctx: &AuthCtx, body: &Value) -> AppResult<StatusCode> {
    let item_id = body_item_id(body).ok_or_else(|| AppError::BadRequest("ItemId is required".into()))?;
    let item = state.db.get_item(&item_id)?.ok_or_else(|| AppError::NotFound("Item not found".into()))?;
    let mut s = load_play_session(state, ctx)?;
    s.now_playing_item_id = Some(item_id.clone());
    s.last_activity_at = now_unix();
    s.play_state = merge_play_state(&fresh_play_state(), body);
    state.db.upsert_session(&s)?;
    if let Some(pos) = json_i64(body, "PositionTicks").filter(|p| *p > 0) { let _ = state.db.update_playback_position(ctx.user_id(), &item_id, pos, runtime_of(&item))?; }
    Ok(StatusCode::NO_CONTENT)
}

async fn playing_progress(state: &AppState, ctx: &AuthCtx, body: &Value) -> AppResult<StatusCode> {
    let mut s = load_play_session(state, ctx)?;
    let item_id = body_item_id(body).or_else(|| s.now_playing_item_id.clone());
    if let Some(id) = &item_id {
        if let Some(item) = state.db.get_item(id)? {
            if let Some(pos) = json_i64(body, "PositionTicks") { let _ = state.db.update_playback_position(ctx.user_id(), id, pos, runtime_of(&item))?; }
        }
    }
    s.now_playing_item_id = item_id;
    s.last_activity_at = now_unix();
    s.play_state = merge_play_state(&s.play_state, body);
    state.db.upsert_session(&s)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn playing_stopped(state: &AppState, ctx: &AuthCtx, body: &Value) -> AppResult<StatusCode> {
    let mut s = load_play_session(state, ctx)?;
    let item_id = body_item_id(body).or_else(|| s.now_playing_item_id.clone());
    let failed = json_bool(body, "Failed").unwrap_or(false);
    if let Some(id) = &item_id {
        if let Some(item) = state.db.get_item(id)? {
            let pos = json_i64(body, "PositionTicks").or_else(|| s.play_state.get("PositionTicks").and_then(Value::as_i64));
            if !failed {
                if let Some(pos) = pos { let _ = state.db.update_playback_position(ctx.user_id(), id, pos, runtime_of(&item))?; }
            }
        }
    }
    s.now_playing_item_id = None;
    s.last_activity_at = now_unix();
    s.play_state = fresh_play_state();
    state.db.upsert_session(&s)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn parse_checkin_body(body: &Bytes) -> AppResult<Value> {
    if body.is_empty() { return Ok(json!({})); }
    serde_json::from_slice::<Value>(body).map_err(|_| AppError::BadRequest("Request body must be valid JSON".into()))
}

/// POST /Sessions/Playing
pub async fn session_playing(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, body: Bytes) -> AppResult<StatusCode> { playing_start(&state, &ctx, &parse_checkin_body(&body).await?).await }
/// POST /Sessions/Playing/Progress
pub async fn session_progress(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, body: Bytes) -> AppResult<StatusCode> { playing_progress(&state, &ctx, &parse_checkin_body(&body).await?).await }
/// POST /Sessions/Playing/Stopped
pub async fn session_stopped(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, body: Bytes) -> AppResult<StatusCode> { playing_stopped(&state, &ctx, &parse_checkin_body(&body).await?).await }
/// POST /Sessions/Playing/Ping
pub async fn session_ping(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>) -> AppResult<StatusCode> {
    let mut s = load_play_session(&state, &ctx)?; s.last_activity_at = now_unix(); state.db.upsert_session(&s)?; Ok(StatusCode::NO_CONTENT)
}