//! JSON management API for the Chinese LAN console. Secrets are write-only: responses expose
//! configuration state but never return bot tokens, OAuth tokens, API keys or passwords.
use super::{automation_counts, delete_source, get_job, get_source, list_jobs, list_sources, list_subtitle_jobs, poll_source, redact_error, remove_job, retry_job, save_source, subtitles, Source};
use crate::auth::AuthCtx;
use crate::error::{AppError, AppResult};
use crate::params::{json_bool, json_get_ci, json_str};
use crate::state::AppState;
use crate::timeutil::now_unix;
use crate::util::random_hex;
use axum::body::Bytes;
use axum::extract::{Extension, Path, State};
use axum::Json;
use rusqlite::params;
use serde_json::{json, Map, Value};
use std::sync::Arc;

fn require_admin(ctx: &AuthCtx) -> AppResult<()> { if ctx.is_admin() { Ok(()) } else { Err(AppError::Forbidden("仅管理员可管理自动化".into())) } }
fn body_value(body: &Bytes) -> AppResult<Value> { if body.is_empty() { return Ok(json!({})); } serde_json::from_slice(body).map_err(|_| AppError::BadRequest("请求体必须是 JSON".into())) }
fn db_err(e: impl std::fmt::Display) -> AppError { AppError::Internal(format!("automation api database: {e}")) }

fn sanitize_source(s: &Source) -> Value {
    let mut config = s.config.clone();
    let mut configured = Vec::new();
    if let Some(map) = config.as_object_mut() {
        for key in ["bot_token", "access_token"] {
            if map.remove(key).is_some() { configured.push(key); }
        }
    }
    json!({"Id":s.id,"Kind":s.kind,"Name":s.name,"Config":config,"ConfiguredSecrets":configured,"Enabled":s.enabled,"TargetLibraryId":s.target_library_id,"CreatedAt":s.created_at,"LastPollAt":s.last_poll_at,"LastError":s.last_error})
}

fn redact_telegram_url(url: &str) -> String {
    for marker in ["/file/bot", "/bot"] {
        if let Some(idx) = url.rfind(marker) {
            let rest = &url[idx + marker.len()..];
            return match rest.find('/') { Some(slash) => format!("{}{}***/{}", &url[..idx], marker, &rest[slash + 1..]), None => "Telegram 文件接口（已隐藏令牌）".to_string() };
        }
    }
    "Telegram 文件接口（已隐藏）".to_string()
}

fn sanitize_job(j: &super::Job) -> Value {
    let url = if j.kind == "telegram" { redact_telegram_url(&j.url) } else if j.kind == "cloud115" { "115 官方临时下载地址（已隐藏）".to_string() } else { j.url.clone() };
    json!({"Id":j.id,"SourceId":j.source_id,"Kind":j.kind,"Title":j.title,"Url":url,"FileName":j.file_name,"TargetLibraryId":j.target_library_id,"Status":j.status,"BytesTotal":j.bytes_total,"BytesDone":j.bytes_done,"Attempts":j.attempts,"Error":j.error.as_deref().map(|e| redact_error(&j.kind, &j.url, e)),"TargetPath":j.target_path,"CreatedAt":j.created_at,"UpdatedAt":j.updated_at,"FinishedAt":j.finished_at})
}

