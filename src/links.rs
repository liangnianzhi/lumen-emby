//! Link-first media: only metadata and opaque provider references persist. Playback resolves a fresh upstream URL per request.
//! Signed URLs and bot tokens never enter item payloads or public Emby DTOs.
use crate::automation::{get_source, Source};
use crate::db::Db;
use crate::error::{AppError, AppResult};
use crate::models::*;
use crate::scanner::title_and_year_from_stem;
use crate::state::AppState;
use crate::timeutil::now_unix;
use crate::util::{is_audio_extension, is_video_extension, random_hex, stable_id};
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct LinkTarget { pub id: String, pub provider: String, pub target: String, pub headers: Value }
#[derive(Debug, Clone)]
pub struct ResolvedLink { pub url: String, pub headers: Vec<(String, String)> }

fn dberr(e: impl std::fmt::Display) -> AppError { AppError::Internal(format!("link database: {e}")) }
fn http_url(raw: &str) -> Result<String, String> {
    let u = url::Url::parse(raw.trim()).map_err(|_| "链接格式无效".to_string())?;
    if !matches!(u.scheme(), "http" | "https") || u.host_str().is_none() { return Err("仅支持带主机名的 http/https 链接".into()); }
    Ok(u.to_string())
}

impl Db {
    pub fn init_link_schema(&self) -> AppResult<()> {
        let c = self.conn.lock().map_err(|_| dberr("lock poisoned"))?;
        c.execute_batch("CREATE TABLE IF NOT EXISTS link_targets (
            id TEXT PRIMARY KEY, provider TEXT NOT NULL, target TEXT NOT NULL, headers TEXT NOT NULL DEFAULT '{}', created_at INTEGER NOT NULL
          );")?;
        Ok(())
    }
}

pub fn get_target(db: &Db, id: &str) -> AppResult<Option<LinkTarget>> {
    let c = db.conn.lock().map_err(|_| dberr("lock poisoned"))?;
    let row = c.query_row("SELECT id,provider,target,headers FROM link_targets WHERE id=?1", params![id], |r| {
        let h: String = r.get(3)?;
        Ok(LinkTarget { id: r.get(0)?, provider: r.get(1)?, target: r.get(2)?, headers: serde_json::from_str(&h).unwrap_or_else(|_| json!({})) })
    }).optional().map_err(dberr)?;
    Ok(row)
}

/// Manually register an HTTP link target (used for .strm files). Returns the opaque target id.
pub fn add_http_target(db: &Db, raw_url: &str) -> AppResult<String> {
    let url = http_url(raw_url).map_err(AppError::BadRequest)?;
    let id = random_hex(12);
    let c = db.conn.lock().map_err(|_| dberr("lock poisoned"))?;
    c.execute("INSERT INTO link_targets(id,provider,target,headers,created_at) VALUES (?1,'http',?2,'{}',?3)", params![id,url,now_unix()]).map_err(dberr)?;
    Ok(id)
}

/// Register or refresh the opaque target behind a local .strm placeholder. The URL is kept only
/// in link_targets, never copied into item metadata. Stable identity makes rescans idempotent.
pub fn upsert_http_target(db: &Db, raw_url: &str) -> AppResult<String> {
    let url = http_url(raw_url).map_err(AppError::BadRequest)?;
    let id = stable_id(&["strm-target", &url]);
    let c = db.conn.lock().map_err(|_| dberr("lock poisoned"))?;
    c.execute("INSERT INTO link_targets(id,provider,target,headers,created_at) VALUES (?1,'http',?2,'{}',?3) ON CONFLICT(id) DO UPDATE SET target=excluded.target", params![id,url,now_unix()]).map_err(dberr)?;
    Ok(id)
}

/// Drop opaque targets no longer referenced by any indexed item (deleted library or obsolete STRM).
pub fn gc_targets(db: &Db) -> AppResult<usize> {
    let referenced: Vec<String> = {
        let c = db.conn.lock().map_err(|_| dberr("lock poisoned"))?;
        let mut st = c.prepare("SELECT payload FROM items").map_err(dberr)?;
        let rows: Vec<String> = st.query_map([], |r| r.get::<_, String>(0)).map_err(dberr)?.filter_map(Result::ok).collect();
        rows.iter().filter_map(|p| serde_json::from_str::<StoredItem>(p).ok()).filter_map(|i| i.media.and_then(|m| m.link_id)).collect()
    };
    let c = db.conn.lock().map_err(|_| dberr("lock poisoned"))?;
    let targets: Vec<String> = { let mut st = c.prepare("SELECT id FROM link_targets").map_err(dberr)?; let rows = st.query_map([], |r| r.get::<_, String>(0)).map_err(dberr)?; rows.filter_map(Result::ok).collect() };
    let mut removed = 0;
    for id in targets { if !referenced.contains(&id) { removed += c.execute("DELETE FROM link_targets WHERE id=?1", params![id]).map_err(dberr)?; } }
    Ok(removed)
}

