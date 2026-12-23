//! Post-watch leases and ownership-tracked reclamation. Only artifacts explicitly recorded as
//! created by Lumen can be removed. Linked media, pre-existing local files and account-owned
//! cloud files are never placed in the deletion ledger.
use crate::db::Db;
use crate::error::{AppError, AppResult};
use crate::models::StoredItem;
use crate::state::AppState;
use crate::timeutil::now_unix;
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const RETRY_SECS: i64 = 30;
const DEFAULT_GRACE: u64 = 1800;
const DEFAULT_IDLE: u64 = 7200;

fn dberr(e: impl std::fmt::Display) -> AppError { AppError::Internal(format!("lifecycle database: {e}")) }
pub fn init_schema(db: &Db) -> AppResult<()> {
    let c = db.conn.lock().map_err(|_| dberr("lock poisoned"))?;
    c.execute_batch("CREATE TABLE IF NOT EXISTS lifecycle_leases (
        item_id TEXT PRIMARY KEY, library_id TEXT NOT NULL DEFAULT '', title TEXT NOT NULL DEFAULT '', origin TEXT NOT NULL DEFAULT '',
        state TEXT NOT NULL DEFAULT 'active', first_seen INTEGER NOT NULL, last_access INTEGER NOT NULL, stopped_at INTEGER,
        access_count INTEGER NOT NULL DEFAULT 1, reclaim_count INTEGER NOT NULL DEFAULT 0, bytes_saved INTEGER NOT NULL DEFAULT 0
      );
      CREATE TABLE IF NOT EXISTS lifecycle_owned (
        id INTEGER PRIMARY KEY AUTOINCREMENT, item_id TEXT NOT NULL, kind TEXT NOT NULL, path TEXT NOT NULL, origin TEXT NOT NULL,
        size_bytes INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL, state TEXT NOT NULL DEFAULT 'active', reclaimed_at INTEGER,
        UNIQUE(kind,path)
      );
      CREATE INDEX IF NOT EXISTS idx_lifecycle_owned_item ON lifecycle_owned(item_id,state);").map_err(dberr)?;
    Ok(())
}

#[derive(Debug, Clone)]
struct Policy { enabled: bool, reclaim_downloads: bool, reclaim_subtitles: bool, reclaim_remote: bool, grace_secs: u64, idle_secs: u64 }
impl Policy {
    fn read(db: &Db) -> AppResult<Self> {
        let get = |k: &str| db.get_setting(k).ok().flatten().unwrap_or_default();
        Ok(Self {
            enabled: get("lifecycle_enabled") != "0",
            reclaim_downloads: get("lifecycle_reclaim_downloads") == "1",
            reclaim_subtitles: get("lifecycle_reclaim_subtitles") == "1",
            reclaim_remote: get("lifecycle_reclaim_remote") == "1",
            grace_secs: get("lifecycle_grace_secs").parse::<u64>().unwrap_or(DEFAULT_GRACE).min(604_800),
            idle_secs: get("lifecycle_idle_secs").parse::<u64>().unwrap_or(DEFAULT_IDLE).min(604_800),
        })
    }
    fn json(&self) -> Value { json!({"Enabled": self.enabled, "ReclaimDownloads": self.reclaim_downloads, "ReclaimSubtitles": self.reclaim_subtitles, "ReclaimRemote": self.reclaim_remote, "GraceSeconds": self.grace_secs, "IdleSeconds": self.idle_secs}) }
    fn allows(&self, kind: &str) -> bool { self.enabled && ((kind == "media" && self.reclaim_downloads) || (kind == "subtitle" && self.reclaim_subtitles) || (kind == "remote" && self.reclaim_remote)) }
}
#[derive(Debug, Clone)]
struct Access { last_access: i64, active: bool, stopped_at: Option<i64> }
struct Inner { policy: Policy, access: HashMap<String, Access> }