fn settings_view(state: &Arc<AppState>) -> Value {
    let get = |k: &str| state.db.get_setting(k).ok().flatten().unwrap_or_default();
    json!({
        "OpenSubtitlesApiKeyConfigured": !get("os_api_key").trim().is_empty(),
        "OpenSubtitlesUsername": get("os_username"),
        "OpenSubtitlesPasswordConfigured": !get("os_password").is_empty(),
        "OpenSubtitlesApiBase": get("os_api_base"),
        "AssrtTokenConfigured": !get("assrt_token").trim().is_empty(),
        "AssrtApiBase": get("assrt_api_base"),
        "AutoSubtitles": get("auto_subtitles") == "1",
        "PollSeconds": state.config.automation_poll_secs,
        "MaxDownloadMiB": state.config.max_download_bytes / 1048576,
        "DefaultLanguages": state.config.subtitle_languages.join(","),
        "TmdbApiKeyConfigured": !get("tmdb_api_key").trim().is_empty(),
        "TmdbLanguage": if get("tmdb_language").is_empty() { "zh-CN".to_string() } else { get("tmdb_language") },
        "TmdbRegion": get("tmdb_region"),
        "TmdbApiBase": get("tmdb_api_base"),
        "TmdbImageBase": get("tmdb_image_base"),
        "LifecycleEnabled": get("lifecycle_enabled") != "0",
        "LifecycleReclaimDownloads": get("lifecycle_reclaim_downloads") == "1",
        "LifecycleReclaimSubtitles": get("lifecycle_reclaim_subtitles") == "1",
        "LifecycleReclaimRemote": get("lifecycle_reclaim_remote") == "1",
        "LifecycleGraceSeconds": get("lifecycle_grace_secs").parse::<i64>().unwrap_or(1800),
        "LifecycleIdleSeconds": get("lifecycle_idle_secs").parse::<i64>().unwrap_or(7200),
        // Credentials are write-only: report whether access is available, never echo secret material.
        "SubsonicEnabled": get("subsonic_enabled") == "1",
        "SubsonicUsername": if get("subsonic_username").trim().is_empty() { state.config.local_user_name.clone() } else { get("subsonic_username") },
        "SubsonicPasswordConfigured": !get("subsonic_password").is_empty()
    })
}

fn automation_view(state: &Arc<AppState>) -> AppResult<Value> {
    Ok(json!({
        "Sources": list_sources(&state.db)?.iter().map(sanitize_source).collect::<Vec<_>>(),
        "Jobs": list_jobs(&state.db, 150)?.iter().map(sanitize_job).collect::<Vec<_>>(),
        "Subtitles": list_subtitle_jobs(&state.db)?,
        "Settings": settings_view(state),
        "Links": crate::links::links_overview(&state.db, 150)?,
        "Catalog": crate::catalog::list_entries(&state.db, 200)?,
        "LinkCounts": crate::links::link_counts(&state.db)?,
        "Lifecycle": crate::lifecycle::overview(state)?,
        "Storages": crate::cloud::storages_view(state)?,
        "Transfers": crate::transfer::transfer_overview(state)?,
        "Libraries": state.db.list_libraries()?.iter().map(|l| json!({"Id": l.id, "Name": l.name, "CollectionType": l.collection_type})).collect::<Vec<_>>(),
        "Counts": automation_counts(&state.db)?
    }))
}

/// GET /Lumen/Admin/Automation — everything the console needs in one compact snapshot.
pub async fn snapshot(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>) -> AppResult<Json<Value>> {
    require_admin(&ctx)?; Ok(Json(automation_view(&state)?))
}