/// Resolve provider references at request time. No network request is made here except refreshing an official 115 URL.
pub async fn resolve_link(state: &AppState, link_id: &str) -> Result<ResolvedLink, String> {
    let target = get_target(&state.db, link_id).map_err(|_| "链接索引不可用".to_string())?.ok_or_else(|| "链接引用不存在或已被删除".to_string())?;
    match target.provider.as_str() {
        "http" | "strm" => Ok(ResolvedLink { url: http_url(&target.target)?, headers: Vec::new() }),
        "telegram" => {
            let source_id = target.headers.get("source_id").and_then(Value::as_str).ok_or_else(|| "Telegram 来源引用缺失".to_string())?;
            let source = get_source(&state.db, source_id).map_err(|_| "无法读取 Telegram 来源".to_string())?.ok_or_else(|| "原 Telegram 来源已删除，请重新添加来源".to_string())?;
            if source.kind != "telegram" { return Err("Telegram 来源类型已变化".into()); }
            let token = source.config.get("bot_token").and_then(Value::as_str).map(str::trim).unwrap_or("");
            if token.is_empty() { return Err("Telegram 来源缺少 Bot Token".into()); }
            let base = { let b = source.config.get("api_base").and_then(Value::as_str).unwrap_or("").trim().trim_end_matches('/'); if b.is_empty() { "https://api.telegram.org" } else { b } };
            http_url(base)?;
            let encoded: Vec<String> = target.target.split('/').map(|p| utf8_percent_encode(p, NON_ALPHANUMERIC).to_string()).collect();
            Ok(ResolvedLink { url: format!("{base}/file/bot{token}/{}", encoded.join("/")), headers: Vec::new() })
        },
        "cloud115" => {
            let source_id = target.headers.get("source_id").and_then(Value::as_str).ok_or_else(|| "115 来源引用缺失".to_string())?;
            let url = crate::automation::sources::resolve_115_source_pick(state, source_id, &target.target).await?;
            Ok(ResolvedLink { url: http_url(&url)?, headers: Vec::new() })
        },
        "openlist" => {
            let sid = target.headers.get("storage_id").and_then(Value::as_str).ok_or_else(|| "OpenList 存储引用缺失".to_string())?;
            let (url, headers) = crate::cloud::resolve_remote(state, sid, "openlist", &target.target).await?;
            Ok(ResolvedLink { url: http_url(&url)?, headers })
        },
        "cloud115_upload" => {
            let sid = target.headers.get("storage_id").and_then(Value::as_str).ok_or_else(|| "115 存储引用缺失".to_string())?;
            let (url, headers) = crate::cloud::resolve_remote(state, sid, "cloud115_upload", &target.target).await.map_err(|e| { log::warn!("115 上传回放解析失败：{e}"); e })?;
            Ok(ResolvedLink { url: http_url(&url)?, headers })
        },
        _ => Err("不支持的链接提供方".into()),
    }
}

