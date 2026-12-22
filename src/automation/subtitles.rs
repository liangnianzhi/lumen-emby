//! On-demand subtitle acquisition from official provider APIs. Only text SRT is accepted; archives
//! are unpacked in memory with strict size limits. No provider is scraped and no subtitle is overwritten.
use super::{api_client, get_subtitle_job, SubtitleJob};
use crate::error::{AppError, AppResult};
use crate::models::{StoredItem, SubtitleTrack};
use crate::scanner::scan_library;
use crate::state::AppState;
use crate::timeutil::now_unix;
use crate::util::random_hex;
use futures_util::StreamExt;
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const MAX_SUBTITLE_BYTES: usize = 4 * 1024 * 1024;
const RATE_LIMIT_PREFIX: &str = "[LUMEN_RATE_LIMIT]";
fn rate_limit(seconds: u64, message: impl Into<String>) -> String { format!("{RATE_LIMIT_PREFIX}{seconds}|{}", message.into()) }
fn parse_rate_limit(message: &str) -> Option<(u64, String)> { let rest = message.strip_prefix(RATE_LIMIT_PREFIX)?; let (seconds, detail) = rest.split_once('|')?; Some((seconds.parse().ok()?, detail.to_string())) }
fn db_err(e: impl std::fmt::Display) -> AppError { AppError::Internal(format!("subtitle database: {e}")) }
fn setting(state: &AppState, key: &str) -> String { state.db.get_setting(key).ok().flatten().unwrap_or_default() }

pub fn configured_providers(state: &AppState) -> Vec<&'static str> {
    let mut v = Vec::new();
    if !setting(state, "os_api_key").trim().is_empty() { v.push("opensubtitles"); }
    if !setting(state, "assrt_token").trim().is_empty() { v.push("assrt"); }
    v
}

fn chinese_language(language: Option<&str>) -> bool {
    language.map(|l| { let l = l.trim().to_ascii_lowercase(); l.starts_with("zh") || matches!(l.as_str(), "chi" | "zho" | "chs" | "cht" | "chinese") }).unwrap_or(false)
}
fn has_chinese_subtitle(item: &StoredItem) -> bool {
    item.media.as_ref().map(|m| m.subtitles.iter().any(|s| chinese_language(s.language.as_deref())) || m.streams.iter().any(|s| s.stream_type.eq_ignore_ascii_case("Subtitle") && chinese_language(s.language.as_deref()))).unwrap_or(false)
}

/// Queue subtitle lookups for local video items that still have no Chinese external subtitle.
pub fn queue_missing(state: &Arc<AppState>, provider: &str, languages: Option<&str>) -> AppResult<usize> {
    queue_missing_in(state, provider, languages, None)
}

pub fn queue_missing_in(state: &Arc<AppState>, provider: &str, languages: Option<&str>, library_id: Option<&str>) -> AppResult<usize> {
    if !matches!(provider, "opensubtitles" | "assrt") { return Err(AppError::BadRequest("字幕提供方只支持 opensubtitles 或 assrt".into())); }
    let payloads: Vec<String> = {
        let c = state.db.conn.lock().map_err(|_| db_err("lock poisoned"))?;
        let mut st = c.prepare("SELECT payload FROM items WHERE item_type IN ('Movie','Episode') ORDER BY name LIMIT 1000").map_err(db_err)?;
        let rows = st.query_map([], |r| r.get::<_,String>(0)).map_err(db_err)?.filter_map(Result::ok).collect();
        rows
    };
    let langs = languages.map(str::to_string).unwrap_or_else(|| state.config.subtitle_languages.join(","));
    let mut queued = 0;
    for payload in payloads {
        let Ok(item) = serde_json::from_str::<StoredItem>(&payload) else { continue };
        if library_id.map(|id| item.library_id != id).unwrap_or(false) { continue; }
        if item.media.is_none() || has_chinese_subtitle(&item) { continue; }
        if queue_item(&state.db, &item.id, provider, &langs)? { queued += 1; }
    }
    Ok(queued)
}

