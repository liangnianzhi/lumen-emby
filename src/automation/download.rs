//! Cooperative streaming downloader. Every job lands in a configured library folder via a hidden
//! partial file and is renamed only after a complete, size-checked transfer.
use super::{get_job, redact_error, Job};
use crate::error::{AppError, AppResult};
use crate::scanner::scan_library;
use crate::state::AppState;
use crate::timeutil::now_unix;
use crate::util::{is_audio_extension, is_video_extension};
use futures_util::StreamExt;
use reqwest::header::{HeaderName, HeaderValue, CONTENT_LENGTH, CONTENT_TYPE};
use rusqlite::params;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;

fn db_err(e: impl std::fmt::Display) -> AppError { AppError::Internal(format!("download database: {e}")) }

pub fn sanitize_file_name(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or(raw);
    let mut name: String = base.chars().map(|c| if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') { '_' } else { c }).collect();
    name = name.trim().trim_matches('.').trim().to_string();
    if name.is_empty() { name = "media".into(); }
    let path = Path::new(&name);
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("media").trim_end_matches([' ', '.']);
    let mut stem: String = stem.chars().take(140).collect();
    if stem.is_empty() { stem = "media".into(); }
    let upper = stem.to_ascii_uppercase();
    let reserved = matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6" | "COM7" | "COM8" | "COM9" | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9");
    if reserved { stem = format!("_{stem}"); }
    if ext.is_empty() { stem } else { format!("{stem}.{ext}") }
}

fn pick_file_name(job: &Job) -> Option<String> {
    let from_job = job.file_name.clone().filter(|s| !s.trim().is_empty());
    let from_url = || -> Option<String> { let u = url::Url::parse(&job.url).ok()?; let last = u.path_segments()?.last()?.to_string(); Some(percent_encoding::percent_decode_str(&last).decode_utf8_lossy().to_string()) };
    let raw = from_job.or_else(from_url).unwrap_or_else(|| job.title.clone());
    let name = sanitize_file_name(&raw);
    let ext = Path::new(&name).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if is_video_extension(&ext) || is_audio_extension(&ext) { Some(name) } else { None }
}

fn unique_destination(dir: &Path, name: &str) -> PathBuf {
    let candidate = dir.join(name);
    if !candidate.exists() { return candidate; }
    let p = Path::new(name);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("media");
    let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("");
    for i in 2..100000u32 {
        let n = if ext.is_empty() { format!("{stem} ({i})") } else { format!("{stem} ({i}).{ext}") };
        let c = dir.join(n);
        if !c.exists() { return c; }
    }
    dir.join(format!("{}.{}", crate::util::random_hex(6), ext))
}

fn set_state(state: &AppState, id: &str, status: &str, error: Option<&str>) {
    if let Ok(c) = state.db.conn.lock() {
        let now = now_unix();
        let _ = c.execute("UPDATE auto_jobs SET status=?1,error=?2,updated_at=?3,finished_at=CASE WHEN ?1 IN ('completed','failed') THEN ?3 ELSE finished_at END WHERE id=?4", params![status,error,now,id]);
    }
}