/// Register one authorized/polled resource as a link-backed Emby item. No media bytes are written.
/// Returns true when a new item was linked, false for duplicate or unsupported library/content pairs.
pub fn ingest(state: &AppState, source: &Source, d: &crate::automation::Discovered) -> AppResult<bool> {
    let library_id = source.target_library_id.as_deref().ok_or_else(|| AppError::BadRequest("来源尚未选择目标媒体库".into()))?;
    let library = state.db.get_library(library_id)?.ok_or_else(|| AppError::BadRequest("目标媒体库不存在".into()))?;
    let name = d.file_name.as_deref().unwrap_or(d.title.as_str());
    let ext = Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let video = is_video_extension(&ext); let audio = is_audio_extension(&ext);
    if !video && !audio { return Ok(false); }
    let item_type = match (library.collection_type.as_str(), video, audio) {
        ("movies", true, _) | ("mixed", true, _) => "Movie",
        ("music", _, true) | ("mixed", _, true) => "Audio",
        _ => return Ok(false),
    };
    let is_audio_item = item_type == "Audio";
    let stem = Path::new(name).file_stem().and_then(|s| s.to_str()).unwrap_or(name);
    let (clean_title, year_hint) = title_and_year_from_stem(stem);
    let raw_title = d.title.trim();
    let title: String = if raw_title.is_empty() || raw_title.eq_ignore_ascii_case(name) || raw_title.eq_ignore_ascii_case(stem) { clean_title } else { raw_title.to_string() }.chars().take(220).collect();
    let id = stable_id(&["link", &source.id, &d.dedupe]);
    if state.db.item_exists(&id)? { return Ok(false); }
    // Metadata lookup happens before taking the write lock (find_match itself reads SQLite).
    let matched = crate::catalog::find_match(&state.db, &title, year_hint).unwrap_or(None);
    let now = now_unix();
    let mut item = StoredItem::new(id.clone(), library.id.clone(), item_type, &title);
    item.origin = "link".to_string();
    item.parent_id = Some(library.id.clone());
    item.media_type = Some(if is_audio_item { "Audio" } else { "Video" }.to_string());
    item.container = Some(ext.clone());
    item.size_bytes = d.size.unwrap_or(0).max(0);
    item.production_year = year_hint;
    item.etag = Some(id.clone());
    let mut images = Vec::new();
    if let Some(t) = matched {
        if t.overview.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false) { item.overview = t.overview.clone(); }
        if item.original_title.is_none() { item.original_title = t.original_title.clone(); }
        if item.production_year.is_none() { item.production_year = t.year; }
        if t.rating.unwrap_or(0.0) > 0.0 { item.community_rating = t.rating; }
        if t.release_date.as_deref().map(|s| !s.is_empty()).unwrap_or(false) { item.premiere_date = t.release_date.clone(); }
        let mut ids = BTreeMap::new(); ids.insert("tmdb".to_string(), t.tmdb_id.to_string()); item.provider_ids = ids;
        for (image_type, url) in [("Primary", t.poster_url.as_ref()), ("Backdrop", t.backdrop_url.as_ref())] {
            if let Some(url) = url { if http_url(url).is_ok() { images.push(ImageRef { image_type: image_type.to_string(), index: 0, path: String::new(), tag: stable_id(&["remote-image", image_type, url]), remote_url: Some(url.clone()) }); } }
        }
    }
    item.images = images;
    let mut media = MediaFile::default();
    media.path = String::new(); media.size_bytes = item.size_bytes; media.container = ext.clone(); media.etag = id.clone();
    media.streams = vec![StoredStream { index: 0, stream_type: if is_audio_item { "Audio".into() } else { "Video".into() }, ..Default::default() }];
    item.media = Some(media);
    let provider = match source.kind.as_str() { "telegram" => "telegram", "cloud115" => "cloud115", "openlist" => "openlist", "cloud115_upload" => "cloud115_upload", _ => "http" };
    let target = match provider {
        "telegram" => d.headers.get("_lumen_file_path").and_then(Value::as_str).map(str::to_string).ok_or_else(|| AppError::BadRequest("Telegram 文件引用缺失".into()))?,
        "cloud115" => d.headers.get("_lumen_pick_code").and_then(Value::as_str).map(str::to_string).ok_or_else(|| AppError::BadRequest("115 pick_code 缺失".into()))?,
        "openlist" => d.headers.get("_lumen_remote_path").and_then(Value::as_str).map(str::to_string).ok_or_else(|| AppError::BadRequest("OpenList 上传对象引用缺失".into()))?,
        "cloud115_upload" => d.headers.get("_lumen_remote_locator").and_then(Value::as_str).map(str::to_string).ok_or_else(|| AppError::BadRequest("115 上传对象引用缺失".into()))?,
        _ => http_url(&d.url).map_err(AppError::BadRequest)?,
    };
    let target_id = random_hex(12);
    let headers = match provider { "http" => json!({}), "openlist" | "cloud115_upload" => json!({"storage_id": d.headers.get("_lumen_storage_id").cloned().unwrap_or(Value::Null)}), _ => json!({"source_id": source.id}) };
    // The reference row, item row and dedupe tombstone are committed together; a failure cannot burn a feed item.
    let mut conn = state.db.conn.lock().map_err(|_| dberr("lock poisoned"))?;
    let tx = conn.transaction().map_err(dberr)?;
    let dedupe = format!("{}:{}", source.id, d.dedupe);
    let fresh = tx.execute("INSERT OR IGNORE INTO auto_seen(dedupe_key,created_at) VALUES (?1,?2)", params![dedupe, now]).map_err(dberr)?;
    if fresh == 0 { tx.rollback().ok(); return Ok(false); }
    tx.execute("INSERT INTO link_targets(id,provider,target,headers,created_at) VALUES (?1,?2,?3,?4,?5)", params![target_id,provider,target,headers.to_string(),now]).map_err(dberr)?;
    if let Some(m) = item.media.as_mut() { m.link_id = Some(target_id); }
    let payload = serde_json::to_string(&item)?;
    tx.execute("INSERT INTO items(id,library_id,parent_id,item_type,name,sort_name,production_year,series_id,season_id,album_id,index_number,is_folder,path,date_created,date_modified,payload,origin) VALUES (?1,?2,?3,?4,?5,?6,?7,NULL,NULL,NULL,NULL,0,NULL,?8,?8,?9,'link')", params![item.id,item.library_id,item.parent_id,item.item_type,item.name,item.sort_name,item.production_year,now,payload]).map_err(dberr)?;
    tx.commit().map_err(dberr)?;
    Ok(true)
}