pub fn queue_item(db: &crate::db::Db, item_id: &str, provider: &str, languages: &str) -> AppResult<bool> {
    let now = now_unix();
    let c = db.conn.lock().map_err(|_| db_err("lock poisoned"))?;
    // A completed download whose file still exists is kept. If the user deleted the generated file,
    // rescanning removes the subtitle from the item and this check lets a fresh job be queued.
    let existing: Option<(String, Option<String>)> = c.query_row("SELECT status,file_path FROM subtitle_jobs WHERE item_id=?1 AND provider=?2", params![item_id, provider], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(db_err)?;
    if let Some((status, Some(path))) = existing {
        if status == "completed" && Path::new(&path).exists() { return Ok(false); }
    }
    let changed = c.execute("INSERT INTO subtitle_jobs(id,item_id,provider,languages,status,created_at,updated_at) VALUES (?1,?2,?3,?4,'queued',?5,?5) ON CONFLICT(item_id,provider) DO UPDATE SET status='queued',error=NULL,languages=excluded.languages,updated_at=excluded.updated_at WHERE subtitle_jobs.status IN ('failed','not_found','completed','reclaimed')", params![random_hex(12),item_id,provider,languages,now]).map_err(db_err)?;
    Ok(changed > 0)
}

pub fn auto_queue_after_download(state: &Arc<AppState>, library_id: &str, downloaded: &Path) {
    if setting(state, "auto_subtitles").trim() != "1" { return; }
    // Only the freshly completed item is considered. Earlier no-match results elsewhere in this
    // library stay terminal, so background downloading never turns into a whole-library retry loop.
    let payloads: Vec<String> = {
        let Ok(c) = state.db.conn.lock() else { return; };
        let Ok(mut st) = c.prepare("SELECT payload FROM items WHERE library_id=?1 AND item_type IN ('Movie','Episode')") else { return; };
        let Ok(rows) = st.query_map([library_id], |r| r.get::<_,String>(0)) else { return; };
        rows.filter_map(Result::ok).collect()
    };
    let langs = state.config.subtitle_languages.join(",");
    let mut matched = 0usize;
    for payload in payloads {
        let Ok(item) = serde_json::from_str::<StoredItem>(&payload) else { continue; };
        let Some(media) = item.media.as_ref() else { continue; };
        if Path::new(&media.path) != downloaded || has_chinese_subtitle(&item) { continue; }
        matched += 1;
        for provider in configured_providers(state) {
            match queue_item(&state.db, &item.id, provider, &langs) {
                Ok(true) => log::info!("自动字幕：为新媒体条目排队（{provider}）"),
                Ok(false) => {}
                Err(e) => log::warn!("自动字幕排队失败（{provider}）：{e}"),
            }
        }
    }
    if matched == 0 { log::warn!("自动字幕：未能定位刚下载的媒体条目"); }
}

/// Optional automatic lookup when a new link-backed video is registered (never for audio).
/// Only the new item is considered, so feed polling does not rescan the whole library.
pub fn auto_queue_after_link(state: &Arc<AppState>, item_id: &str, library_id: &str) {
    if setting(state, "auto_subtitles").trim() != "1" { return; }
    let Ok(Some(item)) = state.db.get_item(item_id) else { return; };
    if item.library_id != library_id || item.media.is_none() || has_chinese_subtitle(&item) { return; }
    let langs = state.config.subtitle_languages.join(",");
    for provider in configured_providers(state) {
        match queue_item(&state.db, item_id, provider, &langs) {
            Ok(true) => log::info!("自动字幕：为新增链接条目排队（{provider}）"),
            Ok(false) => {}
            Err(e) => log::warn!("自动字幕排队失败（{provider}）：{e}"),
        }
    }
}
pub async fn process_next(state: &Arc<AppState>) -> AppResult<()> {
    // Release the non-reentrant SQLite guard before loading the job details (get_subtitle_job locks it).
    let claimed: Option<String> = {
        let c = state.db.conn.lock().map_err(|_| db_err("lock poisoned"))?;
        let now = now_unix();
        let mut st = c.prepare("SELECT id FROM subtitle_jobs WHERE status='queued' AND updated_at<=?1 ORDER BY created_at ASC LIMIT 1").map_err(db_err)?;
        let id: Option<String> = st.query_row(params![now], |r| r.get(0)).ok(); drop(st);
        if let Some(id) = id {
            let changed = c.execute("UPDATE subtitle_jobs SET status='working',error=NULL,updated_at=?1 WHERE id=?2 AND status='queued'", params![now,id]).map_err(db_err)?;
            if changed == 1 { Some(id) } else { None }
        } else { None }
    };
    let Some(job_id) = claimed else { return Ok(()); };
    let Some(job) = get_subtitle_job(&state.db, &job_id)? else { return Ok(()); };
    let Some(item) = state.db.get_item(&job.item_id)? else { finish(&state.db, &job.id, "failed", Some("媒体条目已不存在"), None, None)?; return Ok(()); };
    match fetch_one(state, &item, &job).await {
        Ok(Fetched::Saved { path, language }) => {
            finish(&state.db, &job.id, "completed", None, Some(&path), Some(&language))?;
            log::info!("字幕已保存：{}", path);
            crate::lifecycle::register_subtitle(state, &item.id, Path::new(&path));
            if item.is_remote() {
                // Remote links have no local video directory. Keep only the tiny text sidecar in the
                // data directory and update the virtual item's metadata in place (no media-library scan).
                let mut updated = item.clone();
                if let Some(media) = updated.media.as_mut() {
                    let next = media.streams.iter().map(|s| s.index).chain(media.subtitles.iter().map(|s| s.index)).max().unwrap_or(-1) + 1;
                    media.subtitles.push(SubtitleTrack { index: next, path: path.clone(), format: "srt".into(), language: Some(language.clone()), title: Some(if job.provider == "assrt" { "Assrt 中文字幕".into() } else { "OpenSubtitles 中文字幕".into() }), is_default: media.subtitles.is_empty(), is_forced: false, etag: random_hex(8) });
                    state.db.upsert_item(&updated)?;
                }
            } else if let Err(e) = scan_library(state, &item.library_id).await { log::warn!("字幕入库后重新扫描失败：{e}"); }
        }
        Ok(Fetched::NotFound(reason)) => { finish(&state.db, &job.id, "not_found", Some(&reason), None, None)?; }
        Err(message) => {
            if let Some((seconds, detail)) = parse_rate_limit(&message) {
                let delay = if seconds == 0 { state.config.rate_limit_backoff_secs } else { seconds.clamp(1, 3600) };
                let safe: String = detail.chars().take(600).collect();
                log::warn!("字幕请求触发限流「{}」：{}；{} 秒后自动重试", item.name, safe, delay);
                finish_retry_later(&state.db, &job.id, &safe, delay)?;
            } else {
                log::warn!("字幕获取失败「{}」：{}", item.name, message);
                finish(&state.db, &job.id, "failed", Some(&message.chars().take(600).collect::<String>()), None, None)?;
            }
        }
    }
    Ok(())
}

fn finish(db: &crate::db::Db, id: &str, status: &str, error: Option<&str>, file_path: Option<&str>, language: Option<&str>) -> AppResult<()> {
    let c = db.conn.lock().map_err(|_| db_err("lock poisoned"))?;
    c.execute("UPDATE subtitle_jobs SET status=?1,error=?2,file_path=COALESCE(?3,file_path),language=COALESCE(?4,language),updated_at=?5 WHERE id=?6", params![status,error,file_path,language,now_unix(),id]).map_err(db_err)?;
    Ok(())
}

fn finish_retry_later(db: &crate::db::Db, id: &str, error: &str, delay_secs: u64) -> AppResult<()> {
    let c = db.conn.lock().map_err(|_| db_err("lock poisoned"))?;
    let ready_at = now_unix() + delay_secs as i64;
    c.execute("UPDATE subtitle_jobs SET status='queued',error=?1,updated_at=?2 WHERE id=?3", params![error, ready_at, id]).map_err(db_err)?;
    Ok(())
}

enum Fetched { Saved { path: String, language: String }, NotFound(String) }

fn plain_path(item: &StoredItem) -> Option<PathBuf> {
    let raw = item.media.as_ref().map(|m| m.path.as_str()).or(item.path.as_deref())?;
    Some(PathBuf::from(raw.strip_prefix(r"\\?\").unwrap_or(raw)))
}

async fn fetch_one(state: &Arc<AppState>, item: &StoredItem, job: &SubtitleJob) -> Result<Fetched, String> {
    if item.media.is_none() { return Ok(Fetched::NotFound("条目没有可播放的本地文件".into())); }
    let (payload, suggested_language) = match job.provider.as_str() {
        "opensubtitles" => fetch_opensubtitles(state, item, &job.languages).await?,
        "assrt" => fetch_assrt(state, item).await?,
        _ => return Err("未知字幕提供方".into()),
    };
    if payload.is_empty() { return Ok(Fetched::NotFound("未找到匹配的中文字幕".into())); }
    let srt = extract_srt(&payload).map_err(|e| format!("{e}（提供方 {provider}）", provider=job.provider))?;
    let text = decode_text(&srt).map_err(|e| format!("字幕解码失败：{e}"))?;
    validate_srt(&text)?;
    let language = normalize_language(&suggested_language);
    let remote = item.is_remote();
    let dest = if remote {
        let dir = state.config.data_dir.join("subtitles");
        tokio::fs::create_dir_all(&dir).await.map_err(|e| format!("无法创建字幕目录：{e}"))?;
        dir.join(format!("{}.{language}.srt", item.id))
    } else {
        let video = plain_path(item).ok_or_else(|| "媒体文件路径缺失".to_string())?;
        let dir = video.parent().ok_or_else(|| "媒体文件目录无效".to_string())?;
        let stem = video.file_stem().and_then(|s| s.to_str()).ok_or_else(|| "媒体文件名无效".to_string())?;
        dir.join(format!("{stem}.{language}.srt"))
    };
    let dir = dest.parent().ok_or_else(|| "字幕保存目录无效".to_string())?;
    if !dest.exists() {
        let tmp = dir.join(format!(".lumen-sub-{}.part", random_hex(6)));
        tokio::fs::write(&tmp, text.as_bytes()).await.map_err(|e| format!("无法写入字幕：{e}"))?;
        if tokio::fs::rename(&tmp, &dest).await.is_err() {
            let _ = tokio::fs::remove_file(&tmp).await;
            if !dest.exists() { return Err("无法将字幕放入媒体目录".into()); }
        }
    }
    Ok(Fetched::Saved { path: dest.to_string_lossy().to_string(), language })
}

pub fn normalize_language(raw: &str) -> String {
    let l = raw.to_ascii_lowercase();
    if l.contains("hant") || l.contains("zh-tw") || l.contains("zh_tw") || l.contains("cht") || raw.contains('繁') { "zh-Hant".into() } else { "zh-Hans".into() }
}

fn decode_text(bytes: &[u8]) -> Result<String, String> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if let Ok(s) = std::str::from_utf8(bytes) { return Ok(s.to_string()); }
    let (decoded, _, had_errors) = if bytes.starts_with(&[0xFF, 0xFE]) { encoding_rs::UTF_16LE.decode(bytes) } else if bytes.starts_with(&[0xFE, 0xFF]) { encoding_rs::UTF_16BE.decode(bytes) } else { encoding_rs::GB18030.decode(bytes) };
    if had_errors && decoded.chars().filter(|c| *c == '\u{FFFD}').count() > 8 { return Err("无法识别文本编码（支持 UTF-8 / UTF-16 / GB18030）".into()); }
    Ok(decoded.into_owned())
}

pub fn validate_srt(text: &str) -> Result<(), String> {
    if text.len() > MAX_SUBTITLE_BYTES { return Err("字幕文本过大".into()); }
    if text.trim_start().starts_with("[Script Info]") || text.trim_start().starts_with("WEBVTT") { return Err("仅支持 SRT 字幕，返回的是其他格式".into()); }
    let has_arrow = text.lines().any(|l| { let t = l.trim(); t.contains("-->") && t.chars().take_while(|c| *c != ' ').any(|c| c.is_ascii_digit()) && t.contains(':') });
    if !has_arrow { return Err("返回内容不是有效 SRT 字幕（未找到时间轴）".into()); }
    Ok(())
}

fn extract_srt(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if bytes.starts_with(b"Rar!") { return Err("提供方返回 RAR 压缩包；当前仅自动解包 ZIP 或读取 SRT".into()); }
    if bytes.starts_with(b"7z\xBC\xAF\x27\x1C") { return Err("提供方返回 7z 压缩包，当前仅支持 ZIP".into()); }
    if bytes.starts_with(b"PK\x03\x04") {
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("ZIP 无法打开：{e}"))?;
        let mut best: Option<(usize, Vec<u8>)> = None;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
            if !entry.is_file() { continue; }
            let name = entry.enclosed_name().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
            let lower = name.to_ascii_lowercase();
            if !(lower.ends_with(".srt") || lower.ends_with(".vtt")) { continue; }
            if entry.size() as usize > MAX_SUBTITLE_BYTES { continue; }
            let mut buf = Vec::new(); entry.by_ref().take((MAX_SUBTITLE_BYTES + 1) as u64).read_to_end(&mut buf).map_err(|e| e.to_string())?;
            if buf.len() > MAX_SUBTITLE_BYTES { continue; }
            let score = if lower.ends_with(".srt") { 10 } else { 0 } + if lower.contains("zh") || name.contains('中') || name.contains('简') || name.contains('繁') { 5 } else { 0 };
            if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) { best = Some((score, buf)); }
        }
        return best.map(|(_, b)| b).ok_or_else(|| "压缩包中没有找到 SRT/VTT 文本字幕".into());
    }
    if bytes.starts_with(b"<!DOCTYPE html") || bytes.starts_with(b"<html") { return Err("下载链接返回了网页而不是字幕".into()); }
    Ok(bytes.to_vec())
}

