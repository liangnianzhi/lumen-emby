//! LAN household identity and lawful media automation: sources, jobs, subtitles.
pub mod api;
mod download;
pub(crate) mod sources;
pub(crate) mod subtitles;

use crate::db::Db;
use crate::error::{AppError, AppResult};
use crate::models::User;
use crate::state::AppState;
use crate::timeutil::now_unix;
use crate::util::random_hex;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Source {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub config: Value,
    pub enabled: bool,
    pub target_library_id: Option<String>,
    pub cursor: Option<String>,
    pub created_at: i64,
    pub last_poll_at: Option<i64>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Job {
    pub id: String,
    pub source_id: Option<String>,
    pub kind: String,
    pub title: String,
    pub url: String,
    pub headers: Value,
    pub file_name: Option<String>,
    pub target_library_id: Option<String>,
    pub status: String,
    pub bytes_total: Option<i64>,
    pub bytes_done: i64,
    pub attempts: i64,
    pub error: Option<String>,
    pub target_path: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub finished_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct SubtitleJob {
    pub id: String,
    pub item_id: String,
    pub provider: String,
    pub languages: String,
    pub status: String,
    pub error: Option<String>,
    pub file_path: Option<String>,
    pub language: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

pub struct Discovered {
    pub dedupe: String,
    pub title: String,
    pub url: String,
    pub headers: Value,
    pub file_name: Option<String>,
    pub size: Option<i64>,
}

pub struct PollOutcome {
    pub items: Vec<Discovered>,
    pub cursor: Option<String>,
    pub warnings: Vec<String>,
}

fn db_err(e: impl std::fmt::Display) -> AppError { AppError::Internal(format!("automation database: {e}")) }
fn trunc(s: &str, n: usize) -> String { s.chars().take(n).collect() }

fn scrub_urls(text: &str) -> String {
    let mut rest = text;
    let mut out = String::new();
    loop {
        let idx = match (rest.find("http://"), rest.find("https://")) {
            (Some(a), Some(b)) => Some(a.min(b)), (Some(a), None) | (None, Some(a)) => Some(a), (None, None) => None,
        };
        let Some(idx) = idx else { out.push_str(rest); break; };
        out.push_str(&rest[..idx]);
        out.push_str("[链接已隐藏]");
        let tail = &rest[idx..];
        rest = match tail.find(char::is_whitespace) { Some(end) => &tail[end..], None => "" };
    }
    out
}

/// Strip provider credentials or signed URLs from diagnostics before they reach the UI or logs.
pub fn redact_error(kind: &str, url: &str, message: &str) -> String {
    let mut out = message.to_string();
    if kind == "telegram" {
        for marker in ["/file/bot", "/bot"] {
            if let Some(idx) = url.rfind(marker) {
                let token = url[idx + marker.len()..].split('/').next().unwrap_or("");
                if !token.is_empty() { out = out.replace(token, "***"); }
            }
        }
    }
    if kind == "cloud115" {
        if !url.is_empty() { out = out.replace(url, "[115 临时下载地址已隐藏]"); }
        out = scrub_urls(&out);
    }
    out
}

pub fn api_client(timeout_secs: u64) -> AppResult<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .connect_timeout(Duration::from_secs(12))
        .user_agent(concat!("Lumen/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| AppError::Internal(format!("HTTP client: {e}")))
}

fn source_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Source> {
    let config: String = row.get(3)?;
    Ok(Source {
        id: row.get(0)?, kind: row.get(1)?, name: row.get(2)?,
        config: serde_json::from_str(&config).unwrap_or_else(|_| json!({})),
        enabled: row.get::<_, i64>(4)? != 0, target_library_id: row.get(5)?, cursor: row.get(6)?,
        created_at: row.get(7)?, last_poll_at: row.get(8)?, last_error: row.get(9)?,
    })
}

pub fn list_sources(db: &Db) -> AppResult<Vec<Source>> {
    let c = db.conn.lock().map_err(|_| db_err("lock poisoned"))?;
    let mut st = c.prepare("SELECT id,kind,name,config,enabled,target_library_id,cursor,created_at,last_poll_at,last_error FROM auto_sources ORDER BY created_at DESC").map_err(db_err)?;
    let rows = st.query_map([], source_from_row).map_err(db_err)?.collect::<rusqlite::Result<Vec<_>>>().map_err(db_err)?;
    Ok(rows)
}
pub fn get_source(db: &Db, id: &str) -> AppResult<Option<Source>> {
    Ok(list_sources(db)?.into_iter().find(|s| s.id == id))
}
pub fn save_source(db: &Db, s: &Source) -> AppResult<()> {
    let c = db.conn.lock().map_err(|_| db_err("lock poisoned"))?;
    c.execute("INSERT INTO auto_sources(id,kind,name,config,enabled,target_library_id,cursor,created_at,last_poll_at,last_error) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10) ON CONFLICT(id) DO UPDATE SET kind=excluded.kind,name=excluded.name,config=excluded.config,enabled=excluded.enabled,target_library_id=excluded.target_library_id,cursor=excluded.cursor,last_error=excluded.last_error", params![s.id,s.kind,s.name,s.config.to_string(),s.enabled as i64,s.target_library_id,s.cursor,s.created_at,s.last_poll_at,s.last_error]).map_err(db_err)?;
    Ok(())
}
pub fn delete_source(db: &Db, id: &str) -> AppResult<bool> {
    let c = db.conn.lock().map_err(|_| db_err("lock poisoned"))?;
    Ok(c.execute("DELETE FROM auto_sources WHERE id=?1", params![id]).map_err(db_err)? > 0)
}

/// Reserve a stable dedupe identity in auto_seen before creating a job. Deleting download history
/// never erases this tombstone, so RSS/Atom/direct feeds cannot silently re-download the same item.
pub fn enqueue(db: &Db, source_id: Option<&str>, kind: &str, dedupe: &str, title: &str, url: &str, headers: &Value, file_name: Option<&str>, target: Option<&str>, size: Option<i64>) -> AppResult<bool> {
    let now = now_unix();
    let c = db.conn.lock().map_err(|_| db_err("lock poisoned"))?;
    let fresh = c.execute("INSERT OR IGNORE INTO auto_seen(dedupe_key,created_at) VALUES (?1,?2)", params![dedupe,now]).map_err(db_err)?;
    if fresh == 0 { return Ok(false); }
    let changed = c.execute("INSERT OR IGNORE INTO auto_jobs(id,source_id,kind,dedupe_key,title,url,headers,file_name,target_library_id,status,bytes_total,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,'queued',?10,?11,?11)", params![random_hex(12),source_id,kind,dedupe,title,url,headers.to_string(),file_name,target,size,now]).map_err(db_err)?;
    Ok(changed > 0)
}

pub fn list_jobs(db: &Db, limit: i64) -> AppResult<Vec<Job>> {
    let c = db.conn.lock().map_err(|_| db_err("lock poisoned"))?;
    let mut st = c.prepare("SELECT id,source_id,kind,title,url,headers,file_name,target_library_id,status,bytes_total,bytes_done,attempts,error,target_path,created_at,updated_at,finished_at FROM auto_jobs ORDER BY created_at DESC LIMIT ?1").map_err(db_err)?;
    let rows = st.query_map(params![limit.clamp(1,500)], |r| Ok(Job { id:r.get(0)?,source_id:r.get(1)?,kind:r.get(2)?,title:r.get(3)?,url:r.get(4)?,headers:r.get(5).map(|s:String|serde_json::from_str(&s).unwrap_or_else(|_|json!({}))).unwrap_or_else(|_|json!({})),file_name:r.get(6)?,target_library_id:r.get(7)?,status:r.get(8)?,bytes_total:r.get(9)?,bytes_done:r.get(10)?,attempts:r.get(11)?,error:r.get(12)?,target_path:r.get(13)?,created_at:r.get(14)?,updated_at:r.get(15)?,finished_at:r.get(16)? })).map_err(db_err)?.collect::<rusqlite::Result<Vec<_>>>().map_err(db_err)?;
    Ok(rows)
}
pub fn get_job(db: &Db, id: &str) -> AppResult<Option<Job>> { Ok(list_jobs(db,500)?.into_iter().find(|j| j.id == id)) }

pub fn list_subtitle_jobs(db: &Db) -> AppResult<Vec<SubtitleJob>> {
    let c = db.conn.lock().map_err(|_| db_err("lock poisoned"))?;
    let mut st = c.prepare("SELECT id,item_id,provider,languages,status,error,file_path,language,created_at,updated_at FROM subtitle_jobs ORDER BY created_at DESC LIMIT 500").map_err(db_err)?;
    let rows = st.query_map([], |r| Ok(SubtitleJob { id:r.get(0)?,item_id:r.get(1)?,provider:r.get(2)?,languages:r.get(3)?,status:r.get(4)?,error:r.get(5)?,file_path:r.get(6)?,language:r.get(7)?,created_at:r.get(8)?,updated_at:r.get(9)? })).map_err(db_err)?.collect::<rusqlite::Result<Vec<_>>>().map_err(db_err)?;
    Ok(rows)
}
pub fn get_subtitle_job(db: &Db, id: &str) -> AppResult<Option<SubtitleJob>> { Ok(list_subtitle_jobs(db)?.into_iter().find(|j| j.id == id)) }

pub fn automation_counts(db: &Db) -> AppResult<Value> {
    let c = db.conn.lock().map_err(|_| db_err("lock poisoned"))?;
    let count = |table: &str, statuses: &[&str]| -> AppResult<Value> {
        let mut out = serde_json::Map::new();
        for status in statuses {
            let n: i64 = c.query_row(&format!("SELECT COUNT(*) FROM {table} WHERE status=?1"), params![status], |r| r.get(0)).map_err(db_err)?;
            out.insert((*status).to_string(), json!(n));
        }
        Ok(Value::Object(out))
    };
    Ok(json!({ "Sources": c.query_row("SELECT COUNT(*) FROM auto_sources", [], |r| r.get::<_,i64>(0)).map_err(db_err)?, "Jobs": count("auto_jobs", &["queued","downloading","completed","failed"])?, "Subtitles": count("subtitle_jobs", &["queued","working","completed","not_found","failed"])? }))
}

static POLL_LOCKS: OnceLock<std::sync::Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> = OnceLock::new();
fn source_lock(id: &str) -> Arc<tokio::sync::Mutex<()>> {
    let map = POLL_LOCKS.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
    guard.entry(id.to_string()).or_insert_with(|| Arc::new(tokio::sync::Mutex::new(()))).clone()
}

pub async fn poll_source(state: &Arc<AppState>, id: &str) -> Value {
    // A stalled provider only holds its own lock; other feeds and the downloader keep moving.
    let lock = source_lock(id);
    let _guard = lock.lock().await;
    let source = match get_source(&state.db, id) { Ok(Some(s)) => s, Ok(None) => return json!({"Ok":false,"Error":"订阅不存在"}), Err(e) => return json!({"Ok":false,"Error":e.to_string()}) };
    let now = now_unix();
    // Directory subscriptions keep recommendations and artwork metadata in a small cache; they never pretend to be playable media.
    if source.kind == "tmdb" {
        return match crate::catalog::fetch_chart(state, &source.config).await {
            Ok(entries) => {
                let count = entries.len();
                match crate::catalog::save_entries(&state.db, &source.id, &entries) {
                    Ok(saved) => {
                        let _ = state.db.conn.lock().map(|c| c.execute("UPDATE auto_sources SET last_poll_at=?1,last_error=NULL WHERE id=?2", params![now, source.id]));
                        json!({"Ok":true,"Discovered":count,"Catalog":saved,"Queued":0,"Linked":0,"Skipped":0,"Partial":false,"Warnings":[]})
                    },
                    Err(e) => {
                        let safe = trunc(&format!("目录缓存写入失败：{e}"), 500);
                        let _ = state.db.conn.lock().map(|c| c.execute("UPDATE auto_sources SET last_poll_at=?1,last_error=?2 WHERE id=?3", params![now,safe,source.id]));
                        json!({"Ok":false,"Error":safe})
                    }
                }
            },
            Err(e) => {
                let safe = trunc(&redact_error("tmdb", "", &e), 500);
                let _ = state.db.conn.lock().map(|c| c.execute("UPDATE auto_sources SET last_poll_at=?1,last_error=?2 WHERE id=?3", params![now,safe,source.id]));
                json!({"Ok":false,"Error":safe})
            }
        };
    }
    let result = sources::poll(state, &source).await;
    match result {
        Ok(outcome) => {
            let mut queued = 0usize;
            let mut skipped = 0usize;
            let mut linked = 0usize;
            // Existing automation sources stay downloadable when explicitly configured; new sources default to zero-copy link items.
            let delivery = source.config.get("delivery").and_then(Value::as_str).unwrap_or("link");
            let mut warnings = outcome.warnings;
            for d in &outcome.items {
                if delivery == "transfer" {
                    let target = source.target_library_id.as_deref().unwrap_or("");
                    let storage = source.config.get("target_storage_id").and_then(Value::as_str).filter(|s| !s.trim().is_empty()).or_else(|| source.config.get("storage_id").and_then(Value::as_str)).unwrap_or("");
                    let retention = source.config.get("retention").and_then(Value::as_str).unwrap_or("keep");
                    let remote_dir = source.config.get("target_path").and_then(Value::as_str);
                    let name = d.file_name.as_deref().unwrap_or(&d.title);
                    match crate::transfer::enqueue(state, Some(&source.id), storage, &source.kind, &d.dedupe, &d.title, &d.url, &d.headers, name, remote_dir, target, retention, d.size.unwrap_or(0)) {
                        Ok(true) => queued += 1,
                        Ok(false) => skipped += 1,
                        Err(e) => { warnings.push(format!("一条转存请求未能入队：{e}")); }
                    }
                    continue;
                }
                if delivery != "download" {
                    match crate::links::ingest(state, &source, d) {
                        Ok(true) => {
                            linked += 1;
                            let id = crate::util::stable_id(&["link", &source.id, &d.dedupe]);
                            if let Some(library_id) = source.target_library_id.as_deref() { subtitles::auto_queue_after_link(state, &id, library_id); }
                        },
                        Ok(false) => skipped += 1,
                        Err(e) => { log::warn!("link ingest rejected an entry from {}: {e}", source.name); warnings.push(format!("一条链接未能登记：{e}")); }
                    }
                    continue;
                }
                let dedupe = format!("{}:{}", source.id, d.dedupe);
                match enqueue(&state.db, Some(&source.id), &source.kind, &dedupe, &d.title, &d.url, &d.headers, d.file_name.as_deref(), source.target_library_id.as_deref(), d.size) {
                    Ok(true) => queued += 1,
                    Ok(false) => skipped += 1,
                    Err(e) => { log::warn!("enqueue failed: {e}"); warnings.push(format!("一条直接下载请求未能入队：{e}")); },
                }
            }
            let warning_text = if warnings.is_empty() { None } else { Some(trunc(&warnings.join("；"), 500)) };
            if let Some(w) = &warning_text { log::warn!("source {} partial poll: {}", source.name, w); }
            let cursor = outcome.cursor.or(source.cursor.clone());
            let c = state.db.conn.lock().ok();
            if let Some(c) = c { let _ = c.execute("UPDATE auto_sources SET cursor=?1,last_poll_at=?2,last_error=?3 WHERE id=?4", params![cursor,now,warning_text,source.id]); }
            json!({"Ok":true,"Discovered":outcome.items.len(),"Queued":queued,"Linked":linked,"Skipped":skipped,"Partial":!warnings.is_empty(),"Warnings":warnings})
        }
        Err(message) => {
            let safe = trunc(&redact_error(&source.kind, "", &message), 500);
            log::warn!("source {} poll failed: {}", source.name, safe);
            if let Ok(c) = state.db.conn.lock() { let _ = c.execute("UPDATE auto_sources SET last_poll_at=?1,last_error=?2 WHERE id=?3", params![now,safe,source.id]); }
            json!({"Ok":false,"Error":safe})
        }
    }
}

async fn poll_due_sources(state: &Arc<AppState>) {
    let now = now_unix();
    let interval = state.config.automation_poll_secs as i64;
    let due: Vec<Source> = match list_sources(&state.db) { Ok(v) => v.into_iter().filter(|s| s.enabled && s.last_poll_at.map(|t| now.saturating_sub(t) >= interval).unwrap_or(true)).collect(), Err(_) => return };
    for source in due {
        // Claim the poll before spawning so the next two-second worker tick does not launch a duplicate.
        if let Ok(c) = state.db.conn.lock() { let _ = c.execute("UPDATE auto_sources SET last_poll_at=?1 WHERE id=?2", params![now, source.id]); }
        let worker = Arc::clone(state);
        tokio::spawn(async move { let _ = poll_source(&worker, &source.id).await; });
    }
}

/// Start the cooperative automation loop. Downloads and subtitle lookups run one at a time to keep
/// memory predictable on small LAN boxes; SQLite is the durable queue across restarts.
pub fn spawn_worker(state: Arc<AppState>) {
    tokio::spawn(async move {
        if let Ok(c) = state.db.conn.lock() {
            let _ = c.execute("UPDATE auto_jobs SET status='queued' WHERE status='downloading'", []);
            let _ = c.execute("UPDATE transfer_jobs SET status='queued' WHERE status IN ('fetching','uploading')", []);
            let _ = c.execute("UPDATE subtitle_jobs SET status='queued' WHERE status='working'", []);
        }
        loop {
            poll_due_sources(&state).await;
            if let Err(e) = download::process_next(&state).await { log::warn!("download worker: {e}"); }
            if let Err(e) = crate::transfer::process_next(&state).await { log::warn!("transfer worker: {e}"); }
            if let Err(e) = subtitles::process_next(&state).await { log::warn!("subtitle worker: {e}"); }
            let reclaimed = crate::lifecycle::sweep(&state).await;
            for warning in reclaimed.errors { log::warn!("lifecycle sweep: {warning}"); }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    });
}

/// Reset a failed download for another attempt without changing its dedupe identity.
pub fn retry_job(db: &Db, id: &str) -> AppResult<bool> {
    let c = db.conn.lock().map_err(|_| db_err("lock poisoned"))?;
    let now = now_unix();
    Ok(c.execute("UPDATE auto_jobs SET status='queued',error=NULL,bytes_done=0,attempts=0,updated_at=?1,finished_at=NULL WHERE id=?2 AND status='failed'", params![now,id]).map_err(db_err)? > 0)
}
pub fn remove_job(db: &Db, id: &str) -> AppResult<bool> {
    let c = db.conn.lock().map_err(|_| db_err("lock poisoned"))?;
    Ok(c.execute("DELETE FROM auto_jobs WHERE id=?1 AND status IN ('failed','completed')", params![id]).map_err(db_err)? > 0)
}

impl Db {
    /// Stable local user used by the web console and Emby compatibility handshake.
    pub fn ensure_local_user(&self, name: &str) -> AppResult<User> {
        if let Some(id) = self.get_setting("local_user_id")? {
            if let Some(u) = self.find_user_by_id(&id)? { return Ok(u); }
        }
        let user = match self.find_user_by_name(name)? { Some(u) => u, None => self.create_user(name, &random_hex(32), true, true)? };
        self.set_setting("local_user_id", &user.id)?;
        Ok(user)
    }
    pub fn init_automation_schema(&self) -> AppResult<()> {
        let c = self.conn.lock().map_err(|_| AppError::internal("database lock poisoned"))?;
        c.execute_batch("
          CREATE TABLE IF NOT EXISTS auto_sources (
            id TEXT PRIMARY KEY, kind TEXT NOT NULL, name TEXT NOT NULL, config TEXT NOT NULL,
            enabled INTEGER NOT NULL DEFAULT 1, target_library_id TEXT, cursor TEXT,
            created_at INTEGER NOT NULL, last_poll_at INTEGER, last_error TEXT
          );
          CREATE TABLE IF NOT EXISTS auto_jobs (
            id TEXT PRIMARY KEY, source_id TEXT, kind TEXT NOT NULL, dedupe_key TEXT NOT NULL UNIQUE,
            title TEXT NOT NULL, url TEXT NOT NULL, headers TEXT NOT NULL DEFAULT '{}', file_name TEXT,
            target_library_id TEXT, status TEXT NOT NULL DEFAULT 'queued', bytes_total INTEGER,
            bytes_done INTEGER NOT NULL DEFAULT 0, attempts INTEGER NOT NULL DEFAULT 0, error TEXT,
            target_path TEXT, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL, finished_at INTEGER
          );
          CREATE INDEX IF NOT EXISTS idx_auto_jobs_status ON auto_jobs(status);
          CREATE TABLE IF NOT EXISTS auto_seen (dedupe_key TEXT PRIMARY KEY, created_at INTEGER NOT NULL);
          INSERT OR IGNORE INTO auto_seen(dedupe_key,created_at) SELECT dedupe_key,created_at FROM auto_jobs;
          CREATE TABLE IF NOT EXISTS subtitle_jobs (
            id TEXT PRIMARY KEY, item_id TEXT NOT NULL, provider TEXT NOT NULL, languages TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'queued', error TEXT, file_path TEXT, language TEXT,
            created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL, UNIQUE(item_id, provider)
          );
        ")?;
        let _: Option<String> = c.query_row("SELECT value FROM settings WHERE key='automation_version'", [], |r| r.get(0)).optional().map_err(db_err)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn redaction_hides_tokens_and_signed_urls() {
        let tg = "https://custom.test/proxy/bot123456:SECRET/getFile?x=1";
        let out = redact_error("telegram", tg, "error for https://custom.test/proxy/bot123456:SECRET/getFile: denied");
        assert!(!out.contains("SECRET"));
        let signed = "https://cdn.test/file?sign=VERYSECRET";
        let out = redact_error("cloud115", "https://old.test/expired", &format!("error sending request for url ({signed})"));
        assert!(!out.contains("VERYSECRET"));
        assert!(!out.contains("https://"));
    }
}