fn validate_config(state: &AppState, kind: &str, config: &Value) -> Result<(), String> {
    let text = |k: &str| config.get(k).and_then(Value::as_str).unwrap_or("").trim().to_string();
    let check_url = |u: &str| -> Result<(), String> { let parsed = url::Url::parse(u).map_err(|_| "地址格式无效".to_string())?; if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() { return Err("只支持 http/https 地址".into()); } Ok(()) };
    match kind {
        "rss" | "atom" => { let u = text("url"); check_url(&u)?; if u.chars().count() > 2048 { return Err("订阅地址过长".into()); } }
        "url" => { let u = text("url"); check_url(&u)?; if u.chars().count() > 4096 { return Err("链接过长".into()); } }
        "telegram" => { if text("bot_token").is_empty() { return Err("请填写 Telegram Bot Token".into()); } if text("chat_id").is_empty() { return Err("请填写频道 Chat ID（例如 -1001234567890）".into()); } let b = text("api_base"); if !b.is_empty() { check_url(&b)?; } }
        "cloud115" => { if text("access_token").is_empty() { return Err("请填写 115 开放平台访问令牌".into()); } let b = text("api_base"); if !b.is_empty() { check_url(&b)?; } }
        "openlist" => {
            let sid=text("storage_id"); if sid.is_empty(){return Err("请选择 OpenList 存储连接".into());}
            let s=crate::cloud::get_storage(&state.db,&sid).map_err(|e|e.to_string())?.ok_or_else(||"存储连接不存在".to_string())?;
            if s.kind!="openlist"{return Err("OpenList 来源必须关联 OpenList 存储连接".into());} if !s.enabled{return Err("所选 OpenList 存储连接已停用".into());}
            crate::cloud::clean_vfs_path(&text("path"),true)?;
        }
        "tmdb" => {
            if !text("delivery").is_empty(){return Err("TMDB 目录来源不支持 delivery 选项".into());}
            let media_type = text("media_type"); if !matches!(media_type.as_str(), "movie" | "tv") { return Err("目录类型只支持电影 movie 或剧集 tv".into()); }
            let chart = text("chart"); if !matches!(chart.as_str(), "trending_day" | "trending_week" | "popular" | "top_rated" | "now_playing" | "upcoming" | "on_the_air" | "airing_today") { return Err("不支持的 TMDB 榜单".into()); }
            if (media_type == "movie" && matches!(chart.as_str(), "on_the_air" | "airing_today")) || (media_type == "tv" && matches!(chart.as_str(), "now_playing" | "upcoming")) { return Err("该榜单不适用于所选目录类型".into()); }
            if let Some(pages) = config.get("pages").and_then(Value::as_u64) { if !(1..=3).contains(&pages) { return Err("榜单页数应为 1–3".into()); } }
        }
        _ => return Err("来源类型只支持 rss、atom、url、telegram、cloud115、openlist 或 tmdb".into()),
    }
    if kind!="tmdb" {
        let delivery=text("delivery"); let delivery=if delivery.is_empty(){"link"}else{delivery.as_str()};
        if !matches!(delivery,"link"|"download"|"transfer"){return Err("delivery 只支持 link（按需播放）、download（下载到媒体库）或 transfer（转存到存储）".into());}
        if kind=="openlist" && delivery=="download"{return Err("OpenList 来源支持 link 或 transfer；不直接下载到本地媒体库".into());}
        if delivery=="transfer" {
            // OpenList sources use storage_id for browsing. For them a distinct upload destination may be supplied; other source kinds keep storage_id as the destination.
            let explicit_target=text("target_storage_id"); let sid=if kind=="openlist" && !explicit_target.is_empty(){explicit_target}else{text("storage_id")}; if sid.is_empty(){return Err("转存模式必须选择目标存储连接".into());}
            let s=crate::cloud::get_storage(&state.db,&sid).map_err(|e|e.to_string())?.ok_or_else(||"目标存储连接不存在".to_string())?; if !s.enabled{return Err("目标存储连接已停用".into());}
            let retention=text("retention"); if !retention.is_empty()&&!matches!(retention.as_str(),"keep"|"ephemeral"){return Err("retention 只支持 keep（保留）或 ephemeral（看完回收）".into());}
            let target=text("target_path"); if target.chars().count()>1024{return Err("云端目标路径或目录 ID 过长".into());}
            if s.kind=="openlist"{crate::cloud::clean_vfs_path(if target.is_empty(){"/"}else{&target},true)?;}else{let digits=target.strip_prefix("U_1_").unwrap_or(&target);if !digits.is_empty()&&(digits.len()>20||!digits.chars().all(|c|c.is_ascii_digit())){return Err("115 目标目录请留空（使用连接默认目录）、填数字 ID 或 U_1_<数字>".into());}}
        }
    }
    Ok(())
}