async fn limited_body(resp: reqwest::Response, limit: usize) -> Result<Vec<u8>, String> {
    if !resp.status().is_success() { return Err(format!("下载返回 HTTP {}", resp.status().as_u16())); }
    let mut out = Vec::new(); let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await { let chunk = chunk.map_err(|e| format!("读取响应失败：{e}"))?; if out.len() + chunk.len() > limit { return Err("响应超过大小上限".into()); } out.extend_from_slice(&chunk); }
    Ok(out)
}

async fn read_json(resp: reqwest::Response, what: &str) -> Result<Value, String> {
    let status = resp.status();
    let retry_after = resp.headers().get("retry-after").and_then(|v| v.to_str().ok()).and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(0).min(3600);
    let text = resp.text().await.map_err(|e| format!("{what} 响应读取失败：{e}"))?;
    if status.as_u16() == 429 { return Err(rate_limit(retry_after, format!("{what} 返回 HTTP 429（请求过于频繁）"))); }
    if !status.is_success() { return Err(format!("{what} 返回 HTTP {}：{}", status.as_u16(), text.chars().take(240).collect::<String>())); }
    serde_json::from_str(&text).map_err(|_| format!("{what} 返回非 JSON 内容：{}", text.chars().take(160).collect::<String>()))
}

fn provider_id(item: &StoredItem, names: &[&str]) -> Option<String> {
    item.provider_ids.iter().find(|(k, _)| names.iter().any(|n| k.eq_ignore_ascii_case(n))).map(|(_, v)| v.clone())
}

