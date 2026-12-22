//! Authentication, request normalization and account/session endpoints.
use crate::db::verify_password;
use crate::dto::{public_user_dto, session_info_dto, user_dto};
use crate::error::{AppError, AppResult};
use crate::models::{AuthSession, PlaySession, User};
use crate::params::{ci_get, json_get_ci, json_str, parse_bool, QueryMap};
use crate::state::AppState;
use crate::timeutil::{format_iso8601, now_unix};
use crate::util::{hash_token, new_access_token, parse_emby_auth_header, random_hex, token_from_headers};
use axum::body::Bytes;
use axum::extract::{Path, Query, Request, State};
use axum::http::{header, HeaderMap, Method, StatusCode, Uri};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;

/// Authenticated caller, inserted into request extensions by the middleware.
#[derive(Debug, Clone)]
pub struct AuthCtx {
    pub session: AuthSession,
    pub token: String,
}

impl AuthCtx {
    pub fn user_id(&self) -> &str { &self.session.user_id }
    pub fn is_admin(&self) -> bool { self.session.is_admin }
}

/// Lowercases route segments and removes an optional leading `/emby` prefix.
/// Every identifier Lumen issues is lowercase hex, so this is safe for item IDs.
pub async fn normalize_path(mut req: Request, next: Next) -> Response {
    let original = req.uri().path().to_string();
    let lower = original.to_ascii_lowercase();
    let unprefixed = if lower == "/emby" {
        "/".to_string()
    } else if let Some(rest) = lower.strip_prefix("/emby/") {
        format!("/{rest}")
    } else {
        lower
    };
    let mut normalized = if unprefixed.len() > 1 {
        unprefixed.trim_end_matches('/').to_string()
    } else {
        unprefixed
    };
    if normalized.is_empty() { normalized = "/".to_string(); }
    if normalized != original {
        let pq = match req.uri().query() {
            Some(q) if !q.is_empty() => format!("{normalized}?{q}"),
            _ => normalized.clone(),
        };
        if let Ok(uri) = pq.parse::<Uri>() {
            *req.uri_mut() = uri;
        }
    }
    next.run(req).await
}

fn is_public(path: &str) -> bool {
    matches!(path,
        "/" | "/health" | "/favicon.ico" | "/web" | "/web/index.html" | "/web/app.css" | "/web/app.js" | "/web/manifest.json"
        | "/system/info/public" | "/system/ping" | "/users/public" | "/users/authenticatebyname" | "/users/authenticate"
    )
}

fn query_token(uri: &Uri) -> Option<String> {
    let query = uri.query()?;
    let pairs: Vec<(String, String)> = url_decode_query(query);
    for wanted in ["x-emby-token", "api_key", "apikey", "token"] {
        if let Some((_, v)) = pairs.iter().find(|(k, v)| k.eq_ignore_ascii_case(wanted) && !v.is_empty()) {
            return Some(v.clone());
        }
    }
    None
}

pub fn url_decode_query(query: &str) -> Vec<(String, String)> {
    fn decode(s: &str) -> String {
        let bytes = s.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%' && i + 2 < bytes.len() {
                if let (Some(a), Some(b)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                    out.push(a * 16 + b);
                    i += 3;
                    continue;
                }
            }
            if bytes[i] == b'+' { out.push(b' '); } else { out.push(bytes[i]); }
            i += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
    }
    fn hex_val(b: u8) -> Option<u8> {
        match b { b'0'..=b'9' => Some(b - b'0'), b'a'..=b'f' => Some(b - b'a' + 10), b'A'..=b'F' => Some(b - b'A' + 10), _ => None }
    }
    query.split('&').filter(|p| !p.is_empty()).map(|pair| {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        (decode(k), decode(v))
    }).collect()
}

pub fn request_token(req: &Request) -> Option<String> {
    if let Some(t) = token_from_headers(req.headers()) { return Some(t); }
    if let Some(raw) = req.headers().get("x-emby-authorization").and_then(|v| v.to_str().ok()) {
        if let Some(t) = parse_emby_auth_header(raw).get("token") { if !t.is_empty() { return Some(t.clone()); } }
    }
    query_token(req.uri())
}