pub async fn process_next(state: &Arc<AppState>) -> AppResult<()> {
    // Claim under the database lock, then release it BEFORE reading the full job. Db::conn is a
    // non-reentrant std::sync::Mutex: calling get_job while still holding this guard deadlocks.
    let claimed: Option<String> = {
        let c = state.db.conn.lock().map_err(|_| db_err("lock poisoned"))?;
        let mut st = c.prepare("SELECT id FROM auto_jobs WHERE status='queued' ORDER BY created_at ASC LIMIT 1").map_err(db_err)?;
        let id: Option<String> = st.query_row([], |r| r.get(0)).ok();
        drop(st);
        if let Some(id) = id {
            let changed = c.execute("UPDATE auto_jobs SET status='downloading',attempts=attempts+1,updated_at=?1,error=NULL WHERE id=?2 AND status='queued'", params![now_unix(), id]).map_err(db_err)?;
            if changed == 1 { Some(id) } else { None }
        } else { None }
    };
    let Some(job_id) = claimed else { return Ok(()); };
    let Some(job) = get_job(&state.db, &job_id)? else { return Ok(()); };
    log::info!("开始下载「{}」({})", job.title, job.id);
    match run_job(state, &job).await {
        Ok((path, bytes)) => {
            let now = now_unix();
            if let Ok(c) = state.db.conn.lock() { let _ = c.execute("UPDATE auto_jobs SET status='completed',bytes_done=?1,bytes_total=?1,target_path=?2,error=NULL,updated_at=?3,finished_at=?3 WHERE id=?4", params![bytes, path.to_string_lossy().to_string(),now,job.id]); }
            log::info!("下载完成「{}」：{} 字节 → {}", job.title, bytes, path.display());
            if let Some(lib) = job.target_library_id.as_deref() {
                if let Err(e) = scan_library(state, lib).await { log::warn!("下载完成但媒体库索引失败：{e}"); }
                super::subtitles::auto_queue_after_download(state, lib, &path);
                crate::lifecycle::register_download(state, lib, &path);
            }
        }
        Err(message) => {
            let safe = redact_error(&job.kind, &job.url, &message);
            log::warn!("下载失败「{}」：{}", job.title, safe);
            set_state(state, &job.id, "failed", Some(&safe.chars().take(600).collect::<String>()));
        }
    }
    Ok(())
}