/// POST /Lumen/Admin/Sources
pub async fn create_source(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, body: Bytes) -> AppResult<Json<Value>> {
    require_admin(&ctx)?;
    let value = body_value(&body)?;
    let kind = json_str(&value, "kind").unwrap_or_default().trim().to_ascii_lowercase();
    if kind == "atom" { /* accepted alias for rss parser */ }
    let name = json_str(&value, "name").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).ok_or_else(|| AppError::BadRequest("请填写来源名称".into()))?;
    if name.chars().count() > 80 { return Err(AppError::BadRequest("来源名称不能超过 80 个字符".into())); }
    let lib_id = json_str(&value, "target_library_id").or_else(|| json_str(&value, "targetLibraryId")).unwrap_or_default();
    if kind != "tmdb" && state.db.get_library(&lib_id)?.is_none() { return Err(AppError::BadRequest("请选择已存在的目标媒体库".into())); }
    let config = value.get("config").cloned().unwrap_or_else(|| json!({}));
    if !config.is_object() { return Err(AppError::BadRequest("config 必须是对象".into())); }
    let config: Value = config.as_object().unwrap().iter().filter(|(k, _)| !k.ends_with("_configured")).map(|(k, v)| (k.clone(), v.clone())).collect::<Map<_,_>>().into();
    validate_config(&state, &kind, &config).map_err(AppError::BadRequest)?;
    let now = now_unix();
    let source = Source { id: random_hex(12), kind: kind.clone(), name, config, enabled: json_bool(&value, "enabled").unwrap_or(true), target_library_id: if kind == "tmdb" { None } else { Some(lib_id) }, cursor: None, created_at: now, last_poll_at: None, last_error: None };
    save_source(&state.db, &source)?;
    let worker = state.clone(); let id = source.id.clone();
    if source.enabled { tokio::spawn(async move { let _ = poll_source(&worker, &id).await; }); }
    Ok(Json(json!({"Source": sanitize_source(&source)})))
}

/// PATCH /Lumen/Admin/Sources/{Id} — edits metadata/config or toggles polling. Kind is immutable.
pub async fn update_source(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path(id): Path<String>, body: Bytes) -> AppResult<Json<Value>> {
    require_admin(&ctx)?;
    let mut source = get_source(&state.db, &id)?.ok_or_else(|| AppError::NotFound("来源不存在".into()))?;
    let value = body_value(&body)?;
    if let Some(name) = json_str(&value, "name") { let name = name.trim().to_string(); if name.is_empty() || name.chars().count() > 80 { return Err(AppError::BadRequest("来源名称长度应为 1–80 个字符".into())); } source.name = name; }
    if let Some(enabled) = json_bool(&value, "enabled") { source.enabled = enabled; }
    if let Some(lib) = json_str(&value, "target_library_id").or_else(|| json_str(&value, "targetLibraryId")) { if source.kind == "tmdb" { if lib.is_empty() { source.target_library_id = None; } } else { if state.db.get_library(&lib)?.is_none() { return Err(AppError::BadRequest("目标媒体库不存在".into())); } source.target_library_id = Some(lib); } }
    if let Some(incoming) = value.get("config") {
        let Some(incoming) = incoming.as_object() else { return Err(AppError::BadRequest("config 必须是对象".into())); };
        let mut merged = source.config.as_object().cloned().unwrap_or_default();
        for (key, val) in incoming {
            if key.ends_with("_configured") { continue; }
            if matches!(key.as_str(), "bot_token" | "access_token") && val.as_str().map(|s| s.trim().is_empty()).unwrap_or(false) { continue; }
            if val.is_null() { merged.remove(key); } else { merged.insert(key.clone(), val.clone()); }
        }
        let merged = Value::Object(merged);
        validate_config(&state, &source.kind, &merged).map_err(AppError::BadRequest)?;
        if merged != source.config { source.cursor = None; source.last_error = None; }
        source.config = merged;
    }
    save_source(&state.db, &source)?;
    Ok(Json(json!({"Source": sanitize_source(&source)})))
}

pub async fn remove_source(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path(id): Path<String>) -> AppResult<axum::http::StatusCode> {
    require_admin(&ctx)?;
    if !delete_source(&state.db, &id)? { return Err(AppError::NotFound("来源不存在".into())); }
    Ok(axum::http::StatusCode::NO_CONTENT)
}

/// POST /Lumen/Admin/Sources/{Id}/Poll — check now. Returns the same report shown in the console.
pub async fn poll_now(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    require_admin(&ctx)?;
    if get_source(&state.db, &id)?.is_none() { return Err(AppError::NotFound("来源不存在".into())); }
    Ok(Json(poll_source(&state, &id).await))
}

/// DELETE /Lumen/Admin/Links/{ItemId} — removes the virtual item and its opaque target, never media on other hosts.
pub async fn delete_link(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path(id): Path<String>) -> AppResult<axum::http::StatusCode> {
    require_admin(&ctx)?;
    if !crate::links::remove_link(&state.db, &id)? { return Err(AppError::NotFound("链接条目不存在或不是链接条目".into())); }
    Ok(axum::http::StatusCode::NO_CONTENT)
}