pub async fn auth_middleware(State(state): State<Arc<AppState>>, mut req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    if req.method() == Method::OPTIONS || is_public(&path) { return next.run(req).await; }
    // Alternate per-user authentication and public user avatars do not need a token.
    if path.starts_with("/users/") && (path.ends_with("/authenticate") || path.contains("/images/")) {
        return next.run(req).await;
    }
    let token = match request_token(&req) {
        Some(t) => t,
        None => return AppError::Unauthorized("Authentication required: missing access token".into()).into_response(),
    };
    let hash = hash_token(&token);
    let session = match state.db.get_token(&hash) {
        Ok(Some(s)) => s,
        Ok(None) => return AppError::Unauthorized("Invalid access token".into()).into_response(),
        Err(e) => return AppError::internal(e.to_string()).into_response(),
    };
    let now = now_unix();
    if session.expires_at <= now {
        let _ = state.db.delete_token(&hash);
        return AppError::Unauthorized("Access token has expired".into()).into_response();
    }
    if let Err(e) = state.db.touch_token(&hash, now) { return AppError::internal(e.to_string()).into_response(); }
    let mut session = session;
    session.token = token.clone();
    req.extensions_mut().insert(AuthCtx { session, token });
    next.run(req).await
}

fn client_identity(headers: &HeaderMap) -> HashMap<String, String> {
    for name in ["x-emby-authorization", "authorization"] {
        if let Some(raw) = headers.get(name).and_then(|v| v.to_str().ok()) {
            let parsed = parse_emby_auth_header(raw);
            if parsed.contains_key("client") || parsed.contains_key("deviceid") || parsed.contains_key("device") || parsed.contains_key("version") {
                return parsed;
            }
        }
    }
    HashMap::new()
}

fn remote_address(headers: &HeaderMap) -> Option<String> {
    for name in ["x-forwarded-for", "x-real-ip"] {
        if let Some(v) = headers.get(name).and_then(|v| v.to_str().ok()) {
            let first = v.split(',').next().unwrap_or("").trim();
            if !first.is_empty() { return Some(first.to_string()); }
        }
    }
    None
}

fn issue_session(state: &AppState, user: &User, ident: &HashMap<String, String>, remote: Option<String>) -> AppResult<(String, PlaySession)> {
    let now = now_unix();
    let token = new_access_token();
    let token_hash = hash_token(&token);
    let nonempty = |key: &str| ident.get(key).map(|s| s.trim()).filter(|s| !s.is_empty()).map(|s| s.to_string());
    let device_id = nonempty("deviceid").unwrap_or_else(|| random_hex(8));
    let session_id = random_hex(16);
    let client = nonempty("client").unwrap_or_else(|| "Lumen Web".to_string());
    let device_name = nonempty("device").unwrap_or_else(|| "Web".to_string());
    let version = nonempty("version").unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());
    let expires_at = now + state.config.token_ttl_secs.max(60);
    let auth = AuthSession {
        token_hash: token_hash.clone(), token: token.clone(), user_id: user.id.clone(), user_name: user.name.clone(), is_admin: user.is_admin,
        session_id: session_id.clone(), device_id: device_id.clone(), client: client.clone(), device_name: device_name.clone(), version: version.clone(),
        remote_address: remote.clone(), created_at: now, expires_at, last_seen_at: now,
    };
    state.db.create_token(&auth)?;
    let play = PlaySession {
        id: session_id, user_id: user.id.clone(), device_id, client, device_name, version, remote_address: remote,
        created_at: now, last_activity_at: now, now_playing_item_id: None,
        play_state: json!({"PositionTicks": 0, "CanSeek": true, "IsPaused": false, "IsMuted": false, "VolumeLevel": 100, "PlayMethod": "DirectPlay", "RepeatMode": "RepeatNone", "PlaybackRate": 1.0}),
        capabilities: json!({"PlayableMediaTypes": ["Video", "Audio"], "SupportedCommands": [], "SupportsMediaControl": false, "SupportsSync": false, "SupportsPersistentIdentifier": true}),
    };
    state.db.upsert_session(&play)?;
    Ok((token, play))
}

fn parse_body(body: &Bytes) -> AppResult<Value> {
    if body.is_empty() { return Ok(json!({})); }
    serde_json::from_slice::<Value>(body).map_err(|_| AppError::BadRequest("Request body must be valid JSON".into()))
}

fn auth_result(state: &AppState, user: &User, token: String, play: &PlaySession) -> Value {
    json!({
        "User": user_dto(user, &state.server_id, &state.config.server_name),
        "SessionInfo": session_info_dto(play, &state.server_id),
        "AccessToken": token,
        "ServerId": state.server_id,
    })
}