fn movie_hash(path: &Path) -> Option<String> {
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    if len < 131072 { return None; }
    let mut buf = [0u8; 65536];
    f.read_exact(&mut buf).ok()?;
    let mut sum: u64 = buf.chunks_exact(8).fold(0u64, |acc, c| acc.wrapping_add(u64::from_le_bytes(c.try_into().unwrap())));
    f.seek(SeekFrom::Start(len - 65536)).ok()?;
    f.read_exact(&mut buf).ok()?;
    sum = buf.chunks_exact(8).fold(sum, |acc, c| acc.wrapping_add(u64::from_le_bytes(c.try_into().unwrap())));
    Some(format!("{:016x}", sum.wrapping_add(len)))
}

async fn fetch_opensubtitles(state: &Arc<AppState>, item: &StoredItem, languages: &str) -> Result<(Vec<u8>, String), String> {
    let api_key = setting(state, "os_api_key").trim().to_string();
    if api_key.is_empty() { return Err("尚未配置 OpenSubtitles API Key".into()); }
    let base = { let b = setting(state, "os_api_base").trim().trim_end_matches('/').to_string(); if b.is_empty() { "https://api.opensubtitles.com/api/v1".to_string() } else { b } };
    url::Url::parse(&base).map_err(|_| "OpenSubtitles API 地址无效".to_string())?;
    let client = api_client(35).map_err(|e| e.to_string())?;
    let mut token: Option<String> = None;
    let username = setting(state, "os_username"); let password = setting(state, "os_password");
    if !username.trim().is_empty() {
        let resp = client.post(format!("{base}/login")).header("Api-Key", &api_key).header("Accept", "application/json").json(&json!({"username": username, "password": password})).send().await.map_err(|e| format!("OpenSubtitles 登录网络错误：{e}"))?;
        let v = read_json(resp, "OpenSubtitles 登录").await?;
        token = v.get("token").and_then(Value::as_str).map(str::to_string);
        if token.is_none() { return Err("OpenSubtitles 登录未返回 token（请检查账号、密码和 Api-Key）".into()); }
    }
    let langs: Vec<String> = languages.split(',').filter_map(|s| { let l = s.trim().to_ascii_lowercase(); if l.is_empty() { None } else { Some(match l.as_str() { "zh" | "zh-hans" | "zh-cn" | "chs" => "zh-cn".into(), "zh-hant" | "zh-tw" | "cht" => "zh-tw".into(), _ => l }) } }).collect();
    let lang_param = if langs.is_empty() { "zh-cn,zh-tw,ze".to_string() } else { langs.join(",") };
    let mut params: Vec<(String, String)> = vec![("languages".into(), lang_param)];
    let (title, episode_like) = if item.item_type == "Episode" { (item.series_name.clone().unwrap_or_else(|| item.name.clone()), true) } else { (item.name.clone(), false) };
    if episode_like {
        let series = item.series_id.as_deref().or(item.parent_id.as_deref()).and_then(|id| state.db.get_item(id).ok().flatten());
        if let Some(pid) = provider_id(item, &["imdb", "imdbid"]).or_else(|| series.as_ref().and_then(|s| provider_id(s, &["imdb", "imdbid"]))) { params.push(("parent_imdb_id".into(), pid.trim_start_matches("tt").trim_start_matches('0').to_string())); }
        else if let Some(pid) = provider_id(item, &["tmdb", "tmdbid", "tmdb_id"]).or_else(|| series.as_ref().and_then(|s| provider_id(s, &["tmdb", "tmdbid", "tmdb_id"]))) { params.push(("parent_tmdb_id".into(), pid)); }
        else { params.push(("query".into(), title)); }
        params.push(("season_number".into(), item.parent_index_number.unwrap_or(1).to_string()));
        params.push(("episode_number".into(), item.index_number.unwrap_or(1).to_string()));
    } else if let Some(pid) = provider_id(item, &["imdb", "imdbid"]) { params.push(("imdb_id".into(), pid.trim_start_matches("tt").trim_start_matches('0').to_string())); }
    else if let Some(pid) = provider_id(item, &["tmdb", "tmdbid", "tmdb_id"]) { params.push(("tmdb_id".into(), pid)); }
    else { params.push(("query".into(), title)); }
    if let Some(path) = plain_path(item) {
        if let Some(hash) = movie_hash(&path) { params.push(("moviehash".into(), hash)); if let Ok(m) = std::fs::metadata(&path) { params.push(("moviebytesize".into(), m.len().to_string())); } }
    }
    let mut req = client.get(format!("{base}/subtitles")).header("Api-Key", &api_key).header("Accept", "application/json").query(&params);
    if let Some(t) = &token { req = req.bearer_auth(t); }
    let search = read_json(req.send().await.map_err(|e| format!("OpenSubtitles 搜索网络错误：{e}"))?, "OpenSubtitles 搜索").await?;
    let candidates = search.get("data").and_then(Value::as_array).cloned().unwrap_or_default();
    if candidates.is_empty() { return Ok((Vec::new(), String::new())); }
    // No result is represented by a sentinel handled below; use the first downloadable file.
    let mut chosen: Option<(i64, String)> = None;
    for c in &candidates {
        let lang = c.pointer("/attributes/language").and_then(Value::as_str).unwrap_or("zh-cn").to_string();
        if let Some(files) = c.pointer("/attributes/files").and_then(Value::as_array) { if let Some(id) = files.first().and_then(|f| f.get("file_id")).and_then(Value::as_i64) { chosen = Some((id, lang)); break; } }
    }
    let Some((file_id, language)) = chosen else { return Ok((Vec::new(), String::new())); };
    let mut req = client.post(format!("{base}/download")).header("Api-Key", &api_key).header("Accept", "application/json").json(&json!({"file_id": file_id}));
    if let Some(t) = &token { req = req.bearer_auth(t); }
    let download = read_json(req.send().await.map_err(|e| format!("OpenSubtitles 下载申请网络错误：{e}"))?, "OpenSubtitles 下载申请").await?;
    let link = download.get("link").and_then(Value::as_str).ok_or_else(|| "OpenSubtitles 未返回下载链接".to_string())?;
    let file_name = download.get("file_name").and_then(Value::as_str).unwrap_or("");
    let lang = if language.is_empty() { file_name.to_string() } else { language };
    let link_url = url::Url::parse(link).map_err(|_| "OpenSubtitles 下载链接无效".to_string())?;
    if link_url.scheme() != "https" && link_url.scheme() != "http" { return Err("下载链接协议不受支持".into()); }
    // Deliberately use a separate client without Api-Key/Bearer: signed links may live on another host.
    let plain = api_client(90).map_err(|e| e.to_string())?;
    let bytes = limited_body(plain.get(link_url).send().await.map_err(|e| format!("字幕文件下载失败：{e}"))?, MAX_SUBTITLE_BYTES + 2 * 1024 * 1024).await?;
    Ok((bytes, lang))
}