/// DELETE /Lumen/Admin/Catalog — clears only cached TMDB entries; subscriptions remain and refill on the next poll.
pub async fn clear_catalog(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>) -> AppResult<Json<Value>> {
    require_admin(&ctx)?;
    Ok(Json(json!({"Removed": crate::catalog::clear_entries(&state.db)?})))
}

/// POST /Lumen/Admin/Jobs/{Id}/Retry
pub async fn retry_download(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    require_admin(&ctx)?;
    if get_job(&state.db, &id)?.is_none() { return Err(AppError::NotFound("任务不存在".into())); }
    if !retry_job(&state.db, &id)? { return Err(AppError::Conflict("只有失败的下载任务可以重试".into())); }
    Ok(Json(json!({"Ok":true})))
}

pub async fn delete_job(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path(id): Path<String>) -> AppResult<axum::http::StatusCode> {
    require_admin(&ctx)?;
    if get_job(&state.db, &id)?.is_none() { return Err(AppError::NotFound("任务不存在".into())); }
    if !remove_job(&state.db, &id)? { return Err(AppError::Conflict("任务正在进行或排队中，不能删除".into())); }
    Ok(axum::http::StatusCode::NO_CONTENT)
}

/// POST /Lumen/Admin/Jobs/ClearFinished — removes finished history only; downloaded files are never deleted.
pub async fn clear_finished(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>) -> AppResult<Json<Value>> {
    require_admin(&ctx)?;
    let c = state.db.conn.lock().map_err(|_| db_err("lock poisoned"))?;
    let n = c.execute("DELETE FROM auto_jobs WHERE status IN ('completed','failed')", []).map_err(db_err)?;
    Ok(Json(json!({"Removed":n})))
}

/// POST /Lumen/Admin/Subtitles/Scan {provider, languages?} — queue videos without Chinese subtitles.
pub async fn scan_subtitles(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, body: Bytes) -> AppResult<Json<Value>> {
    require_admin(&ctx)?;
    let value = body_value(&body)?;
    let provider = json_str(&value, "provider").unwrap_or_else(|| "opensubtitles".into());
    let languages = json_str(&value, "languages");
    let queued = subtitles::queue_missing(&state, &provider, languages.as_deref()).map_err(|e| AppError::BadRequest(e.to_string()))?;
    Ok(Json(json!({"Queued":queued,"Provider":provider})))
}

pub async fn retry_subtitle(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    require_admin(&ctx)?;
    let c = state.db.conn.lock().map_err(|_| db_err("lock poisoned"))?;
    let n = c.execute("UPDATE subtitle_jobs SET status='queued',error=NULL,updated_at=?1 WHERE id=?2 AND status IN ('failed','not_found')", params![now_unix(),id]).map_err(db_err)?;
    if n == 0 { return Err(AppError::Conflict("只有失败或未找到的字幕任务可以重试".into())); }
    Ok(Json(json!({"Ok":true})))
}

pub async fn delete_subtitle(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path(id): Path<String>) -> AppResult<axum::http::StatusCode> {
    require_admin(&ctx)?;
    let c = state.db.conn.lock().map_err(|_| db_err("lock poisoned"))?;
    let n = c.execute("DELETE FROM subtitle_jobs WHERE id=?1 AND status NOT IN ('queued','working')", params![id]).map_err(db_err)?;
    if n == 0 { return Err(AppError::Conflict("任务不存在或正在进行".into())); }
    Ok(axum::http::StatusCode::NO_CONTENT)
}

