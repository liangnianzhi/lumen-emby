//! Lumen management API used by the embedded web console, plus Emby library refresh.
use crate::auth::AuthCtx;
use crate::db::verify_password;
use crate::dto::{library_view_dto, user_dto};
use crate::error::{AppError, AppResult};
use crate::models::Library;
use crate::params::{json_bool, json_csv, json_str};
use crate::scanner::scan_library;
use crate::state::AppState;
use crate::timeutil::{format_iso8601, format_iso8601_opt, now_unix};
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use serde_json::{json, Value};
use std::sync::Arc;

fn require_admin(ctx: &AuthCtx) -> AppResult<()> {
    if !ctx.is_admin() { return Err(AppError::Forbidden("Administrator access is required".into())); }
    Ok(())
}

fn parse_body(body: &Bytes) -> AppResult<Value> {
    if body.is_empty() { return Ok(json!({})); }
    serde_json::from_slice::<Value>(body).map_err(|_| AppError::BadRequest("Request body must be valid JSON".into()))
}

fn library_admin_dto(state: &AppState, lib: &Library) -> Value {
    let mut v = library_view_dto(state, lib);
    if let Some(obj) = v.as_object_mut() {
        obj.insert("Paths".into(), json!(lib.paths));
        obj.insert("LastScanAt".into(), json!(lib.last_scan_at));
        obj.insert("LastScannedAt".into(), json!(format_iso8601_opt(lib.last_scan_at)));
    }
    v
}

/// GET /Lumen/Admin/Overview — server, library and transcoder status for the dashboard.
pub async fn overview(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>) -> AppResult<Json<Value>> {
    require_admin(&ctx)?;
    let libs: Vec<Value> = state.db.list_libraries()?.iter().map(|l| library_admin_dto(&state, l)).collect();
    let counts = state.db.item_counts_by_type()?;
    Ok(Json(json!({
        "ServerId": state.server_id, "ServerName": state.config.server_name, "Version": env!("CARGO_PKG_VERSION"),
        "StartedAt": format_iso8601(state.started_at), "UptimeSeconds": (now_unix() - state.started_at).max(0),
        "OperatingSystem": std::env::consts::OS, "Architecture": std::env::consts::ARCH, "Bind": state.config.bind,
        "DataDir": state.config.data_dir.to_string_lossy(), "TotalItems": state.db.total_items()?,
        "ItemCounts": counts, "Libraries": libs,
        "Transcoding": { "Enabled": false, "MaxJobs": 0, "IdleSeconds": 0, "Ffmpeg": null },
        "MetadataProbe": { "Ffprobe": null, "Native": true },
        "Access": { "Mode": "lan-open", "LoginRequired": false },
        "LocalUser": { "Id": state.local_user.id, "Name": state.local_user.name },
        "Links": crate::links::link_counts(&state.db)?
    })))
}

/// GET /Lumen/Admin/Libraries
pub async fn list_libraries(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>) -> AppResult<Json<Value>> {
    require_admin(&ctx)?;
    let libs: Vec<Value> = state.db.list_libraries()?.iter().map(|l| library_admin_dto(&state, l)).collect();
    Ok(Json(Value::Array(libs)))
}

/// POST /Lumen/Admin/Libraries — create a library and start its first scan in the background.
pub async fn create_library(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, body: Bytes) -> AppResult<Json<Value>> {
    require_admin(&ctx)?;
    let value = parse_body(&body)?;
    let name = json_str(&value, "name").or_else(|| json_str(&value, "Name")).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).ok_or_else(|| AppError::BadRequest("Library name is required".into()))?;
    if name.chars().count() > 80 { return Err(AppError::BadRequest("Library name is too long".into())); }
    let mut collection_type = json_str(&value, "collection_type").or_else(|| json_str(&value, "CollectionType")).unwrap_or_else(|| "movies".into()).to_ascii_lowercase();
    if collection_type == "movie" { collection_type = "movies".into(); }
    if collection_type == "tv" || collection_type == "series" { collection_type = "tvshows".into(); }
    if !matches!(collection_type.as_str(), "movies" | "tvshows" | "music" | "mixed") { return Err(AppError::BadRequest("Collection type must be movies, tvshows, music or mixed".into())); }
    let mut paths = json_csv(&value, "paths");
    if paths.is_empty() { if let Some(p) = json_str(&value, "path") { paths.push(p); } }
    let paths: Vec<String> = paths.into_iter().map(|p| p.trim().trim_matches('"').to_string()).filter(|p| !p.is_empty()).collect();
    if collection_type == "mixed" {
        if !paths.is_empty() { return Err(AppError::BadRequest("Link libraries do not bind local folders; use a typed library for local scanning".into())); }
    } else if paths.is_empty() { return Err(AppError::BadRequest("At least one media folder path is required".into())); }
    for p in &paths {
        let meta = std::fs::metadata(p).map_err(|_| AppError::BadRequest(format!("Media folder does not exist or is not readable: {p}")))?;
        if !meta.is_dir() { return Err(AppError::BadRequest(format!("Media path is not a directory: {p}"))); }
    }
    let lib = state.db.add_library(&name, &collection_type, &paths)?;
    let scan_state = state.clone(); let scan_id = lib.id.clone();
    tokio::spawn(async move { if let Err(e) = scan_library(&scan_state, &scan_id).await { log::warn!("Initial scan for library {scan_id} failed: {e}"); } });
    Ok(Json(library_admin_dto(&state, &lib)))
}