fn looks_chinese_lang(v: &Value) -> bool {
    let s = serde_json::to_string(v).unwrap_or_default().to_lowercase();
    ["中", "简", "繁", "chs", "cht", "chi", "zho", "zh", "chinese"].iter().any(|m| s.contains(m))
}

static ASSRT_GATE: tokio::sync::Mutex<Option<tokio::time::Instant>> = tokio::sync::Mutex::const_new(None);

async fn assrt_throttle(state: &AppState) {
    let interval = Duration::from_millis(state.config.assrt_min_interval_ms);
    if interval.is_zero() { return; }
    let mut last = ASSRT_GATE.lock().await;
    if let Some(previous) = *last {
        let next = previous + interval;
        if next > tokio::time::Instant::now() { tokio::time::sleep_until(next).await; }
    }
    *last = Some(tokio::time::Instant::now());
}

/// Finds SxxEyy / NxNN markers. `None` means the text has no episode marker at all.
fn contains_episode(text: &str, season: u32, episode: u32) -> Option<bool> {
    let lower = text.to_ascii_lowercase();
    let b = lower.as_bytes();
    let mut found = false;
    let mut i = 0;
    while i < b.len() {
        if b[i] == b's' {
            let mut j = i + 1;
            while j < b.len() && b[j].is_ascii_digit() && j < i + 3 { j += 1; }
            if j > i + 1 {
                let mut k = j;
                while k < b.len() && matches!(b[k], b' ' | b'.' | b'_' | b'-') { k += 1; }
                if k < b.len() && b[k] == b'e' {
                    let mut l = k + 1;
                    while l < b.len() && b[l].is_ascii_digit() && l < k + 4 { l += 1; }
                    if l > k + 1 {
                        found = true;
                        if lower[i + 1..j].parse::<u32>().ok() == Some(season) && lower[k + 1..l].parse::<u32>().ok() == Some(episode) { return Some(true); }
                        i = l;
                        continue;
                    }
                }
            }
        } else if b[i].is_ascii_digit() {
            let mut j = i;
            while j < b.len() && b[j].is_ascii_digit() && j < i + 2 { j += 1; }
            if j < b.len() && b[j] == b'x' {
                let mut l = j + 1;
                while l < b.len() && b[l].is_ascii_digit() && l < j + 4 { l += 1; }
                if l > j + 1 {
                    found = true;
                    if lower[i..j].parse::<u32>().ok() == Some(season) && lower[j + 1..l].parse::<u32>().ok() == Some(episode) { return Some(true); }
                    i = l;
                    continue;
                }
            }
        }
        i += 1;
    }
    if found { Some(false) } else { None }
}