/// Public admin projection: never returns upstream targets, credentials or query signatures.
pub fn links_overview(db: &Db, limit: i64) -> AppResult<Vec<Value>> {
    let c = db.conn.lock().map_err(|_| dberr("lock poisoned"))?;
    let mut st = c.prepare("SELECT payload FROM items WHERE origin='link' ORDER BY date_created DESC LIMIT ?1").map_err(dberr)?;
    let rows = st.query_map(params![limit.clamp(1, 500)], |r| r.get::<_, String>(0)).map_err(dberr)?.collect::<rusqlite::Result<Vec<_>>>().map_err(dberr)?;
    let mut out = Vec::new();
    for payload in rows {
        let Ok(item) = serde_json::from_str::<StoredItem>(&payload) else { continue; };
        let link_id = item.media.as_ref().and_then(|m| m.link_id.clone());
        let (provider, ready) = match link_id.as_ref() {
            Some(l) => match c.query_row("SELECT provider FROM link_targets WHERE id=?1", params![l], |r| r.get::<_, String>(0)).optional().map_err(dberr)? { Some(p) => (p, true), None => ("missing".to_string(), false) },
            None => ("none".to_string(), false),
        };
        out.push(json!({"ItemId":item.id,"Title":item.name,"ItemType":item.item_type,"LibraryId":item.library_id,"Provider":provider,"Ready":ready,"SizeBytes":item.size_bytes,"Year":item.production_year,"CreatedAt":item.date_created,"HasRemoteImage":item.images.iter().any(|i| i.remote_url.is_some())}));
    }
    Ok(out)
}

pub fn link_counts(db: &Db) -> AppResult<Value> {
    let c = db.conn.lock().map_err(|_| dberr("lock poisoned"))?;
    let items: i64 = c.query_row("SELECT COUNT(*) FROM items WHERE origin='link'", [], |r| r.get(0)).map_err(dberr)?;
    let targets: i64 = c.query_row("SELECT COUNT(*) FROM link_targets", [], |r| r.get(0)).map_err(dberr)?;
    let mut st = c.prepare("SELECT provider,COUNT(*) FROM link_targets GROUP BY provider").map_err(dberr)?;
    let mut by = serde_json::Map::new();
    for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))).map_err(dberr)? { let (k,v)=row.map_err(dberr)?; by.insert(k,json!(v)); }
    Ok(json!({"Items":items,"Targets":targets,"ByProvider":by}))
}

/// Remove a linked item only. Tombstones stay so the same feed entry is not silently re-created.
pub fn remove_link(db: &Db, item_id: &str) -> AppResult<bool> {
    let mut conn = db.conn.lock().map_err(|_| dberr("lock poisoned"))?;
    let tx = conn.transaction().map_err(dberr)?;
    let payload: Option<String> = tx.query_row("SELECT payload FROM items WHERE id=?1 AND origin='link'", params![item_id], |r| r.get(0)).optional().map_err(dberr)?;
    let Some(payload) = payload else { tx.rollback().ok(); return Ok(false); };
    let item: StoredItem = serde_json::from_str(&payload)?;
    if let Some(link_id) = item.media.as_ref().and_then(|m| m.link_id.clone()) { tx.execute("DELETE FROM link_targets WHERE id=?1", params![link_id]).map_err(dberr)?; }
    tx.execute("DELETE FROM user_item_data WHERE item_id=?1", params![item_id]).map_err(dberr)?;
    tx.execute("DELETE FROM items WHERE id=?1 AND origin='link'", params![item_id]).map_err(dberr)?;
    tx.commit().map_err(dberr)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_non_http_targets() {
        assert!(http_url("file:///etc/passwd").is_err());
        assert!(http_url("javascript:alert(1)").is_err());
        assert_eq!(http_url(" https://example.test/a.mp4 ").unwrap(), "https://example.test/a.mp4");
    }
}