/// PUT /Lumen/Admin/Libraries/{Id} — rename or change folders. The collection type is immutable.
pub async fn update_library(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path(id): Path<String>, body: Bytes) -> AppResult<Json<Value>> {
    require_admin(&ctx)?;
    let lib = state.db.get_library(&id)?.ok_or_else(|| AppError::NotFound("Library not found".into()))?;
    let value = parse_body(&body)?;
    let name = json_str(&value, "name").or_else(|| json_str(&value, "Name")).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| lib.name.clone());
    let mut paths = if crate::params::json_get_ci(&value, "paths").is_some() || crate::params::json_get_ci(&value, "path").is_some() { json_csv(&value, "paths") } else { lib.paths.clone() };
    if paths.is_empty() { if let Some(p) = json_str(&value, "path") { paths.push(p); } }
    if lib.collection_type == "mixed" { paths.clear(); }
    if lib.collection_type != "mixed" && paths.is_empty() { return Err(AppError::BadRequest("At least one media folder path is required".into())); }
    for p in &paths {
        let meta = std::fs::metadata(p).map_err(|_| AppError::BadRequest(format!("Media folder does not exist or is not readable: {p}")))?;
        if !meta.is_dir() { return Err(AppError::BadRequest(format!("Media path is not a directory: {p}"))); }
    }
    state.db.update_library(&id, &name, &paths)?;
    let updated = state.db.get_library(&id)?.ok_or_else(|| AppError::NotFound("Library not found".into()))?;
    let scan_state = state.clone(); let scan_id = id.clone();
    if updated.collection_type != "mixed" {
        tokio::spawn(async move { if let Err(e) = scan_library(&scan_state, &scan_id).await { log::warn!("Rescan for library {scan_id} failed: {e}"); } });
    }
    Ok(Json(library_admin_dto(&state, &updated)))
}

/// DELETE /Lumen/Admin/Libraries/{Id} — removes the library and its indexed items, never media files.
pub async fn delete_library(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path(id): Path<String>) -> AppResult<StatusCode> {
    require_admin(&ctx)?;
    // Wait for any in-flight scan to finish before deleting the index. A queued background
    // scan that wakes afterwards will simply see that the library no longer exists.
    let _scan_guard = state.scan_lock.lock().await;
    if !state.db.delete_library(&id)? { return Err(AppError::NotFound("Library not found".into())); }
    if let Err(e) = crate::links::gc_targets(&state.db) { log::warn!("link target cleanup after library delete failed: {e}"); }
    Ok(StatusCode::NO_CONTENT)
}

/// POST /Lumen/Admin/Libraries/{Id}/Scan — synchronous scan; returns counts and non-fatal warnings.
pub async fn scan_now(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    require_admin(&ctx)?;
    let summary = scan_library(&state, &id).await?;
    Ok(Json(serde_json::to_value(summary)?))
}

/// POST /Library/Refresh — Emby-compatible trigger that scans every library in the background.
pub async fn refresh_all(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>) -> AppResult<StatusCode> {
    require_admin(&ctx)?;
    let scan_state = state.clone();
    tokio::spawn(async move {
        match scan_state.db.list_libraries() {
            Ok(libs) => for lib in libs.into_iter().filter(|l| l.collection_type != "mixed") { if let Err(e) = scan_library(&scan_state, &lib.id).await { log::warn!("Library refresh failed for {}: {e}", lib.name); } },
            Err(e) => log::warn!("Cannot list libraries for refresh: {e}"),
        }
    });
    Ok(StatusCode::NO_CONTENT)
}

/// GET /Lumen/Admin/Users
pub async fn list_users(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>) -> AppResult<Json<Value>> {
    require_admin(&ctx)?;
    let users: Vec<Value> = state.db.list_users()?.iter().map(|u| user_dto(u, &state.server_id, &state.config.server_name)).collect();
    Ok(Json(Value::Array(users)))
}