/// POST /Users/AuthenticateByName — accepts both PascalCase and lowercase Username/Pw keys.
pub async fn authenticate_by_name(State(state): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> AppResult<Json<Value>> {
    let value = parse_body(&body)?;
    let username = json_str(&value, "Username").ok_or_else(|| AppError::Unauthorized("Invalid username or password".into()))?;
    let password = json_get_ci(&value, "Pw").or_else(|| json_get_ci(&value, "Password"))
        .and_then(|v| v.as_str()).unwrap_or("");
    let mut user = match state.db.find_user_by_name(username.trim())? {
        Some(u) if u.enabled => u,
        _ => return Err(AppError::Unauthorized("Invalid username or password".into())),
    };
    if !verify_password(&user.password_hash, password) {
        return Err(AppError::Unauthorized("Invalid username or password".into()));
    }
    let ident = client_identity(&headers);
    let (token, play) = issue_session(&state, &user, &ident, remote_address(&headers))?;
    let now = now_unix();
    state.db.touch_login(&user.id)?;
    user.last_login_at = Some(now);
    Ok(Json(auth_result(&state, &user, token, &play)))
}

/// POST /Users/{Id}/Authenticate — legacy password-only authentication for a known user id.
pub async fn authenticate_by_id(State(state): State<Arc<AppState>>, Path(id): Path<String>, headers: HeaderMap, body: Bytes) -> AppResult<Json<Value>> {
    let value = parse_body(&body)?;
    let password = json_get_ci(&value, "Pw").or_else(|| json_get_ci(&value, "Password")).and_then(|v| v.as_str()).unwrap_or("");
    let mut user = match state.db.find_user_by_id(&id)? { Some(u) if u.enabled => u, _ => return Err(AppError::Unauthorized("Invalid username or password".into())) };
    if !verify_password(&user.password_hash, password) { return Err(AppError::Unauthorized("Invalid username or password".into())); }
    let ident = client_identity(&headers);
    let (token, play) = issue_session(&state, &user, &ident, remote_address(&headers))?;
    let now = now_unix();
    state.db.touch_login(&user.id)?;
    user.last_login_at = Some(now);
    Ok(Json(auth_result(&state, &user, token, &play)))
}

pub async fn logout(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>) -> AppResult<StatusCode> {
    state.db.delete_token(&ctx.session.token_hash)?;
    state.db.delete_tokens_for_session(&ctx.session.session_id)?;
    state.db.delete_session(&ctx.session.session_id)?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn public_users(State(state): State<Arc<AppState>>) -> AppResult<Json<Value>> {
    let users: Vec<Value> = state.db.list_users()?.iter().filter(|u| u.enabled).map(|u| public_user_dto(u, &state.server_id, &state.config.server_name)).collect();
    Ok(Json(Value::Array(users)))
}

pub async fn get_user(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    let id = if id.eq_ignore_ascii_case("me") { ctx.user_id().to_string() } else { id };
    if id != ctx.user_id() && !ctx.is_admin() { return Err(AppError::Forbidden("You may only view your own account".into())); }
    let user = state.db.find_user_by_id(&id)?.ok_or_else(|| AppError::NotFound("User not found".into()))?;
    Ok(Json(user_dto(&user, &state.server_id, &state.config.server_name)))
}

pub async fn me(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>) -> AppResult<Json<Value>> {
    let user = state.db.find_user_by_id(ctx.user_id())?.ok_or_else(|| AppError::NotFound("User not found".into()))?;
    Ok(Json(user_dto(&user, &state.server_id, &state.config.server_name)))
}

fn system_info_public_value(state: &AppState) -> Value {
    let addr = format!("http://{}", state.config.bind);
    json!({
        "Id": state.server_id, "ServerName": state.config.server_name, "Version": env!("CARGO_PKG_VERSION"),
        "OperatingSystem": std::env::consts::OS, "LocalAddress": addr, "LocalAddresses": [addr], "WanAddress": "", "RemoteAddresses": [],
        "ProductName": "Lumen", "ServerVersion": env!("CARGO_PKG_VERSION"), "StartupWizardCompleted": true
    })
}

pub async fn system_info_public(State(state): State<Arc<AppState>>) -> Json<Value> { Json(system_info_public_value(&state)) }

pub async fn system_info(State(state): State<Arc<AppState>>) -> Json<Value> {
    let mut v = system_info_public_value(&state);
    let data_dir = state.config.data_dir.to_string_lossy().to_string();
    let port = state.config.bind.rsplit(':').next().and_then(|p| p.parse::<u16>().ok()).unwrap_or(8096);
    if let Some(obj) = v.as_object_mut() {
        for (k, val) in [
            ("OperatingSystemDisplayName", json!(std::env::consts::OS)), ("PackageName", json!("lumen-emby")),
            ("SystemUpdateLevel", json!("Release")), ("HasPendingRestart", json!(false)), ("IsShuttingDown", json!(false)),
            ("SupportsLibraryMonitor", json!(false)), ("SupportsLocalPortConfiguration", json!(false)), ("SupportsWakeServer", json!(false)),
            ("WebSocketPortNumber", json!(port)), ("HttpServerPortNumber", json!(port)), ("HttpsPortNumber", json!(0)), ("SupportsHttps", json!(false)),
            ("CompletedInstallations", json!([])), ("CanSelfRestart", json!(false)), ("CanSelfUpdate", json!(false)), ("CanLaunchWebBrowser", json!(false)),
            ("ProgramDataPath", json!(data_dir)), ("ItemsByNamePath", json!(data_dir)), ("CachePath", json!(data_dir)), ("LogPath", json!(data_dir)),
            ("InternalMetadataPath", json!(data_dir)), ("TranscodingTempPath", json!(format!("{data_dir}/transcode"))),
            ("HasUpdateAvailable", json!(false)), ("HardwareAccelerationType", json!("none")), ("EncoderLocation", json!("System")),
            ("WakeOnLanInfo", json!([])), ("IsInMaintenanceMode", json!(false)), ("HasImageEnhancers", json!(false)), ("SupportsAutoRunAtStartup", json!(false)),
        ] { obj.insert(k.to_string(), val); }
    }
    Json(v)
}

pub async fn ping() -> impl IntoResponse { (StatusCode::OK, [(header::CONTENT_TYPE, "text/plain; charset=utf-8")], "Emby Server") }
pub async fn health() -> Json<Value> { Json(json!({"status": "ok", "service": "lumen"})) }

/// GET /Sessions — returns bare SessionInfo objects enriched with user and now-playing data.
pub async fn list_sessions(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Query(q): Query<QueryMap>) -> AppResult<Json<Value>> {
    let all = state.db.list_sessions(if ctx.is_admin() { None } else { Some(ctx.user_id()) })?;
    let wanted_id = ci_get(&q, "Id");
    let wanted_device = ci_get(&q, "DeviceId");
    let wanted_user = ci_get(&q, "ControllableByUserId");
    let mut out = Vec::new();
    for s in all {
        if let Some(id) = wanted_id { if !s.id.eq_ignore_ascii_case(id) { continue; } }
        if let Some(d) = wanted_device { if s.device_id != d { continue; } }
        if let Some(u) = wanted_user { if s.user_id != u { continue; } }
        let mut v = session_info_dto(&s, &state.server_id);
        if let Some(user) = state.db.find_user_by_id(&s.user_id)? { v["UserName"] = json!(user.name); }
        if let Some(item_id) = &s.now_playing_item_id {
            if let Some(item) = state.db.get_item(item_id)? {
                v["NowPlayingItem"] = crate::dto::item_dto(&state, &item, Some(&s.user_id), None);
            }
        }
        out.push(v);
    }
    Ok(Json(Value::Array(out)))
}

/// POST /Sessions/Capabilities[/Full] — stores client capabilities for diagnostics.
pub async fn set_capabilities(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, body: Bytes) -> AppResult<StatusCode> {
    let value = parse_body(&body)?;
    if let Some(mut s) = state.db.get_session(&ctx.session.session_id)? {
        s.capabilities = value;
        s.last_activity_at = now_unix();
        state.db.upsert_session(&s)?;
    }
    Ok(StatusCode::NO_CONTENT)
}

pub async fn delete_session(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path(id): Path<String>) -> AppResult<StatusCode> {
    if let Some(s) = state.db.get_session(&id)? {
        if !ctx.is_admin() && s.user_id != ctx.user_id() { return Err(AppError::Forbidden("Not your session".into())); }
        state.db.delete_tokens_for_session(&id)?;
        state.db.delete_session(&id)?;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Unused helper kept for handlers that accept form or query auth hints.
pub fn parse_optional_bool(q: &QueryMap, key: &str) -> Option<bool> { ci_get(q, key).and_then(parse_bool) }
pub fn now_iso() -> String { format_iso8601(now_unix()) }