/// Process-local low-cost lease state. Range requests only update this small map; durable rows
/// change on lifecycle transitions, not on every byte range.
pub struct Lifecycle { inner: Mutex<Inner> }
pub struct Due { pub item_id: String, pub reason: &'static str }
pub struct SweepReport { pub reclaimed: usize, pub bytes: u64, pub errors: Vec<String> }
#[derive(Debug, Clone)]
struct Owned { id: i64, kind: String, path: String }

impl Lifecycle {
    pub fn new(db: &Db) -> AppResult<Self> {
        let policy = Policy::read(db)?;
        let mut access = HashMap::new();
        if policy.enabled {
            let c = db.conn.lock().map_err(|_| dberr("lock poisoned"))?;
            let mut st = c.prepare("SELECT item_id,state,last_access,stopped_at FROM lifecycle_leases WHERE state IN ('active','grace')").map_err(dberr)?;
            let rows = st.query_map([], |r| Ok((r.get::<_,String>(0)?, r.get::<_,String>(1)?, r.get::<_,i64>(2)?, r.get::<_,Option<i64>>(3)?))).map_err(dberr)?;
            for row in rows.flatten() { access.insert(row.0, Access { active: row.1 == "active", last_access: row.2, stopped_at: row.3 }); }
        }
        Ok(Self { inner: Mutex::new(Inner { policy, access }) })
    }
}

fn current_policy(state: &AppState) -> Option<Policy> { state.lifecycle.inner.lock().ok().map(|i| i.policy.clone()) }
pub fn enabled(state: &AppState) -> bool { current_policy(state).map(|p| p.enabled).unwrap_or(false) }

/// Reload settings into memory. Disabling pauses all leases without deleting anything; resources
/// are never reclaimed while disabled and paused leases need a fresh playback to be armed again.
pub fn refresh_policy(state: &AppState) -> AppResult<()> {
    let new = Policy::read(&state.db)?;
    let prev = state.lifecycle.inner.lock().map_err(|_| dberr("lock poisoned"))?.policy.clone();
    // Withdrawing master or a resource-class permission must also detach in-memory leases.
    // Otherwise an old grace timer could later see the withdrawn class, skip its files,
    // and still mark the lease reclaimed while owned bytes remain on disk.
    let restricted = (prev.enabled && !new.enabled)
        || (prev.reclaim_downloads && !new.reclaim_downloads)
        || (prev.reclaim_subtitles && !new.reclaim_subtitles)
        || (prev.reclaim_remote && !new.reclaim_remote);
    if restricted {
        let c = state.db.conn.lock().map_err(|_| dberr("lock poisoned"))?;
        c.execute("UPDATE lifecycle_leases SET state='paused',stopped_at=NULL WHERE state IN ('active','grace')", []).map_err(dberr)?;
        drop(c);
        if let Ok(mut inner) = state.lifecycle.inner.lock() { inner.policy = new; inner.access.clear(); }
        return Ok(());
    }
    if let Ok(mut inner) = state.lifecycle.inner.lock() { inner.policy = new; }
    Ok(())
}

/// Record playback access without a database write on every range. Returns silently when disabled.
pub fn note_access(state: &AppState, item: &StoredItem) {
    let now = now_unix();
    {
        let Ok(mut inner) = state.lifecycle.inner.lock() else { return; };
        if !inner.policy.enabled { return; }
        if let Some(a) = inner.access.get_mut(&item.id) { a.last_access = now; a.active = true; a.stopped_at = None; return; }
        inner.access.insert(item.id.clone(), Access { last_access: now, active: true, stopped_at: None });
    }
    let changed = (|| -> AppResult<()> {
        let c = state.db.conn.lock().map_err(|_| dberr("lock poisoned"))?;
        c.execute("INSERT INTO lifecycle_leases(item_id,library_id,title,origin,state,first_seen,last_access,stopped_at,access_count) VALUES (?1,?2,?3,?4,'active',?5,?5,NULL,1) ON CONFLICT(item_id) DO UPDATE SET state='active',last_access=excluded.last_access,stopped_at=NULL,access_count=lifecycle_leases.access_count+1", params![item.id,item.library_id,item.name,item.origin,now]).map_err(dberr)?;
        Ok(())
    })();
    if let Err(e) = changed {
        log::warn!("lifecycle lease persist: {e}");
        if let Ok(mut inner) = state.lifecycle.inner.lock() { inner.access.remove(&item.id); }
    }
}

/// Called by Emby when playback starts. A client may request bytes before or without this event.
pub fn started(state: &AppState, item_id: &str) {
    if !enabled(state) { return; }
    let present = state.lifecycle.inner.lock().ok().map(|i| i.access.contains_key(item_id)).unwrap_or(false);
    if !present { if let Ok(Some(item)) = state.db.get_item(item_id) { note_access(state, &item); } }
    let now = now_unix();
    let updated = state.lifecycle.inner.lock().ok().map(|mut i| { if let Some(a) = i.access.get_mut(item_id) { a.last_access=now; a.active=true; a.stopped_at=None; true } else { false } }).unwrap_or(false);
    if updated { if let Ok(c)=state.db.conn.lock() { let _=c.execute("UPDATE lifecycle_leases SET state='active',last_access=?1,stopped_at=NULL WHERE item_id=?2",params![now,item_id]); } }
}
/// Progress is frequent. Refresh the in-memory lease; durable stopped/start transitions provide recovery.
pub fn progress(state: &AppState, item_id: Option<&str>) {
    if !enabled(state) { return; }
    if let Some(id) = item_id {
        let now = now_unix();
        let found = state.lifecycle.inner.lock().ok().map(|mut i| { if let Some(a)=i.access.get_mut(id) { a.last_access=now; a.active=true; a.stopped_at=None; true } else { false } }).unwrap_or(false);
        if !found { if let Ok(Some(item))=state.db.get_item(id) { note_access(state,&item); } }
    }
}
/// Playback stopped: start the post-watch grace period. Reclamation remains asynchronous.
pub fn stopped(state: &AppState, item_id: Option<&str>) {
    let Some(id) = item_id else { return; };
    if !enabled(state) { return; }
    let now = now_unix();
    let found = state.lifecycle.inner.lock().ok().map(|mut i| { if let Some(a)=i.access.get_mut(id) { a.last_access=now; a.active=false; a.stopped_at=Some(now); true } else { false } }).unwrap_or(false);
    if !found {
        let persisted: bool = (|| -> AppResult<bool> {
            let c=state.db.conn.lock().map_err(|_| dberr("lock poisoned"))?;
            Ok(c.query_row("SELECT state FROM lifecycle_leases WHERE item_id=?1",params![id],|r| r.get::<_,String>(0)).optional().map_err(dberr)?.map(|s| matches!(s.as_str(),"active"|"grace")).unwrap_or(false))
        })().unwrap_or(false);
        // Late stopped events for an already reclaimed lease must not create a new lease.
        if persisted { if let Ok(mut inner)=state.lifecycle.inner.lock() { inner.access.insert(id.to_string(),Access{last_access:now,active:false,stopped_at:Some(now)}); } } else { return; }
    }
    if let Ok(c)=state.db.conn.lock() { let _=c.execute("UPDATE lifecycle_leases SET state='grace',last_access=?1,stopped_at=?1 WHERE item_id=?2",params![now,id]); }
}

/// Register a file only when Lumen itself downloaded it under an opted-in ephemeral policy.
pub fn register_download(state: &AppState, library_id: &str, path: &Path) {
    let Some(p)=current_policy(state) else { return; };
    if !(p.enabled && p.reclaim_downloads) { return; }
    register(state, None, library_id, "media", path, "download");
}
pub fn register_subtitle(state: &AppState, item_id: &str, path: &Path) {
    let Some(p)=current_policy(state) else { return; };
    if !(p.enabled && p.reclaim_subtitles) { return; }
    register(state, Some(item_id), "", "subtitle", path, "subtitle_provider");
}
/// Track only cloud copies created by Lumen, and only while remote reclamation is enabled.
/// The returned flag records that deletion is authorized against this exact owned object.
pub fn register_remote(state: &AppState, item_id: &str, storage_id: &str, provider: &str, locator: &str, size: u64) -> AppResult<bool> {
    let Some(p)=current_policy(state) else { return Ok(false); };
    if !(p.enabled && p.reclaim_remote) { return Ok(false); }
    if state.db.get_item(item_id)?.is_none() { return Ok(false); }
    let key = crate::cloud::remote_locator(storage_id, provider, locator);
    let origin = if provider == "openlist" { "openlist_upload" } else { "cloud115_upload" };
    let c=state.db.conn.lock().map_err(|_| dberr("lock poisoned"))?;
    c.execute("INSERT INTO lifecycle_owned(item_id,kind,path,origin,size_bytes,created_at,state) VALUES (?1,'remote',?2,?3,?4,?5,'active') ON CONFLICT(kind,path) DO UPDATE SET item_id=excluded.item_id,origin=excluded.origin,size_bytes=excluded.size_bytes,state='active',reclaimed_at=NULL",params![item_id,key,origin,size.min(i64::MAX as u64) as i64,now_unix()]).map_err(dberr)?;
    Ok(true)
}
fn register(state: &AppState, known_item: Option<&str>, library_id: &str, kind: &str, path: &Path, origin: &str) {
    let canonical = match std::fs::canonicalize(path) { Ok(p) => p, Err(e) => { log::warn!("lifecycle ledger skipped {}: {e}", path.display()); return; } };
    let size = std::fs::metadata(&canonical).map(|m| m.len().min(i64::MAX as u64) as i64).unwrap_or(0);
    let item_id = if let Some(id)=known_item { id.to_string() } else {
        let Ok(items)=state.db.list_items_by_library(library_id) else { return; };
        let Some(found)=items.into_iter().find(|i| !i.is_remote() && i.media.as_ref().map(|m| { let mp=Path::new(&m.path); mp==canonical || std::fs::canonicalize(mp).map(|p| p==canonical).unwrap_or(false) }).unwrap_or(false)) else {
            log::warn!("lifecycle ledger: downloaded item not found for {}", path.display()); return;
        };
        found.id
    };
    let stored = canonical.to_string_lossy().to_string();
    let result=(|| -> AppResult<()> { let c=state.db.conn.lock().map_err(|_| dberr("lock poisoned"))?; c.execute("INSERT INTO lifecycle_owned(item_id,kind,path,origin,size_bytes,created_at,state) VALUES (?1,?2,?3,?4,?5,?6,'active') ON CONFLICT(kind,path) DO UPDATE SET item_id=excluded.item_id,origin=excluded.origin,size_bytes=excluded.size_bytes,state='active',reclaimed_at=NULL",params![item_id,kind,stored,origin,size,now_unix()]).map_err(dberr)?; Ok(()) })();
    match result { Ok(())=>log::info!("回收账本登记：{kind} {size} 字节，条目 {item_id}"), Err(e)=>log::warn!("lifecycle ledger persist: {e}") }
}

/// Claim elapsed leases for this single cooperative worker. Removing them from memory atomically
/// prevents duplicate reclamation; a failed file deletion is re-queued with a short retry delay.
pub async fn sweep(state: &AppState) -> SweepReport {
    let now=now_unix();
    let due = {
        let Ok(mut inner)=state.lifecycle.inner.lock() else { return SweepReport{reclaimed:0,bytes:0,errors:vec!["lease lock unavailable".into()]} };
        if !inner.policy.enabled { return SweepReport{reclaimed:0,bytes:0,errors:Vec::new()}; }
        let grace=inner.policy.grace_secs as i64; let idle=inner.policy.idle_secs as i64;
        let mut keys=Vec::new();
        for (id,a) in &inner.access {
            let is_due = if a.active { now.saturating_sub(a.last_access) >= idle } else { a.stopped_at.map(|t| now.saturating_sub(t) >= grace).unwrap_or(false) };
            if is_due { keys.push(id.clone()); }
        }
        let mut due=Vec::new();
        for id in keys { if let Some(a)=inner.access.remove(&id) { due.push((Due{item_id:id,reason:if a.active{"idle_timeout"}else{"playback_stopped"}},a)); } }
        due
    };
    let mut report=SweepReport{reclaimed:0,bytes:0,errors:Vec::new()};
    for (d,_a) in due {
        match reclaim_due(state,&d,now).await {
            Ok(Some(bytes))=>{report.reclaimed+=1;report.bytes+=bytes;log::info!("已回收条目 {}（{}），释放 {} 字节",d.item_id,d.reason,bytes);}
            Ok(None)=>{}
            Err(e)=>{
                log::warn!("回收条目 {} 暂未完成：{e}",d.item_id);report.errors.push(format!("{}: {e}",d.item_id));
                if let Ok(mut inner)=state.lifecycle.inner.lock() {
                    if inner.policy.enabled { let grace=inner.policy.grace_secs as i64; inner.access.insert(d.item_id.clone(),Access{last_access:now,active:false,stopped_at:Some(now+RETRY_SECS-grace)}); }
                }
            }
        }
    }
    report
}

fn active_resources(state:&AppState,item_id:&str)->AppResult<Vec<Owned>> {
    let c=state.db.conn.lock().map_err(|_| dberr("lock poisoned"))?;
    let mut st=c.prepare("SELECT id,kind,path FROM lifecycle_owned WHERE item_id=?1 AND state='active' ORDER BY CASE kind WHEN 'subtitle' THEN 0 ELSE 1 END,id").map_err(dberr)?;
    let rows=st.query_map(params![item_id],|r| Ok(Owned{id:r.get(0)?,kind:r.get(1)?,path:r.get(2)?})).map_err(dberr)?;
    let mut out=Vec::new(); for row in rows { out.push(row.map_err(dberr)?); } Ok(out)
}

async fn remove_owned(stored:&str)->Result<(u64,bool),String> {
    let p=Path::new(stored);
    let meta=match tokio::fs::symlink_metadata(p).await { Ok(m)=>m, Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Ok((0,false)), Err(e)=>return Err(format!("无法检查受管文件：{e}")) };
    if meta.file_type().is_symlink() || !meta.is_file() { return Err("受管路径不再指向普通文件，拒绝删除".into()); }
    let canonical=tokio::fs::canonicalize(p).await.map_err(|e|format!("无法确认受管文件：{e}"))?;
    if canonical != PathBuf::from(stored) { return Err("受管路径发生变化，拒绝删除".into()); }
    let bytes=meta.len();
    match tokio::fs::remove_file(&canonical).await { Ok(())=>Ok((bytes,true)), Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok((bytes,false)), Err(e)=>Err(format!("文件可能仍被播放器占用：{e}")) }
}

async fn reclaim_due(state:&AppState,due:&Due,now:i64)->Result<Option<u64>,String> {
    let Some(pol)=current_policy(state) else { return Err("lease policy unavailable".into()); };
    if !pol.enabled {
        if let Ok(mut inner)=state.lifecycle.inner.lock() { if inner.policy.enabled { inner.access.insert(due.item_id.clone(),Access{last_access:now,active:true,stopped_at:None}); } }
        return Ok(None);
    }
    let resources=active_resources(state,&due.item_id).map_err(|e|e.to_string())?;
    let mut saved=0u64; let mut failures=Vec::new(); let mut media_deleted=false; let mut remote_done=false; let mut protected=false;
    for res in resources {
        if !pol.allows(&res.kind) { protected=true; continue; }
        let removal = if res.kind == "remote" { crate::cloud::delete_remote(state, &res.path).await } else { remove_owned(&res.path).await };
        match removal {
            Ok((bytes,existed))=>{
                saved+=bytes;
                let c=state.db.conn.lock().map_err(|_| "database lock unavailable".to_string())?;
                c.execute("UPDATE lifecycle_owned SET state=?1,reclaimed_at=?2 WHERE id=?3",params![if existed{"reclaimed"}else{"missing"},now,res.id]).map_err(|e|format!("账本更新失败：{e}"))?;
                drop(c);
                if res.kind=="subtitle" { cleanup_subtitle_metadata(state,&due.item_id,&res.path,now); }
                else if res.kind=="media" && existed { media_deleted=true; }
                else if res.kind=="remote" { remote_done=true; }
            }
            Err(e)=>failures.push(e),
        }
    }
    if media_deleted { cleanup_media_item(state,&due.item_id); }
    if remote_done { cleanup_remote_item(state,&due.item_id); }
    if protected {
        // A concurrent policy update may have withdrawn this class after the lease was claimed.
        // Preserve remaining owned resources and disarm the lease until a fresh playback.
        if let Ok(c)=state.db.conn.lock() { let _=c.execute("UPDATE lifecycle_leases SET state='paused',stopped_at=NULL WHERE item_id=?1 AND state IN ('active','grace')",params![due.item_id]); }
        if !failures.is_empty() { return Err(failures.join("；")); }
        return Ok(None);
    }
    if !failures.is_empty() { return Err(failures.join("；")); }
    let c=state.db.conn.lock().map_err(|_| "database lock unavailable".to_string())?;
    c.execute("UPDATE lifecycle_leases SET state='reclaimed',reclaim_count=reclaim_count+1,bytes_saved=bytes_saved+?1,last_access=?2,stopped_at=NULL WHERE item_id=?3",params![saved as i64,now,due.item_id]).map_err(|e|format!("租约更新失败：{e}"))?;
    Ok(Some(saved))
}

fn comparable_path(s:&str)->&str { s.strip_prefix("\\\\?\\").unwrap_or(s) }
fn same_stored_path(a:&str,b:&str)->bool { #[cfg(windows)] { comparable_path(a).eq_ignore_ascii_case(comparable_path(b)) } #[cfg(not(windows))] { a==b } }
fn cleanup_subtitle_metadata(state:&AppState,item_id:&str,path:&str,now:i64) {
    if let Ok(Some(mut item))=state.db.get_item(item_id) {
        if let Some(media)=item.media.as_mut() { let before=media.subtitles.len(); media.subtitles.retain(|s| !same_stored_path(&s.path,path)); if media.subtitles.len()!=before { item.date_modified=now; let _=state.db.upsert_item(&item); } }
    }
    if let Ok(c)=state.db.conn.lock() { let plain=comparable_path(path); let _=c.execute("UPDATE subtitle_jobs SET status='reclaimed',error='看完已回收；下次排队时可重新获取',updated_at=?1 WHERE (file_path=?2 OR file_path=?3) AND status='completed'",params![now,path,plain]); }
}
/// Remove only index rows for the file just reclaimed. No library scan is launched.
fn cleanup_media_item(state:&AppState,item_id:&str) {
    let Ok(Some(item))=state.db.get_item(item_id) else { return; };
    if item.is_remote() { return; }
    if let Err(e)=state.db.delete_item(item_id) { log::warn!("回收后清理索引失败：{e}"); return; }
    if let Ok(c)=state.db.conn.lock() {
        let delete_if_empty=|parent:&str,child_type:&str| {
            let count:i64=c.query_row("SELECT COUNT(*) FROM items WHERE parent_id=?1 AND item_type=?2",params![parent,child_type],|r|r.get(0)).unwrap_or(1);
            if count==0 { let _=c.execute("DELETE FROM user_item_data WHERE item_id=?1",params![parent]); let _=c.execute("DELETE FROM items WHERE id=?1",params![parent]); }
        };
        match item.item_type.as_str() {
            "Audio" => {
                if let Some(album)=item.album_id.clone().or_else(||item.parent_id.clone()) {
                    let artist:Option<String>=c.query_row("SELECT parent_id FROM items WHERE id=?1 AND item_type='MusicAlbum'",params![album],|r|r.get(0)).optional().unwrap_or(None);
                    delete_if_empty(&album,"Audio");
                    if let Some(a)=artist { delete_if_empty(&a,"MusicAlbum"); }
                }
            }
            "Episode" => {
                if let Some(season)=item.parent_id.clone() { delete_if_empty(&season,"Episode"); }
                if let Some(series)=item.series_id.clone() { let any: i64=c.query_row("SELECT COUNT(*) FROM items WHERE (parent_id=?1 OR series_id=?1) AND id!=?1 AND item_type IN ('Season','Episode')",params![series],|r|r.get(0)).unwrap_or(1); if any==0 { let _=c.execute("DELETE FROM user_item_data WHERE item_id=?1",params![series]); let _=c.execute("DELETE FROM items WHERE id=?1",params![series]); } }
            }
            _ => {}
        }
    }
}

fn cleanup_remote_item(state:&AppState,item_id:&str){let _=crate::links::remove_link(&state.db,item_id);}
/// Explicit admin reclaim of one tracked remote copy, still guarded by exact remote ownership checks.
pub async fn reclaim_remote_now(state:&AppState,item_id:&str)->Result<u64,String>{
    let owned:Option<(i64,String)>= {let c=state.db.conn.lock().map_err(|_|"database lock unavailable".to_string())?;c.query_row("SELECT id,path FROM lifecycle_owned WHERE kind='remote' AND item_id=?1 AND state='active' ORDER BY id DESC LIMIT 1",params![item_id],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(|e|e.to_string())?};
    let (id,path)=owned.ok_or_else(||"没有由 Lumen 持有且可回收的临时远端副本（保留策略或回收策略未启用）".to_string())?;
    let (bytes,existed)=crate::cloud::delete_remote(state,&path).await?;
    let now=now_unix();
    {
        // Ownership and lease accounting commit together; a failed transaction leaves the reclaim retryable.
        let mut c=state.db.conn.lock().map_err(|_|"database lock unavailable".to_string())?;
        let tx=c.transaction().map_err(|e|format!("账本事务启动失败：{e}"))?;
        tx.execute("UPDATE lifecycle_owned SET state=?1,reclaimed_at=?2 WHERE id=?3",params![if existed{"reclaimed"}else{"missing"},now,id]).map_err(|e|format!("账本更新失败：{e}"))?;
        tx.execute("UPDATE lifecycle_leases SET state='reclaimed',reclaim_count=reclaim_count+1,bytes_saved=bytes_saved+?1,last_access=?2,stopped_at=NULL WHERE item_id=?3",params![bytes.min(i64::MAX as u64) as i64,now,item_id]).map_err(|e|format!("租约更新失败：{e}"))?;
        tx.commit().map_err(|e|format!("账本提交失败：{e}"))?;
    }
    if let Ok(mut inner)=state.lifecycle.inner.lock(){inner.access.remove(item_id);}
    cleanup_remote_item(state,item_id);
    Ok(bytes)
}
/// Compact console projection. Active/grace is overlaid from the live lease map.
pub fn overview(state:&AppState)->AppResult<Value> {
    let live:HashMap<String,Access>=state.lifecycle.inner.lock().map_err(|_|dberr("lock poisoned"))?.access.iter().map(|(k,v)|(k.clone(),v.clone())).collect();
    let c=state.db.conn.lock().map_err(|_|dberr("lock poisoned"))?;
    let mut leases=Vec::new();
    {
        let mut st=c.prepare("SELECT item_id,library_id,title,origin,state,first_seen,last_access,stopped_at,access_count,reclaim_count,bytes_saved FROM lifecycle_leases ORDER BY last_access DESC LIMIT 150").map_err(dberr)?;
        let rows=st.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,String>(4)?,r.get::<_,i64>(5)?,r.get::<_,i64>(6)?,r.get::<_,Option<i64>>(7)?,r.get::<_,i64>(8)?,r.get::<_,i64>(9)?,r.get::<_,i64>(10)?))).map_err(dberr)?;
        for row in rows { let (id,library_id,title,origin,mut st_name,first_seen,last_access,stopped_at,access_count,reclaim_count,bytes_saved)=row.map_err(dberr)?; if let Some(a)=live.get(&id) { st_name=if a.active{"playing".into()}else{"grace".into()}; } leases.push(json!({"ItemId":id,"LibraryId":library_id,"Title":title,"Origin":origin,"State":st_name,"FirstSeen":first_seen,"LastAccess":last_access,"StoppedAt":stopped_at,"AccessCount":access_count,"ReclaimCount":reclaim_count,"BytesSaved":bytes_saved})); }
    }
    let mut resources=Vec::new();
    {
        let mut st=c.prepare("SELECT id,item_id,kind,path,origin,size_bytes,created_at,state,reclaimed_at FROM lifecycle_owned ORDER BY id DESC LIMIT 150").map_err(dberr)?;
        let rows=st.query_map([],|r|Ok(json!({"Id":r.get::<_,i64>(0)?,"ItemId":r.get::<_,String>(1)?,"Kind":r.get::<_,String>(2)?,"Path":r.get::<_,String>(3)?,"Origin":r.get::<_,String>(4)?,"SizeBytes":r.get::<_,i64>(5)?,"CreatedAt":r.get::<_,i64>(6)?,"State":r.get::<_,String>(7)?,"ReclaimedAt":r.get::<_,Option<i64>>(8)?}))).map_err(dberr)?; for row in rows { resources.push(row.map_err(dberr)?); }
    }
    let total_leases:i64=c.query_row("SELECT COUNT(*) FROM lifecycle_leases",[],|r|r.get(0)).map_err(dberr)?;
    let total_reclaimed:i64=c.query_row("SELECT COUNT(*) FROM lifecycle_leases WHERE reclaim_count>0",[],|r|r.get(0)).map_err(dberr)?;
    let bytes_saved:i64=c.query_row("SELECT COALESCE(SUM(bytes_saved),0) FROM lifecycle_leases",[],|r|r.get(0)).map_err(dberr)?;
    let owned_active:i64=c.query_row("SELECT COUNT(*) FROM lifecycle_owned WHERE state='active'",[],|r|r.get(0)).map_err(dberr)?;
    let owned_bytes:i64=c.query_row("SELECT COALESCE(SUM(size_bytes),0) FROM lifecycle_owned WHERE state='active'",[],|r|r.get(0)).map_err(dberr)?;
    drop(c);
    let active=live.values().filter(|a|a.active).count(); let waiting=live.values().filter(|a|!a.active).count();
    Ok(json!({"Policy":current_policy(state).map(|p|p.json()).unwrap_or(Value::Null),"Leases":leases,"Resources":resources,"Totals":{"Leases":total_leases,"Active":active,"WaitingGrace":waiting,"Reclaimed":total_reclaimed,"OwnedResources":owned_active,"ReclaimableBytes":owned_bytes,"BytesSaved":bytes_saved}}))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn test_db(name:&str)->(Db,PathBuf) { let p=std::env::temp_dir().join(format!("lumen-lifecycle-{}-{}.db",name,std::process::id())); let _=std::fs::remove_file(&p); let db=Db::open(&p).unwrap(); (db,p) }
    #[test] fn policy_defaults_clamps_and_disabled_by_resource_toggle() {
        let (db,path)=test_db("policy"); init_schema(&db).unwrap(); db.set_setting("lifecycle_grace_secs","99999999").unwrap(); let p=Policy::read(&db).unwrap(); assert!(p.enabled); assert!(!p.reclaim_downloads); assert!(!p.reclaim_subtitles); assert!(!p.allows("media")); assert!(!p.allows("subtitle")); assert_eq!(p.grace_secs,604_800);
        let _lc=Lifecycle::new(&db).unwrap(); drop(db); let _=std::fs::remove_file(path);
    }
    #[test] fn owned_deletion_refuses_directories_and_missing_paths() {
        let root=std::env::temp_dir().join(format!("lumen-lifecycle-files-{}",std::process::id())); let _=std::fs::remove_dir_all(&root); std::fs::create_dir_all(&root).unwrap(); let file=root.join("ephemeral.srt"); std::fs::write(&file,"subtitle").unwrap(); let canon=std::fs::canonicalize(&file).unwrap(); let rt=tokio::runtime::Runtime::new().unwrap();
        let (n,existed)=rt.block_on(remove_owned(&canon.to_string_lossy())).unwrap(); assert!(existed); assert_eq!(n,8); assert!(!file.exists());
        let (n,existed)=rt.block_on(remove_owned(&canon.to_string_lossy())).unwrap(); assert!(!existed); assert_eq!(n,0);
        assert!(rt.block_on(remove_owned(&root.to_string_lossy())).is_err());
        let _=std::fs::remove_dir_all(&root);
    }
}