/// POST /Lumen/Admin/Users — create a standard user or another administrator.
pub async fn create_user(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, body: Bytes) -> AppResult<Json<Value>> {
    require_admin(&ctx)?;
    let value = parse_body(&body)?;
    let name = json_str(&value, "name").or_else(|| json_str(&value, "Name")).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).ok_or_else(|| AppError::BadRequest("User name is required".into()))?;
    if name.chars().count() > 64 { return Err(AppError::BadRequest("User name is too long".into())); }
    let password = json_str(&value, "password").or_else(|| json_str(&value, "Password")).unwrap_or_default();
    if password.chars().count() < 6 { return Err(AppError::BadRequest("Password must be at least 6 characters".into())); }
    if state.db.find_user_by_name(&name)?.is_some() { return Err(AppError::Conflict("A user with that name already exists".into())); }
    let is_admin = json_bool(&value, "is_admin").or_else(|| json_bool(&value, "IsAdministrator")).unwrap_or(false);
    let user = state.db.create_user(&name, &password, is_admin, true)?;
    Ok(Json(user_dto(&user, &state.server_id, &state.config.server_name)))
}

/// PATCH /Lumen/Admin/Users/{Id} — change role, enabled state or password. Guards the last enabled administrator.
pub async fn update_user(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path(id): Path<String>, body: Bytes) -> AppResult<Json<Value>> {
    require_admin(&ctx)?;
    let mut user = state.db.find_user_by_id(&id)?.ok_or_else(|| AppError::NotFound("User not found".into()))?;
    let value = parse_body(&body)?;
    let new_admin = json_bool(&value, "is_admin").or_else(|| json_bool(&value, "IsAdministrator"));
    let new_enabled = json_bool(&value, "enabled");
    let loses_admin = user.is_admin && (new_admin == Some(false) || new_enabled == Some(false));
    if loses_admin && state.db.count_admins()? <= 1 { return Err(AppError::BadRequest("Cannot disable or demote the last administrator".into())); }
    if id == ctx.user_id() && new_enabled == Some(false) { return Err(AppError::BadRequest("You cannot disable your own account".into())); }
    if let Some(admin) = new_admin { if admin != user.is_admin { state.db.set_user_admin(&id, admin)?; user.is_admin = admin; } }
    if let Some(enabled) = new_enabled { if enabled != user.enabled { state.db.set_user_enabled(&id, enabled)?; user.enabled = enabled; } }
    let password_changed = if let Some(password) = json_str(&value, "password").or_else(|| json_str(&value, "Password")) {
        if password.chars().count() < 6 { return Err(AppError::BadRequest("Password must be at least 6 characters".into())); }
        state.db.update_user_password(&id, &password)?;
        true
    } else { false };
    if password_changed || new_enabled == Some(false) {
        for sid in state.db.session_ids_for_user(&id)? {
            if sid == ctx.session.session_id && new_enabled != Some(false) { continue; }
            state.db.delete_tokens_for_session(&sid)?; state.db.delete_session(&sid)?;
        }
    }
    let fresh = state.db.find_user_by_id(&id)?.unwrap_or(user);
    Ok(Json(user_dto(&fresh, &state.server_id, &state.config.server_name)))
}

/// DELETE /Lumen/Admin/Users/{Id}
pub async fn delete_user(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path(id): Path<String>) -> AppResult<StatusCode> {
    require_admin(&ctx)?;
    if id == ctx.user_id() { return Err(AppError::BadRequest("You cannot delete your own account".into())); }
    let user = state.db.find_user_by_id(&id)?.ok_or_else(|| AppError::NotFound("User not found".into()))?;
    if user.is_admin && state.db.count_admins()? <= 1 { return Err(AppError::BadRequest("Cannot delete the last administrator".into())); }
    for sid in state.db.session_ids_for_user(&id)? { state.db.delete_tokens_for_session(&sid)?; state.db.delete_session(&sid)?; }
    state.db.delete_user(&id)?;
    Ok(StatusCode::NO_CONTENT)
}

/// POST /Lumen/Admin/Password — any signed-in user changes their own password; other sessions are revoked.
pub async fn change_password(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, body: Bytes) -> AppResult<StatusCode> {
    let value = parse_body(&body)?;
    let current = json_str(&value, "current_password").or_else(|| json_str(&value, "currentPassword")).unwrap_or_default();
    let new_password = json_str(&value, "new_password").or_else(|| json_str(&value, "newPassword")).unwrap_or_default();
    let user = state.db.find_user_by_id(ctx.user_id())?.ok_or_else(|| AppError::NotFound("User not found".into()))?;
    if !verify_password(&user.password_hash, &current) { return Err(AppError::BadRequest("Current password is incorrect".into())); }
    if new_password.chars().count() < 6 { return Err(AppError::BadRequest("New password must be at least 6 characters".into())); }
    state.db.update_user_password(&user.id, &new_password)?;
    for sid in state.db.session_ids_for_user(&user.id)? {
        if sid == ctx.session.session_id { continue; }
        state.db.delete_tokens_for_session(&sid)?; state.db.delete_session(&sid)?;
    }
    Ok(StatusCode::NO_CONTENT)
}