/// PUT /Lumen/Admin/Settings — write-only credentials. Omitted or blank secret fields keep old values;
/// explicit clear_* flags erase credentials. Changing an API base URL revokes the credentials previously
/// stored for the old origin, unless new ones are supplied in the same request. Non-secret options are public.
pub async fn update_settings(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, body: Bytes) -> AppResult<Json<Value>> {
    require_admin(&ctx)?;
    let value = body_value(&body)?;
    let db = &state.db;
    // json_str() treats an empty string as "omitted" for optional Emby query parameters. Settings
    // need the distinction: an explicit "" clears the non-secret username or a base URL override,
    // while blank secrets mean "keep the stored secret". Read the raw JSON string here.
    let raw_string = |key: &str| -> Option<String> {
        match json_get_ci(&value, key) { Some(Value::String(s)) => Some(s.clone()), _ => None }
    };
    let clear_os = json_bool(&value, "clear_opensubtitles").unwrap_or(false);
    let clear_assrt = json_bool(&value, "clear_assrt").unwrap_or(false);
    let clear_tmdb = json_bool(&value, "clear_tmdb").unwrap_or(false);
    // Validate every lifecycle value before writing anything, keeping settings updates atomic.
    let mut lifecycle_bools: Vec<(&str, bool)> = Vec::new();
    for key in ["lifecycle_enabled", "lifecycle_reclaim_downloads", "lifecycle_reclaim_subtitles", "lifecycle_reclaim_remote"] {
        if let Some(v) = json_bool(&value, key) { lifecycle_bools.push((key, v)); }
    }
    let mut lifecycle_ints: Vec<(&str, i64)> = Vec::new();
    for key in ["lifecycle_grace_secs", "lifecycle_idle_secs"] {
        if let Some(v) = json_get_ci(&value, key) {
            let Some(n) = v.as_i64() else { return Err(AppError::BadRequest("回收等待时间必须是整数秒".into())); };
            if !(0..=604_800).contains(&n) { return Err(AppError::BadRequest("回收等待时间必须在 0 到 604800 秒之间".into())); }
            lifecycle_ints.push((key, n));
        }
    }
    if let Some(Value::String(role)) = json_get_ci(&value, "subsonic_username") { if role.chars().count() > 128 || role.chars().any(|c| c.is_control()) { return Err(AppError::BadRequest("Subsonic 用户名格式无效".into())); } }
    if let Some(Value::String(password)) = json_get_ci(&value, "subsonic_password") { if password.chars().count() > 256 || password.chars().any(|c| c.is_control()) { return Err(AppError::BadRequest("Subsonic 密码格式无效".into())); } }
    // Validate all origin overrides before mutating any stored setting, so a bad request cannot leave half a configuration.
    let parse_base = |field: &str| -> AppResult<Option<String>> {
        match raw_string(field) {
            None => Ok(None),
            Some(raw) => {
                let normalized = raw.trim().trim_end_matches('/').to_string();
                if normalized.is_empty() { return Ok(Some(normalized)); }
                let parsed = url::Url::parse(&normalized).map_err(|_| AppError::BadRequest("API 地址格式无效".into()))?;
                if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() { return Err(AppError::BadRequest("API 地址只支持 http 或 https".into())); }
                Ok(Some(normalized))
            }
        }
    };
    let os_base = parse_base("os_api_base")?;
    let assrt_base = parse_base("assrt_api_base")?;
    let tmdb_base = parse_base("tmdb_api_base")?;
    let tmdb_image_base = parse_base("tmdb_image_base")?;
    let tmdb_key = json_str(&value, "tmdb_api_key").map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    if let Some(v) = &tmdb_key { if v.chars().count() > 256 { return Err(AppError::BadRequest("TMDB API Key 过长".into())); } }
    let mut tmdb_locale: Vec<(&str, Option<String>)> = Vec::new();
    for key in ["tmdb_language", "tmdb_region"] {
        if let Some(raw) = raw_string(key) {
            let v = raw.trim().to_string();
            if !v.is_empty() && (v.chars().count() > 24 || !v.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')) { return Err(AppError::BadRequest("语言或地区代码格式无效".into())); }
            tmdb_locale.push((key, if v.is_empty() { None } else { Some(v) }));
        }
    }
    let delete_keys = |keys: &[&str]| -> AppResult<()> {
        let c = db.conn.lock().map_err(|_| db_err("lock poisoned"))?;
        for k in keys { c.execute("DELETE FROM settings WHERE key=?1", params![k]).map_err(db_err)?; }
        Ok(())
    };
    if clear_os { delete_keys(&["os_api_key", "os_username", "os_password", "os_api_base"])?; }
    if clear_assrt { delete_keys(&["assrt_token", "assrt_api_base"])?; }
    if clear_tmdb { delete_keys(&["tmdb_api_key", "tmdb_api_base", "tmdb_image_base", "tmdb_language", "tmdb_region"])?; }
    if let Some(new_base) = tmdb_base {
        let old_base = db.get_setting("tmdb_api_base")?.unwrap_or_default().trim().trim_end_matches('/').to_string();
        if new_base != old_base { delete_keys(&["tmdb_api_key"])?; }
        if new_base.is_empty() { delete_keys(&["tmdb_api_base"])?; } else { db.set_setting("tmdb_api_base", &new_base)?; }
    }
    if let Some(new_base) = tmdb_image_base {
        if new_base.is_empty() { delete_keys(&["tmdb_image_base"])?; } else { db.set_setting("tmdb_image_base", &new_base)?; }
    }
    if let Some(new_base) = os_base {
        let old_base = db.get_setting("os_api_base")?.unwrap_or_default().trim().trim_end_matches('/').to_string();
        if new_base != old_base { delete_keys(&["os_api_key", "os_username", "os_password"])?; }
        if new_base.is_empty() { delete_keys(&["os_api_base"])?; } else { db.set_setting("os_api_base", &new_base)?; }
    }
    if let Some(new_base) = assrt_base {
        let old_base = db.get_setting("assrt_api_base")?.unwrap_or_default().trim().trim_end_matches('/').to_string();
        if new_base != old_base { delete_keys(&["assrt_token"])?; }
        if new_base.is_empty() { delete_keys(&["assrt_api_base"])?; } else { db.set_setting("assrt_api_base", &new_base)?; }
    }
    if let Some(v) = json_str(&value, "os_api_key") { let v = v.trim(); if !v.is_empty() { db.set_setting("os_api_key", v)?; } }
    if let Some(v) = json_str(&value, "os_password") { if !v.is_empty() { db.set_setting("os_password", &v)?; } }
    if let Some(v) = json_str(&value, "assrt_token") { let v = v.trim(); if !v.is_empty() { db.set_setting("assrt_token", v)?; } }
    if let Some(v) = raw_string("os_username") { let v = v.trim(); if v.is_empty() { delete_keys(&["os_username"])?; } else { db.set_setting("os_username", v)?; } }
    if let Some(auto) = json_bool(&value, "auto_subtitles") { db.set_setting("auto_subtitles", if auto { "1" } else { "0" })?; }
    if let Some(v) = &tmdb_key { db.set_setting("tmdb_api_key", v)?; }
    for (key, v) in tmdb_locale { if let Some(v) = v { db.set_setting(key, &v)?; } else { delete_keys(&[key])?; } }
    for (key, v) in lifecycle_bools { db.set_setting(key, if v { "1" } else { "0" })?; }
    for (key, v) in lifecycle_ints { db.set_setting(key, &v.to_string())?; }
    // Optional built-in Subsonic music gateway. Credentials are write-only, like other integrations.
    if let Some(enabled) = json_bool(&value, "subsonic_enabled") { db.set_setting("subsonic_enabled", if enabled { "1" } else { "0" })?; }
    if let Some(Value::String(username)) = json_get_ci(&value, "subsonic_username") { let v = username.trim(); if v.is_empty() { delete_keys(&["subsonic_username"])?; } else { db.set_setting("subsonic_username", v)?; } }
    if let Some(Value::String(password)) = json_get_ci(&value, "subsonic_password") { if !password.is_empty() { db.set_setting("subsonic_password", password)?; } }
    if json_bool(&value, "clear_subsonic").unwrap_or(false) { delete_keys(&["subsonic_password", "subsonic_username"])?; }
    crate::lifecycle::refresh_policy(&state)?;
    Ok(Json(automation_view(&state)?))
}

/// POST /lumen/admin/lifecycle/sweep — manual, admin-only trigger for the same cooperative sweeper.
pub async fn lifecycle_sweep(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>) -> AppResult<Json<Value>> {
    require_admin(&ctx)?;
    let r = crate::lifecycle::sweep(&state).await;
    Ok(Json(json!({"Reclaimed": r.reclaimed, "BytesSaved": r.bytes, "Errors": r.errors, "Lifecycle": crate::lifecycle::overview(&state)?})))
}