async fn run_job(state: &Arc<AppState>, job: &Job) -> Result<(PathBuf, i64), String> {
    let lib_id = job.target_library_id.as_deref().ok_or_else(|| "未指定目标媒体库".to_string())?;
    let lib = state.db.get_library(lib_id).map_err(|e| e.to_string())?.ok_or_else(|| "目标媒体库已不存在，请编辑来源重新选择".to_string())?;
    let dir = lib.paths.iter().map(PathBuf::from).find(|p| p.is_dir()).ok_or_else(|| "目标媒体库目录不可用".to_string())?;
    let name = pick_file_name(job).ok_or_else(|| "文件不是受支持的音视频格式（可能是网页、种子或磁力链接）".to_string())?;
    let effective_url = if job.kind == "cloud115" { super::sources::resolve_115_url(state, job).await? } else { job.url.clone() };
    let parsed = url::Url::parse(&effective_url).map_err(|_| "下载地址无效".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") { return Err("只允许 http/https 下载".into()); }
    let idle_timeout = Duration::from_secs(state.config.download_idle_secs);
    let total_message = format!("下载超过总时限 {} 秒，已中止并清理临时文件", state.config.download_timeout_secs);
    let idle_message = format!("下载空闲超时：连续 {} 秒未收到数据，已清理临时文件", state.config.download_idle_secs);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(state.config.download_timeout_secs);
    let client = reqwest::Client::builder().connect_timeout(Duration::from_secs(20)).user_agent(concat!("Lumen/", env!("CARGO_PKG_VERSION"))).build().map_err(|e| e.to_string())?;
    let mut req = client.get(parsed);
    if let Some(map) = job.headers.as_object() {
        for (k, v) in map {
            // Keys starting with _lumen_ are private job metadata (for example a 115 pick_code), never HTTP headers.
            if k.starts_with("_lumen_") { continue; }
            if let Some(s) = v.as_str() { if let (Ok(n), Ok(val)) = (HeaderName::from_bytes(k.as_bytes()), HeaderValue::from_str(s)) { req = req.header(n, val); } }
        }
    }
    let resp = tokio::time::timeout_at(deadline, req.send()).await.map_err(|_| total_message.clone())?.map_err(|e| format!("网络请求失败：{e}"))?;
    let status = resp.status();
    if !status.is_success() { return Err(format!("下载服务器返回 HTTP {}", status.as_u16())); }
    let content_type = resp.headers().get(CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_ascii_lowercase();
    if content_type.starts_with("text/html") || content_type.starts_with("application/xhtml") || content_type.starts_with("application/json") { return Err(format!("服务器返回了 {} 而不是媒体文件；请填写真实媒体直链或 RSS 订阅", content_type.split(';').next().unwrap_or(&content_type))); }
    let limit = state.config.max_download_bytes;
    let header_len = resp.headers().get(CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|s| s.parse::<u64>().ok());
    if let Some(n) = header_len { if n > limit { return Err(format!("文件 {} MiB 超过 LUMEN_MAX_DOWNLOAD_MB={} 上限", n / 1048576, limit / 1048576)); } }
    let part = dir.join(format!(".lumen-{}.part", job.id));
    let mut file = tokio::fs::File::create(&part).await.map_err(|e| format!("无法创建临时文件：{e}"))?;
    let mut stream = resp.bytes_stream();
    let mut done: u64 = 0; let mut last_db = Instant::now();
    let result: Result<(), String> = async {
        loop {
            let remaining = deadline.checked_duration_since(tokio::time::Instant::now()).unwrap_or_default();
            if remaining.is_zero() { return Err(total_message.clone()); }
            let wait = idle_timeout.min(remaining);
            let chunk = match tokio::time::timeout(wait, stream.next()).await {
                Ok(Some(chunk)) => chunk.map_err(|e| format!("下载中断：{e}"))?,
                Ok(None) => break,
                Err(_) => {
                    if deadline.checked_duration_since(tokio::time::Instant::now()).map(|d| d.is_zero()).unwrap_or(true) { return Err(total_message.clone()); }
                    return Err(idle_message.clone());
                }
            };
            done += chunk.len() as u64;
            if done > limit { return Err(format!("下载超过 LUMEN_MAX_DOWNLOAD_MB={} 上限，已中止", limit / 1048576)); }
            file.write_all(&chunk).await.map_err(|e| format!("写入失败：{e}"))?;
            if last_db.elapsed() >= Duration::from_millis(350) {
                if let Ok(c) = state.db.conn.lock() { let _ = c.execute("UPDATE auto_jobs SET bytes_done=?1,bytes_total=COALESCE(?2,bytes_total),updated_at=?3 WHERE id=?4", params![done as i64, header_len.map(|n| n as i64), now_unix(), job.id]); }
                last_db = Instant::now();
            }
        }
        file.flush().await.map_err(|e| format!("刷新失败：{e}"))?;
        file.sync_all().await.map_err(|e| format!("落盘失败：{e}"))?;
        Ok(())
    }.await;
    drop(file);
    if let Err(e) = result { let _ = tokio::fs::remove_file(&part).await; return Err(e); }
    if done == 0 { let _ = tokio::fs::remove_file(&part).await; return Err("下载内容为空".into()); }
    if let Some(expected) = header_len { if done != expected { let _ = tokio::fs::remove_file(&part).await; return Err(format!("下载不完整：服务器声明 {expected} 字节，实际收到 {done} 字节")); } }
    let dest = unique_destination(&dir, &name);
    tokio::fs::rename(&part, &dest).await.map_err(|e| { let _ = std::fs::remove_file(&part); format!("无法将下载文件移动到媒体库：{e}") })?;
    Ok((dest, done as i64))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filename_sanitization_blocks_traversal() {
        assert_eq!(sanitize_file_name("../../evil?.mp4"), "evil_.mp4");
        assert_eq!(sanitize_file_name("C:\\temp\\电影.mkv"), "电影.mkv");
        assert_eq!(sanitize_file_name("CON.mp4"), "_CON.mp4");
        assert!(pick_file_name(&Job { id:"x".into(),source_id:None,kind:"url".into(),title:"t".into(),url:"https://x.test/a/hello%20world.mp4?x=1".into(),headers:serde_json::json!({}),file_name:None,target_library_id:None,status:"queued".into(),bytes_total:None,bytes_done:0,attempts:0,error:None,target_path:None,created_at:0,updated_at:0,finished_at:None }).as_deref()==Some("hello world.mp4"));
    }
}