fn assrt_candidate_matches_episode(s: &Value, season: u32, episode: u32) -> bool {
    for field in ["videoname", "filename", "native_name"] {
        if let Some(text) = s.get(field).and_then(Value::as_str) {
            if contains_episode(text, season, episode) == Some(true) { return true; }
        }
    }
    false
}

fn assrt_rate_limited(status: i64, message: &str) -> bool {
    let m = message.to_ascii_lowercase();
    status == 30900 || m.contains("exceed request") || m.contains("rate limit") || message.contains("请求过于频繁") || message.contains("超出限制")
}

async fn fetch_assrt(state: &Arc<AppState>, item: &StoredItem) -> Result<(Vec<u8>, String), String> {
    let token = setting(state, "assrt_token").trim().to_string();
    if token.is_empty() { return Err("尚未配置 Assrt API Token".into()); }
    let base = { let b = setting(state, "assrt_api_base").trim().trim_end_matches('/').to_string(); if b.is_empty() { "https://api.assrt.net".to_string() } else { b } };
    let base_url = url::Url::parse(&base).map_err(|_| "Assrt API 地址无效".to_string())?;
    let client = api_client(35).map_err(|e| e.to_string())?;
    let (raw_title, episode_filter) = if item.item_type == "Episode" {
        let season = item.parent_index_number.unwrap_or(1).max(1) as u32;
        let episode = item.index_number.unwrap_or(1).max(1) as u32;
        (format!("{} S{:02}E{:02}", item.series_name.clone().unwrap_or_else(|| item.name.clone()), season, episode), Some((season, episode)))
    } else { (item.name.clone(), None) };
    let q: String = raw_title.trim().chars().take(100).collect();
    if q.chars().count() < 3 { return Err("标题少于 3 个字符，无法使用射手搜索；请用 NFO 补充标题".into()); }
    assrt_throttle(state).await;
    let resp = client.get(format!("{base}/v1/sub/search")).bearer_auth(&token).query(&[("q", q.as_str()), ("cnt", "15"), ("pos", "0"), ("is_file", "1"), ("no_muxer", "1")]).send().await.map_err(|e| format!("Assrt 搜索网络错误：{e}"))?;
    let search = read_json(resp, "Assrt 搜索").await?;
    let status = search.get("status").and_then(Value::as_i64).unwrap_or(-1);
    let errmsg = search.get("errmsg").and_then(Value::as_str).unwrap_or("未知错误");
    if assrt_rate_limited(status, errmsg) { return Err(rate_limit(0, format!("Assrt 搜索触发限流：{errmsg}"))); }
    if status != 0 { return Err(format!("Assrt 搜索失败（状态 {status}）：{errmsg}")); }
    let subs = search.pointer("/sub/subs").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut ranked: Vec<(i32, i64, String)> = Vec::new();
    for s in &subs {
        let Some(id) = s.get("id").and_then(Value::as_i64) else { continue };
        if let Some((season, episode)) = episode_filter {
            if !assrt_candidate_matches_episode(s, season, episode) { continue; }
        }
        let lang = s.get("lang").cloned().unwrap_or(Value::Null);
        // The official API nests language flags in lang.langlist; accept a top-level legacy field too.
        let langlist = lang.get("langlist").cloned().or_else(|| s.get("langlist").cloned()).unwrap_or(Value::Null);
        let chinese = looks_chinese_lang(&lang) || looks_chinese_lang(&langlist);
        if !chinese { continue; }
        let mut hint = lang.get("desc").and_then(Value::as_str).unwrap_or("").to_string();
        hint.push_str(&s.get("native_name").and_then(Value::as_str).unwrap_or("").to_string());
        hint.push_str(&serde_json::to_string(&langlist).unwrap_or_default());
        let mut score = 0; if hint.contains('简') || hint.to_ascii_lowercase().contains("chs") { score += 2; } if hint.contains("中") || hint.to_ascii_lowercase().contains("zh") { score += 1; }
        ranked.push((score, id, hint));
    }
    ranked.sort_by(|a, b| b.0.cmp(&a.0));
    if ranked.is_empty() { return Ok((Vec::new(), String::new())); }
    let mut last_error = String::new();
    for (_, id, hint) in ranked.into_iter().take(4) {
        assrt_throttle(state).await;
        let resp = client.get(format!("{base}/v1/sub/detail")).bearer_auth(&token).query(&[("id", id.to_string())]).send().await.map_err(|e| format!("Assrt 详情网络错误：{e}"))?;
        let detail = match read_json(resp, "Assrt 详情").await {
            Ok(v) => v,
            Err(e) => { if parse_rate_limit(&e).is_some() { return Err(e); } last_error = e; continue; }
        };
        let dstatus = detail.get("status").and_then(Value::as_i64).unwrap_or(-1);
        let derr = detail.get("errmsg").and_then(Value::as_str).unwrap_or("未知错误");
        if assrt_rate_limited(dstatus, derr) { return Err(rate_limit(0, format!("Assrt 详情触发限流：{derr}"))); }
        if dstatus != 0 { last_error = format!("Assrt 详情失败（状态 {dstatus}）：{derr}"); continue; }
        let Some(sub) = detail.pointer("/sub/subs/0") else { last_error = "Assrt 详情未返回可用字幕文件".to_string(); continue; };
        let mut urls: Vec<String> = Vec::new();
        if let Some(files) = sub.get("filelist").and_then(Value::as_array) { for f in files { if let Some(u) = f.get("url").and_then(Value::as_str) { if u.starts_with("http") && (u.to_ascii_lowercase().contains(".srt") || u.to_ascii_lowercase().contains(".zip")) { urls.push(u.to_string()); } } } }
        if let Some(u) = sub.get("url").and_then(Value::as_str) { if u.starts_with("http") { urls.push(u.to_string()); } }
        for url in urls.into_iter().take(3) {
            let parsed = match url::Url::parse(&url) { Ok(u) => u, Err(_) => continue };
            if !matches!(parsed.scheme(), "http" | "https") { continue; }
            let same_host = parsed.scheme() == base_url.scheme() && parsed.host_str() == base_url.host_str() && parsed.port_or_known_default() == base_url.port_or_known_default();
            let mut req = client.get(parsed.clone());
            if same_host { assrt_throttle(state).await; req = req.bearer_auth(&token); }
            let bytes = match req.send().await { Ok(r) => match limited_body(r, 16 * 1024 * 1024).await { Ok(b) => b, Err(e) => { last_error = e; continue; } }, Err(e) => { last_error = e.to_string(); continue; } };
            match extract_srt(&bytes) { Ok(srt) => return Ok((srt, hint)), Err(e) => { last_error = e; } }
        }
    }
    if last_error.is_empty() { Ok((Vec::new(), String::new())) } else { Err(last_error) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_and_decodes_subtitles() {
        assert!(validate_srt("1\n00:00:01,000 --> 00:00:02,000\n你好\n").is_ok());
        assert!(validate_srt("<html>not a subtitle</html>").is_err());
        assert_eq!(normalize_language("zh-TW"), "zh-Hant"); assert_eq!(normalize_language("简体"), "zh-Hans");
        let (s, _, _) = encoding_rs::GB18030.encode("你好，世界"); assert_eq!(decode_text(&s).unwrap(), "你好，世界");
    }
    #[test]
    fn assrt_rate_limit_and_episode_guards() {
        let marked = rate_limit(0, "slow down"); assert_eq!(parse_rate_limit(&marked), Some((0, "slow down".to_string()))); assert!(parse_rate_limit("normal error").is_none());
        assert_eq!(contains_episode("Orbital.Shift.S01E02.1080p.mkv", 1, 2), Some(true));
        assert_eq!(contains_episode("Orbital Shift S1 E3", 1, 2), Some(false));
        assert_eq!(contains_episode("Show.1x02.zh.ass", 1, 2), Some(true));
        assert_eq!(contains_episode("A plain movie title", 1, 2), None);
        let matching = serde_json::json!({"videoname":"Orbital.Shift.S01E02.mkv","native_name":"第2集"});
        let wrong = serde_json::json!({"videoname":"Orbital.Shift.S01E03.mkv"});
        let unmarked = serde_json::json!({"native_name":"某字幕"});
        assert!(assrt_candidate_matches_episode(&matching, 1, 2));
        assert!(!assrt_candidate_matches_episode(&wrong, 1, 2));
        assert!(!assrt_candidate_matches_episode(&unmarked, 1, 2));
        assert!(assrt_rate_limited(30900, "anything")); assert!(!assrt_rate_limited(0, "ok"));
    }
    #[test]
    fn extracts_srt_from_zip_memory() {
        let mut buf = Cursor::new(Vec::new());
        { let mut w = zip::ZipWriter::new(&mut buf); w.start_file::<_, ()>("中文.srt", zip::write::SimpleFileOptions::default()).unwrap(); std::io::Write::write_all(&mut w, b"1\n00:00:00,000 --> 00:00:01,000\nhi\n").unwrap(); w.finish().unwrap(); }
        assert!(extract_srt(buf.get_ref()).is_ok()); assert!(extract_srt(b"Rar!junk").is_err());
    }
}
