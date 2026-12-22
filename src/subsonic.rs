//! Subsonic / OpenSubsonic-compatible music API for Lumen.
//!
//! This module implements a dependency-free, read-only subset of the classic Subsonic
//! REST API (JSON and XML envelopes) for music libraries. It is mounted separately
//! from the Emby-compatible routes so it can authenticate with Subsonic credentials
//! (u/p, or the classic salted MD5 token t = md5(password + s)).
//!
//! Design notes:
//! - JSON is the canonical internal payload; the XML renderer follows the classic
//!   Subsonic XML shapes (attributes for scalar fields, repeated child elements for
//!   arrays, lyrics value as character data).
//! - No transcoding is performed or advertised. stream and download serve the
//!   original bytes through the existing media helpers (local Range handling and
//!   remote-link relay are therefore shared with the Emby side).
//! - Only OpenSubsonic extension formPost is advertised (the router accepts
//!   application/x-www-form-urlencoded POST bodies in addition to GET query strings).

use std::cmp::Reverse;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use serde_json::{json, Map, Value};

use crate::error::AppError;
use crate::items::runtime_of;
use crate::models::{Library, StoredItem, UserItemData};
use crate::state::AppState;
use crate::timeutil::now_unix;

const API_VERSION: &str = "1.16.1";
const SERVER_TYPE: &str = "lumen";
const IGNORED_ARTICLES: &str = "The El La Los Las Le Les";
const TICKS_PER_SECOND: i64 = 10_000_000;

/// Build the Subsonic router. The caller supplies the state and must NOT wrap this
/// router in the Emby authentication middleware: Subsonic requests authenticate
/// internally from their own u/p/t/s parameters.
pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/rest/:endpoint", get(rest_get).post(rest_post))
        .with_state(state)
}

async fn rest_get(
    State(state): State<Arc<AppState>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    Path(raw_endpoint): Path<String>,
) -> Response {
    handle_request(&state, &method, &uri, &headers, &raw_endpoint, None).await
}

async fn rest_post(
    State(state): State<Arc<AppState>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    Path(raw_endpoint): Path<String>,
    body: Bytes,
) -> Response {
    handle_request(&state, &method, &uri, &headers, &raw_endpoint, Some(body.as_ref())).await
}

async fn handle_request(
    state: &AppState,
    method: &Method,
    uri: &Uri,
    headers: &HeaderMap,
    raw_endpoint: &str,
    body: Option<&[u8]>,
) -> Response {
    let trimmed = raw_endpoint.trim_matches('/');
    let endpoint = trimmed.strip_suffix(".view").unwrap_or(trimmed).to_ascii_lowercase();
    let mut params: Vec<(String, String)> = uri
        .query()
        .map(|q| url::form_urlencoded::parse(q.as_bytes()).into_owned().collect())
        .unwrap_or_default();
    if let Some(bytes) = body {
        if !bytes.is_empty() {
            let content_type = headers
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            // Subsonic formPost clients send urlencoded bodies. Be lenient when the
            // header is absent (some clients omit it); ignore other body types.
            if content_type.is_empty() || content_type == "application/x-www-form-urlencoded" {
                params.extend(url::form_urlencoded::parse(bytes).into_owned());
            }
        }
    }

    let binary = matches!(endpoint.as_str(), "stream" | "download" | "getcoverart");
    let wants_json = getp(&params, "f").map(|f| f.trim().eq_ignore_ascii_case("json")).unwrap_or(false);

    if binary {
        match handle_binary(state, &endpoint, &params, method, headers).await {
            Ok(response) => response,
            // Binary endpoints always report failures as classic XML error documents,
            // regardless of f=json or success content type.
            Err(fail) => error_xml_response(StatusCode::OK, &fail),
        }
    } else {
        match handle_json(state, &endpoint, &params) {
            Ok(payload) => {
                if wants_json {
                    json_response(StatusCode::OK, &payload)
                } else {
                    xml_response(StatusCode::OK, &payload)
                }
            }
            Err(fail) => {
                if wants_json {
                    error_json_response(StatusCode::OK, &fail)
                } else {
                    error_xml_response(StatusCode::OK, &fail)
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Errors and authentication
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Fail {
    code: i32,
    message: String,
}

impl Fail {
    fn new(code: i32, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }
    fn missing() -> Self {
        Self::new(10, "Required parameter is missing")
    }
    fn not_found() -> Self {
        Self::new(70, "Requested data not found")
    }
    fn internal() -> Self {
        Self::new(0, "Internal Server Error")
    }
    fn invalid() -> Self {
        Self::new(0, "Invalid parameter")
    }
    fn bad_credentials() -> Self {
        Self::new(40, "Wrong username or password")
    }
    fn from_app(err: &AppError) -> Self {
        match err {
            AppError::NotFound(_) => Self::not_found(),
            AppError::Forbidden(_) | AppError::Unauthorized(_) => {
                Self::new(50, "User is not authorized for the given operation")
            }
            AppError::BadRequest(_) => Self::invalid(),
            AppError::Unavailable(_) => Self::new(0, "Generic error"),
            _ => Self::internal(),
        }
    }
}

struct AuthConfig {
    enabled: bool,
    username: String,
    password: Option<String>,
}

fn load_auth_config(state: &AppState) -> AuthConfig {
    let flag = state.db.get_setting("subsonic_enabled").ok().flatten().unwrap_or_default();
    let enabled = matches!(
        flag.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    );
    let configured_user = state.db.get_setting("subsonic_username").ok().flatten().unwrap_or_default();
    let username = if configured_user.trim().is_empty() {
        state.config.local_user_name.trim().to_string()
    } else {
        configured_user.trim().to_string()
    };
    let password = state
        .db
        .get_setting("subsonic_password")
        .ok()
        .flatten()
        .filter(|p| !p.is_empty());
    AuthConfig { enabled, username, password }
}

impl AuthConfig {
    fn usable(&self) -> Option<&str> {
        if !self.enabled || self.username.is_empty() {
            return None;
        }
        self.password.as_deref().filter(|p| !p.is_empty())
    }
}

struct AuthCtx {
    /// Canonical username configured for Subsonic login (not necessarily the raw u param).
    username: String,
    /// Local Lumen user whose favorites and play counts are updated.
    user_id: String,
    is_admin: bool,
}

fn resolve_user(state: &AppState, username: &str) -> Result<(String, bool), Fail> {
    let lookup = |name: &str| -> Result<Option<(String, bool)>, Fail> {
        let user = state.db.find_user_by_name(name).map_err(|_| Fail::internal())?;
        Ok(user.filter(|u| u.enabled).map(|u| (u.id, u.is_admin)))
    };
    if let Some(found) = lookup(username)? {
        return Ok(found);
    }
    if let Some(found) = lookup(&state.config.local_user_name)? {
        return Ok(found);
    }
    Ok((state.local_user.id.clone(), state.local_user.is_admin))
}

fn authenticate(state: &AppState, params: &[(String, String)]) -> Result<AuthCtx, Fail> {
    let cfg = load_auth_config(state);
    let password = match cfg.usable() {
        Some(p) => p,
        // Disabled or incomplete configuration is reported like a failed login and
        // never reveals which setting is missing.
        None => return Err(Fail::bad_credentials()),
    };
    let v = getp(params, "v").map(str::trim).unwrap_or("");
    let c = getp(params, "c").map(str::trim).unwrap_or("");
    if v.is_empty() || c.is_empty() {
        return Err(Fail::missing());
    }
    if getp(params, "apiKey").map(|k| !k.trim().is_empty()).unwrap_or(false) {
        return Err(Fail::new(42, "Provided authentication mechanism not supported"));
    }
    let u = match getp(params, "u") {
        Some(u) if !u.is_empty() => u,
        _ => return Err(Fail::missing()),
    };
    // Keep the comparison constant-time-ish and avoid exposing which field was wrong.
    if !constant_time_eq(u.as_bytes(), cfg.username.as_bytes()) {
        return Err(Fail::bad_credentials());
    }

    let p = getp(params, "p").unwrap_or("");
    let ok = if !p.is_empty() {
        let provided: Option<String> = if let Some(encoded) = p.strip_prefix("enc:") {
            decode_hex(encoded).and_then(|bytes| String::from_utf8(bytes).ok())
        } else {
            Some(p.to_string())
        };
        match provided {
            Some(plain) => constant_time_eq(plain.as_bytes(), password.as_bytes()),
            None => false,
        }
    } else {
        let t = getp(params, "t").map(str::trim).unwrap_or("");
        let s = getp(params, "s").map(str::trim).unwrap_or("");
        if t.is_empty() || s.is_empty() {
            return Err(Fail::missing());
        }
        let expected = md5_hex(format!("{}{}", password, s).as_bytes());
        constant_time_eq(t.to_ascii_lowercase().as_bytes(), expected.as_bytes())
    };
    if !ok {
        return Err(Fail::bad_credentials());
    }
    let (user_id, is_admin) = resolve_user(state, &cfg.username)?;
    Ok(AuthCtx { username: cfg.username, user_id, is_admin })
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn hex_val(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

fn decode_hex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        let hi = hex_val(pair[0])?;
        let lo = hex_val(pair[1])?;
        out.push((hi << 4) | lo);
    }
    Some(out)
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn md5_hex(data: &[u8]) -> String {
    hex_lower(&md5(data))
}

/// RFC 1321 MD5 used only for the classic Subsonic token check
/// (t = md5(password + salt)); not used for any security-sensitive storage.
fn md5(data: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
        5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
        4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
        6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee,
        0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
        0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be,
        0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
        0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa,
        0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
        0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
        0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c,
        0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
        0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05,
        0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
        0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039,
        0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1,
        0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
    ];

    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    let mut a0: u32 = 0x67452301;
    let mut b0: u32 = 0xefcdab89;
    let mut c0: u32 = 0x98badcfe;
    let mut d0: u32 = 0x10325476;

    for chunk in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        for (i, w) in chunk.chunks_exact(4).enumerate() {
            m[i] = u32::from_le_bytes([w[0], w[1], w[2], w[3]]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | (!b & d), i),
                16..=31 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let tmp = d;
            d = c;
            c = b;
            let x = a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(m[g]);
            b = b.wrapping_add(x.rotate_left(S[i]));
            a = tmp;
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..16].copy_from_slice(&d0.to_le_bytes());
    out
}

// ---------------------------------------------------------------------------
// Query parameter helpers
// ---------------------------------------------------------------------------

fn getp<'a>(params: &'a [(String, String)], key: &str) -> Option<&'a str> {
    params.iter().rev().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.as_str())
}

fn nonempty<'a>(params: &'a [(String, String)], key: &str) -> Option<&'a str> {
    getp(params, key).map(str::trim).filter(|v| !v.is_empty())
}

fn allp<'a>(params: &'a [(String, String)], key: &str) -> Vec<&'a str> {
    params
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.trim())
        .filter(|v| !v.is_empty())
        .collect()
}

fn parse_bool_param(raw: Option<&str>, default: bool) -> Result<bool, Fail> {
    match raw.map(str::trim) {
        None | Some("") => Ok(default),
        Some(value) => match value.to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" | "on" => Ok(true),
            "false" | "0" | "no" | "off" => Ok(false),
            _ => Err(Fail::invalid()),
        },
    }
}

fn parse_opt_nonneg(params: &[(String, String)], key: &str) -> Result<Option<i64>, Fail> {
    match getp(params, key).map(str::trim) {
        Some(raw) if !raw.is_empty() => {
            let value: i64 = raw.parse().map_err(|_| Fail::invalid())?;
            if value < 0 {
                return Err(Fail::invalid());
            }
            Ok(Some(value))
        }
        _ => Ok(None),
    }
}

fn parse_nonneg(params: &[(String, String)], key: &str, default: i64) -> Result<i64, Fail> {
    Ok(parse_opt_nonneg(params, key)?.unwrap_or(default))
}

fn page_slice<T>(items: &[T], offset: i64, size: i64) -> &[T] {
    let total = items.len();
    let start = (offset.max(0) as usize).min(total);
    let take = (size.max(0) as usize).min(total - start);
    &items[start..start + take]
}

fn timestamp_iso(unix_seconds: i64) -> String {
    iso8601(unix_seconds)
}

/// Compact UTC ISO-8601 timestamp (YYYY-MM-DDTHH:MM:SSZ) as classic Subsonic clients expect.
fn iso8601(unix_seconds: i64) -> String {
    let secs = if unix_seconds > 0 { unix_seconds } else { 0 };
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        year,
        month,
        day,
        sod / 3600,
        (sod % 3600) / 60,
        sod % 60
    )
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = (if z >= 0 { z } else { z - 146_096 }) / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

fn starred_for_item(item: &StoredItem, favorite: bool) -> Option<String> {
    if !favorite {
        return None;
    }
    // user_item_data has no star timestamp column. The wire marker is only a
    // presence flag for DSub-style clients; getStarred2 is authoritative for membership.
    let ts = if item.date_created > 0 { item.date_created } else { item.date_modified };
    Some(timestamp_iso(ts))
}

fn starred_attr(item: &StoredItem, data: Option<&HashMap<String, UserItemData>>) -> Option<String> {
    let favorite = data.and_then(|m| m.get(&item.id)).map(|u| u.is_favorite).unwrap_or(false);
    starred_for_item(item, favorite)
}

fn is_favorite(data: &HashMap<String, UserItemData>, id: &str) -> bool {
    data.get(id).map(|u| u.is_favorite).unwrap_or(false)
}

// ---------------------------------------------------------------------------
// Responses: JSON and XML envelopes
// ---------------------------------------------------------------------------

fn base_json(status: &str) -> Map<String, Value> {
    let mut resp = Map::new();
    resp.insert("status".to_string(), json!(status));
    resp.insert("version".to_string(), json!(API_VERSION));
    resp.insert("type".to_string(), json!(SERVER_TYPE));
    resp.insert("serverVersion".to_string(), json!(env!("CARGO_PKG_VERSION")));
    resp.insert("openSubsonic".to_string(), json!(true));
    resp
}

fn json_response(status: StatusCode, payload: &Value) -> Response {
    let mut resp = base_json("ok");
    if let Value::Object(map) = payload {
        for (k, v) in map {
            resp.insert(k.clone(), v.clone());
        }
    }
    let body = Value::Object(
        [("subsonic-response".to_string(), Value::Object(resp))].into_iter().collect(),
    );
    let text = serde_json::to_string(&body).unwrap_or_else(|_| {
        "{\"subsonic-response\":{\"status\":\"failed\",\"version\":\"1.16.1\",\"type\":\"lumen\",\"error\":{\"code\":0,\"message\":\"Internal Server Error\"}}}".to_string()
    });
    (status, [(header::CONTENT_TYPE, "application/json; charset=utf-8")], text).into_response()
}

fn error_json_response(status: StatusCode, fail: &Fail) -> Response {
    let mut resp = base_json("failed");
    let mut err = Map::new();
    err.insert("code".to_string(), json!(fail.code));
    err.insert("message".to_string(), json!(fail.message));
    resp.insert("error".to_string(), Value::Object(err));
    let body = Value::Object(
        [("subsonic-response".to_string(), Value::Object(resp))].into_iter().collect(),
    );
    (status, [(header::CONTENT_TYPE, "application/json; charset=utf-8")], body.to_string()).into_response()
}

fn xml_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for c in input.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' | '\n' | '\r' => out.push(c),
            // XML 1.0 forbids most C0 control characters and non-characters.
            c if (c as u32) < 0x20 || c == '\u{fffe}' || c == '\u{ffff}' => {}
            c => out.push(c),
        }
    }
    out
}

fn scalar_to_xml_text(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Bool(b) => Some(if *b { "true".to_string() } else { "false".to_string() }),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn write_xml_field(out: &mut String, name: &str, value: &Value) {
    match value {
        Value::Array(items) => {
            // Repetition of the same element name directly under the current parent.
            // This is how XML encodes JSON arrays such as openSubsonicExtensions.
            for item in items {
                write_xml_named_value(out, name, item);
            }
        }
        Value::Null => {}
        _ => write_xml_named_value(out, name, value),
    }
}

fn write_xml_named_value(out: &mut String, name: &str, value: &Value) {
    match value {
        Value::Object(map) => {
            let lyrics = name == "lyrics";
            out.push('<');
            out.push_str(name);
            for (k, v) in map {
                if matches!(v, Value::Object(_) | Value::Array(_) | Value::Null) {
                    continue;
                }
                // lyrics.value is XML character data, not an attribute.
                if lyrics && k == "value" {
                    continue;
                }
                if let Some(text) = scalar_to_xml_text(v) {
                    out.push(' ');
                    out.push_str(k);
                    out.push_str("=\"");
                    out.push_str(&xml_escape(&text));
                    out.push('"');
                }
            }
            out.push('>');
            if lyrics {
                if let Some(Value::String(text)) = map.get("value") {
                    out.push_str(&xml_escape(text));
                }
            }
            for (k, v) in map {
                match v {
                    Value::Array(items) => {
                        for item in items {
                            write_xml_named_value(out, k, item);
                        }
                    }
                    Value::Object(_) => write_xml_named_value(out, k, v),
                    _ => {
                        if lyrics && k == "value" {
                            continue;
                        }
                    }
                }
            }
            out.push_str("</");
            out.push_str(name);
            out.push('>');
        }
        Value::Array(items) => {
            for item in items {
                write_xml_named_value(out, name, item);
            }
        }
        Value::Null => {}
        _ => {
            out.push('<');
            out.push_str(name);
            out.push('>');
            if let Some(text) = scalar_to_xml_text(value) {
                out.push_str(&xml_escape(&text));
            }
            out.push_str("</");
            out.push_str(name);
            out.push('>');
        }
    }
}

fn render_xml_ok(payload: &Value) -> String {
    let mut out = String::with_capacity(512);
    out.push_str("<subsonic-response xmlns=\"http://subsonic.org/restapi\" status=\"ok\" version=\"");
    out.push_str(API_VERSION);
    out.push_str("\" type=\"");
    out.push_str(SERVER_TYPE);
    out.push_str("\" serverVersion=\"");
    out.push_str(&xml_escape(env!("CARGO_PKG_VERSION")));
    out.push_str("\" openSubsonic=\"true\">");
    if let Value::Object(map) = payload {
        for (k, v) in map {
            write_xml_field(&mut out, k, v);
        }
    }
    out.push_str("</subsonic-response>");
    out
}

fn xml_response(status: StatusCode, payload: &Value) -> Response {
    let body = render_xml_ok(payload);
    (status, [(header::CONTENT_TYPE, "application/xml; charset=utf-8")], body).into_response()
}

fn error_xml_response(status: StatusCode, fail: &Fail) -> Response {
    let body = format!(
        "<subsonic-response xmlns=\"http://subsonic.org/restapi\" status=\"failed\" version=\"{}\" type=\"{}\" serverVersion=\"{}\" openSubsonic=\"true\"><error code=\"{}\" message=\"{}\"/></subsonic-response>",
        API_VERSION,
        SERVER_TYPE,
        xml_escape(env!("CARGO_PKG_VERSION")),
        fail.code,
        xml_escape(&fail.message)
    );
    // Classic Subsonic error documents, including binary endpoint failures, use the
    // text/xml content type so media clients recognize that no media bytes follow.
    (status, [(header::CONTENT_TYPE, "text/xml; charset=utf-8")], body).into_response()
}

// ---------------------------------------------------------------------------
// Music library helpers
// ---------------------------------------------------------------------------

fn music_libraries(state: &AppState) -> Result<Vec<Library>, Fail> {
    let libs = state.db.list_libraries().map_err(|_| Fail::internal())?;
    Ok(libs.into_iter().filter(|l| l.collection_type.eq_ignore_ascii_case("music")).collect())
}

fn selected_library_ids(state: &AppState, params: &[(String, String)]) -> Result<Vec<String>, Fail> {
    let libs = music_libraries(state)?;
    let raw = getp(params, "musicFolderId").map(str::trim).unwrap_or("");
    if raw.is_empty() {
        return Ok(libs.into_iter().map(|l| l.id).collect());
    }
    let index: usize = raw.parse().map_err(|_| Fail::new(0, "Invalid musicFolderId"))?;
    match libs.get(index) {
        Some(lib) => Ok(vec![lib.id.clone()]),
        None => Err(Fail::not_found()),
    }
}

fn load_items(state: &AppState, library_ids: &[String]) -> Result<Vec<StoredItem>, Fail> {
    let mut items = Vec::new();
    for library_id in library_ids {
        let mut loaded = state.db.list_items_by_library(library_id).map_err(|_| Fail::internal())?;
        items.append(&mut loaded);
    }
    Ok(items)
}

fn user_data(state: &AppState, user_id: &str) -> Result<HashMap<String, UserItemData>, Fail> {
    state.db.user_data_map(user_id).map_err(|_| Fail::internal())
}

fn audio_album_id(song: &StoredItem) -> Option<&str> {
    song.album_id
        .as_deref()
        .filter(|s| !s.is_empty())
        .or_else(|| song.parent_id.as_deref().filter(|s| !s.is_empty()))
}

fn has_primary(item: &StoredItem) -> bool {
    item.images
        .iter()
        .any(|img| img.image_type.eq_ignore_ascii_case("Primary") && img.index == 0)
}

fn album_artist_name(album: &StoredItem, artist_item: Option<&StoredItem>) -> Option<String> {
    album
        .artists
        .iter()
        .find(|s| !s.trim().is_empty())
        .cloned()
        .or_else(|| album.series_name.clone().filter(|s| !s.trim().is_empty()))
        .or_else(|| artist_item.map(|a| a.name.clone()).filter(|s| !s.trim().is_empty()))
}

fn cmp_text(a: &str, b: &str) -> std::cmp::Ordering {
    a.to_lowercase().cmp(&b.to_lowercase())
}

fn album_order_key(a: &StoredItem) -> (String, i64, String) {
    (a.name.to_lowercase(), a.production_year.unwrap_or(0), a.id.clone())
}

fn song_order_key(s: &StoredItem) -> (String, String, i64, i64, String, String) {
    (
        s.artists.first().cloned().unwrap_or_default().to_lowercase(),
        s.album_name.clone().unwrap_or_default().to_lowercase(),
        s.parent_index_number.unwrap_or(1),
        s.index_number.unwrap_or(i64::MAX),
        s.name.to_lowercase(),
        s.id.clone(),
    )
}

fn song_track_key(s: &StoredItem) -> (i64, i64, String, String) {
    (
        s.parent_index_number.unwrap_or(1),
        s.index_number.unwrap_or(i64::MAX),
        s.name.to_lowercase(),
        s.id.clone(),
    )
}

fn index_letter(item: &StoredItem) -> String {
    let base = {
        let sort = item.sort_name.trim();
        if sort.is_empty() { item.name.trim() } else { sort }
    };
    match base.chars().next() {
        Some(c) if c.is_ascii_alphabetic() => c.to_ascii_uppercase().to_string(),
        _ => "#".to_string(),
    }
}

fn audio_content_type(ext: &str) -> &'static str {
    match ext {
        "mp3" => "audio/mpeg",
        "flac" => "audio/flac",
        "m4a" | "mp4" | "m4b" | "m4r" | "alac" => "audio/mp4",
        "aac" => "audio/aac",
        "ogg" | "oga" => "audio/ogg",
        "opus" => "audio/ogg",
        "wav" | "wave" => "audio/wav",
        "wma" => "audio/x-ms-wma",
        "ape" => "audio/x-ape",
        "wv" => "audio/x-wavpack",
        "aif" | "aiff" => "audio/aiff",
        "mka" => "audio/x-matroska",
        "dsf" => "audio/x-dsf",
        "dff" => "audio/x-dff",
        "mpc" => "audio/x-musepack",
        _ => "application/octet-stream",
    }
}

/// Index of the music items of one or more libraries. All returned references
/// borrow from the input slice; no items are synthesized.
struct MusicIndex<'a> {
    artists: Vec<&'a StoredItem>,
    albums: Vec<&'a StoredItem>,
    songs: Vec<&'a StoredItem>,
    artist_by_id: HashMap<&'a str, &'a StoredItem>,
    album_by_id: HashMap<&'a str, &'a StoredItem>,
    albums_by_artist: HashMap<&'a str, Vec<&'a StoredItem>>,
    tracks_by_album: HashMap<&'a str, Vec<&'a StoredItem>>,
}

impl<'a> MusicIndex<'a> {
    fn build(items: &'a [StoredItem]) -> Self {
        let mut artists: Vec<&'a StoredItem> = Vec::new();
        let mut albums: Vec<&'a StoredItem> = Vec::new();
        let mut songs: Vec<&'a StoredItem> = Vec::new();
        let mut artist_by_id: HashMap<&'a str, &'a StoredItem> = HashMap::new();
        let mut album_by_id: HashMap<&'a str, &'a StoredItem> = HashMap::new();
        let mut albums_by_artist: HashMap<&'a str, Vec<&'a StoredItem>> = HashMap::new();
        let mut tracks_by_album: HashMap<&'a str, Vec<&'a StoredItem>> = HashMap::new();

        for item in items {
            match item.item_type.as_str() {
                "MusicArtist" => {
                    artists.push(item);
                    artist_by_id.insert(item.id.as_str(), item);
                }
                "MusicAlbum" => {
                    albums.push(item);
                    album_by_id.insert(item.id.as_str(), item);
                    if let Some(artist_id) = item.parent_id.as_deref().filter(|s| !s.is_empty()) {
                        albums_by_artist.entry(artist_id).or_default().push(item);
                    }
                }
                "Audio" => {
                    songs.push(item);
                    if let Some(album_id) = audio_album_id(item) {
                        tracks_by_album.entry(album_id).or_default().push(item);
                    }
                }
                _ => {}
            }
        }

        artists.sort_by(|a, b| cmp_text(&a.name, &b.name).then_with(|| a.id.cmp(&b.id)));
        albums.sort_by(|a, b| album_order_key(a).cmp(&album_order_key(b)));
        songs.sort_by(|a, b| song_order_key(a).cmp(&song_order_key(b)));
        for list in albums_by_artist.values_mut() {
            list.sort_by(|a, b| album_order_key(a).cmp(&album_order_key(b)));
        }
        for list in tracks_by_album.values_mut() {
            list.sort_by(|a, b| song_track_key(a).cmp(&song_track_key(b)));
        }

        Self { artists, albums, songs, artist_by_id, album_by_id, albums_by_artist, tracks_by_album }
    }

    fn albums_for(&self, artist_id: &str) -> &[&'a StoredItem] {
        self.albums_by_artist.get(artist_id).map(|v| v.as_slice()).unwrap_or(&[])
    }

    fn tracks_for(&self, album_id: &str) -> &[&'a StoredItem] {
        self.tracks_by_album.get(album_id).map(|v| v.as_slice()).unwrap_or(&[])
    }

    fn album_artist(&self, album: &StoredItem) -> Option<&'a StoredItem> {
        let parent = album.parent_id.as_deref()?;
        self.artist_by_id.get(parent).copied()
    }

    fn cover_for_album(&self, album: &StoredItem) -> Option<String> {
        if has_primary(album) {
            return Some(album.id.clone());
        }
        let artist = self.album_artist(album)?;
        if has_primary(artist) {
            return Some(artist.id.clone());
        }
        None
    }

    fn cover_for_song(&self, song: &StoredItem, album: Option<&StoredItem>) -> Option<String> {
        if has_primary(song) {
            return Some(song.id.clone());
        }
        let album = album?;
        if has_primary(album) {
            return Some(album.id.clone());
        }
        let artist = self.album_artist(album)?;
        if has_primary(artist) {
            return Some(artist.id.clone());
        }
        None
    }

    fn artist_cover(&self, artist: &StoredItem) -> Option<String> {
        if has_primary(artist) {
            return Some(artist.id.clone());
        }
        self.albums_for(&artist.id)
            .iter()
            .find(|a| has_primary(a))
            .map(|a| a.id.clone())
    }

    fn album_plays(&self, album: &StoredItem, data: &HashMap<String, UserItemData>) -> i64 {
        self.tracks_for(&album.id)
            .iter()
            .map(|t| data.get(&t.id).map(|u| u.play_count).unwrap_or(0))
            .sum()
    }

    fn recent_played_at(&self, album: &StoredItem, data: &HashMap<String, UserItemData>) -> i64 {
        self.tracks_for(&album.id)
            .iter()
            .filter_map(|t| data.get(&t.id).and_then(|u| u.last_played_at))
            .max()
            .unwrap_or(0)
    }

    fn album_artist_sort_name(&self, album: &StoredItem) -> String {
        album_artist_name(album, self.album_artist(album)).unwrap_or_default().to_lowercase()
    }

    fn artist_value(&self, artist: &StoredItem, data: Option<&HashMap<String, UserItemData>>) -> Value {
        let mut m = Map::new();
        m.insert("id".to_string(), json!(artist.id));
        m.insert("name".to_string(), json!(artist.name));
        if let Some(cover) = self.artist_cover(artist) {
            m.insert("coverArt".to_string(), json!(cover));
        }
        m.insert("albumCount".to_string(), json!(self.albums_for(&artist.id).len()));
        if let Some(starred) = starred_attr(artist, data) {
            m.insert("starred".to_string(), json!(starred));
        }
        Value::Object(m)
    }

    fn album_value(&self, album: &StoredItem, data: Option<&HashMap<String, UserItemData>>) -> Value {
        let artist_item = self.album_artist(album);
        let tracks = self.tracks_for(&album.id);
        let mut m = Map::new();
        m.insert("id".to_string(), json!(album.id));
        m.insert("name".to_string(), json!(album.name));
        if let Some(name) = album_artist_name(album, artist_item) {
            m.insert("artist".to_string(), json!(name));
        }
        let artist_id = album
            .parent_id
            .clone()
            .filter(|s| !s.is_empty())
            .or_else(|| artist_item.map(|a| a.id.clone()));
        if let Some(id) = artist_id {
            m.insert("artistId".to_string(), json!(id));
        }
        if let Some(cover) = self.cover_for_album(album) {
            m.insert("coverArt".to_string(), json!(cover));
        }
        m.insert("songCount".to_string(), json!(tracks.len()));
        let duration: i64 = tracks
            .iter()
            .filter_map(|t| runtime_of(t))
            .map(|ticks| ticks / TICKS_PER_SECOND)
            .filter(|secs| *secs > 0)
            .sum();
        m.insert("duration".to_string(), json!(duration));
        let plays: i64 = data
            .map(|d| tracks.iter().map(|t| d.get(&t.id).map(|u| u.play_count).unwrap_or(0)).sum())
            .unwrap_or(0);
        if plays > 0 {
            m.insert("playCount".to_string(), json!(plays));
        }
        if let Some(starred) = starred_attr(album, data) {
            m.insert("starred".to_string(), json!(starred));
        }
        m.insert("created".to_string(), json!(timestamp_iso(album.date_created)));
        if let Some(year) = album.production_year.filter(|y| *y > 0) {
            m.insert("year".to_string(), json!(year));
        }
        if let Some(genre) = album.genres.iter().find(|g| !g.trim().is_empty()) {
            m.insert("genre".to_string(), json!(genre));
        }
        Value::Object(m)
    }

    fn legacy_album_value(&self, album: &StoredItem, data: Option<&HashMap<String, UserItemData>>) -> Value {
        let artist_item = self.album_artist(album);
        let tracks = self.tracks_for(&album.id);
        let mut m = Map::new();
        m.insert("id".to_string(), json!(album.id));
        m.insert("isDir".to_string(), json!(true));
        m.insert("title".to_string(), json!(album.name));
        m.insert("name".to_string(), json!(album.name));
        m.insert("album".to_string(), json!(album.name));
        if let Some(name) = album_artist_name(album, artist_item) {
            m.insert("artist".to_string(), json!(name));
        }
        let artist_id = album
            .parent_id
            .clone()
            .filter(|s| !s.is_empty())
            .or_else(|| artist_item.map(|a| a.id.clone()));
        if let Some(id) = artist_id {
            m.insert("artistId".to_string(), json!(id));
        }
        if let Some(cover) = self.cover_for_album(album) {
            m.insert("coverArt".to_string(), json!(cover));
        }
        m.insert("songCount".to_string(), json!(tracks.len()));
        let duration: i64 = tracks
            .iter()
            .filter_map(|t| runtime_of(t))
            .map(|ticks| ticks / TICKS_PER_SECOND)
            .filter(|secs| *secs > 0)
            .sum();
        m.insert("duration".to_string(), json!(duration));
        let plays: i64 = data
            .map(|d| tracks.iter().map(|t| d.get(&t.id).map(|u| u.play_count).unwrap_or(0)).sum())
            .unwrap_or(0);
        if plays > 0 {
            m.insert("playCount".to_string(), json!(plays));
        }
        if let Some(starred) = starred_attr(album, data) {
            m.insert("starred".to_string(), json!(starred));
        }
        m.insert("created".to_string(), json!(timestamp_iso(album.date_created)));
        if let Some(year) = album.production_year.filter(|y| *y > 0) {
            m.insert("year".to_string(), json!(year));
        }
        if let Some(genre) = album.genres.iter().find(|g| !g.trim().is_empty()) {
            m.insert("genre".to_string(), json!(genre));
        }
        Value::Object(m)
    }

    fn song_value(&self, song: &StoredItem, data: Option<&HashMap<String, UserItemData>>) -> Value {
        let album = audio_album_id(song).and_then(|id| self.album_by_id.get(id).copied());
        let artist = album.and_then(|a| self.album_artist(a));
        let cover = self.cover_for_song(song, album);
        song_to_child(song, album, artist, cover.as_deref(), data.and_then(|m| m.get(&song.id)))
    }
}

fn song_to_child(
    song: &StoredItem,
    album: Option<&StoredItem>,
    artist: Option<&StoredItem>,
    cover_art: Option<&str>,
    data: Option<&UserItemData>,
) -> Value {
    let media = song.media.as_ref();
    let mut m = Map::new();

    m.insert("id".to_string(), json!(song.id));
    let album_id = audio_album_id(song).map(str::to_string);
    let parent = song
        .parent_id
        .clone()
        .filter(|s| !s.is_empty())
        .or_else(|| album_id.clone());
    if let Some(parent) = parent {
        m.insert("parent".to_string(), json!(parent));
    }
    if let Some(album_id) = album_id {
        m.insert("albumId".to_string(), json!(album_id));
    }
    m.insert("isDir".to_string(), json!(false));
    m.insert("title".to_string(), json!(song.name));
    m.insert("name".to_string(), json!(song.name));

    let album_name = song
        .album_name
        .clone()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| album.map(|a| a.name.clone()))
        .filter(|s| !s.trim().is_empty());
    if let Some(album_name) = album_name {
        m.insert("album".to_string(), json!(album_name));
    }

    let artist_name = song
        .artists
        .iter()
        .find(|s| !s.trim().is_empty())
        .cloned()
        .or_else(|| song.series_name.clone().filter(|s| !s.trim().is_empty()))
        .or_else(|| {
            album.and_then(|a| a.artists.iter().find(|s| !s.trim().is_empty()).cloned())
        })
        .or_else(|| artist.map(|a| a.name.clone()).filter(|s| !s.trim().is_empty()));
    if let Some(artist_name) = artist_name {
        m.insert("artist".to_string(), json!(artist_name));
    }

    let artist_id = album
        .and_then(|a| a.parent_id.clone().filter(|s| !s.is_empty()))
        .or_else(|| artist.map(|a| a.id.clone()));
    if let Some(artist_id) = artist_id {
        m.insert("artistId".to_string(), json!(artist_id));
    }

    if let Some(track) = song.index_number.filter(|n| *n > 0) {
        m.insert("track".to_string(), json!(track));
    }
    if let Some(disc) = song.parent_index_number.filter(|n| *n > 0) {
        m.insert("discNumber".to_string(), json!(disc));
    }
    if let Some(year) = song.production_year.filter(|y| *y > 0) {
        m.insert("year".to_string(), json!(year));
    }
    if let Some(genre) = song.genres.iter().find(|g| !g.trim().is_empty()) {
        m.insert("genre".to_string(), json!(genre));
    }
    if let Some(cover_art) = cover_art.filter(|c| !c.is_empty()) {
        m.insert("coverArt".to_string(), json!(cover_art));
    }

    let size = if song.size_bytes > 0 {
        song.size_bytes
    } else {
        media.map(|m| m.size_bytes).unwrap_or(0)
    };
    if size > 0 {
        m.insert("size".to_string(), json!(size));
    }

    let container = media
        .map(|m| m.container.as_str())
        .filter(|c| !c.trim().is_empty())
        .or_else(|| song.container.as_deref().filter(|c| !c.trim().is_empty()));
    if let Some(raw) = container {
        let ext = raw
            .trim()
            .trim_start_matches('.')
            .split(',')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        if !ext.is_empty() {
            m.insert("suffix".to_string(), json!(ext));
            m.insert("contentType".to_string(), json!(audio_content_type(&ext)));
        }
    }

    if let Some(ticks) = runtime_of(song) {
        let secs = ticks / TICKS_PER_SECOND;
        if secs > 0 {
            m.insert("duration".to_string(), json!(secs));
        }
    }
    if let Some(kbps) = media.and_then(|m| m.bitrate).filter(|b| *b > 0).map(|b| b / 1000).filter(|k| *k > 0) {
        m.insert("bitRate".to_string(), json!(kbps));
    }
    if let Some(starred) = starred_for_item(song, data.map(|d| d.is_favorite).unwrap_or(false)) {
        m.insert("starred".to_string(), json!(starred));
    }
    if let Some(d) = data {
        if d.play_count > 0 {
            m.insert("playCount".to_string(), json!(d.play_count));
        }
        if let Some(last_played) = d.last_played_at.filter(|v| *v > 0) {
            m.insert("lastPlayed".to_string(), json!(timestamp_iso(last_played)));
        }
    }

    Value::Object(m)
}

fn shuffle<T>(items: &mut [T]) {
    let mut seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9e37_79b9_7f4a_7c15)
        ^ ((std::process::id() as u64).wrapping_shl(32))
        ^ 0xd1b5_4a32_d192_ed03;
    if seed == 0 {
        seed = 0x9e37_79b9_7f4a_7c15;
    }
    let mut i = items.len();
    while i > 1 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let j = (seed % i as u64) as usize;
        i -= 1;
        items.swap(i, j);
    }
}

// ---------------------------------------------------------------------------
// Endpoint dispatch (non-binary)
// ---------------------------------------------------------------------------

fn handle_json(state: &AppState, endpoint: &str, params: &[(String, String)]) -> Result<Value, Fail> {
    // OpenSubsonic discovery is public (no credentials required), but the Subsonic
    // surface as a whole stays hidden until an administrator enables it.
    if endpoint == "getopensubsonicextensions" {
        if load_auth_config(state).usable().is_none() {
            return Err(Fail::bad_credentials());
        }
        return Ok(json!({
            "openSubsonicExtensions": [
                { "name": "formPost", "versions": [1] }
            ]
        }));
    }

    let auth = authenticate(state, params)?;
    match endpoint {
        "ping" => Ok(json!({})),
        "getlicense" => Ok(json!({ "license": { "valid": true } })),
        "getmusicfolders" => music_folders(state),
        "getartists" => get_artists(state, &auth, params),
        "getartist" => get_artist(state, &auth, params),
        "getalbum" => get_album(state, &auth, params),
        "getsong" => get_song(state, &auth, params),
        "getalbumlist2" => get_album_list(state, &auth, params, true),
        "getalbumlist" => get_album_list(state, &auth, params, false),
        "getrandomsongs" => get_random_songs(state, &auth, params),
        "search3" => search_music(state, &auth, params, true),
        "search2" => search_music(state, &auth, params, false),
        "getstarred2" => get_starred2(state, &auth, params),
        "star" => star_or_unstar(state, &auth, params, true),
        "unstar" => star_or_unstar(state, &auth, params, false),
        "scrobble" => scrobble(state, &auth, params),
        "getplaylists" => Ok(json!({ "playlists": {} })),
        "getplaylist" => {
            let _id = nonempty(params, "id").ok_or_else(Fail::missing)?;
            // No persistent playlist store exists in this server; never invent playlists.
            Err(Fail::new(70, "Playlist not found"))
        }
        "getlyrics" => get_lyrics(state, params),
        "getscanstatus" => {
            let scanning = state.scan_lock.try_lock().is_err();
            Ok(json!({ "scanStatus": { "scanning": scanning } }))
        }
        "getuser" => get_user(state, &auth, params),
        _ => Err(Fail::not_found()),
    }
}

fn music_folders(state: &AppState) -> Result<Value, Fail> {
    let libs = music_libraries(state)?;
    let folders: Vec<Value> = libs
        .iter()
        .enumerate()
        .map(|(i, lib)| json!({ "id": i as i64, "name": lib.name }))
        .collect();
    let mut wrap = Map::new();
    if !folders.is_empty() {
        wrap.insert("musicFolder".to_string(), Value::Array(folders));
    }
    Ok(json!({ "musicFolders": Value::Object(wrap) }))
}

fn get_artists(state: &AppState, auth: &AuthCtx, params: &[(String, String)]) -> Result<Value, Fail> {
    let ids = selected_library_ids(state, params)?;
    let items = load_items(state, &ids)?;
    let idx = MusicIndex::build(&items);
    let data = user_data(state, &auth.user_id)?;

    let mut groups: HashMap<String, Vec<&StoredItem>> = HashMap::new();
    for artist in &idx.artists {
        groups.entry(index_letter(artist)).or_default().push(*artist);
    }
    let mut keys: Vec<String> = groups.keys().cloned().collect();
    keys.sort_by(|a, b| (a == "#").cmp(&(b == "#")).then_with(|| a.cmp(b)));

    let mut index_values: Vec<Value> = Vec::new();
    for key in keys {
        let mut list = groups.remove(&key).unwrap_or_default();
        list.sort_by(|a, b| cmp_text(&a.name, &b.name).then_with(|| a.id.cmp(&b.id)));
        let artists: Vec<Value> = list.iter().map(|a| idx.artist_value(a, Some(&data))).collect();
        let mut im = Map::new();
        im.insert("name".to_string(), json!(key));
        if !artists.is_empty() {
            im.insert("artist".to_string(), Value::Array(artists));
        }
        index_values.push(Value::Object(im));
    }

    let mut artists_obj = Map::new();
    artists_obj.insert("ignoredArticles".to_string(), json!(IGNORED_ARTICLES));
    if !index_values.is_empty() {
        artists_obj.insert("index".to_string(), Value::Array(index_values));
    }
    Ok(json!({ "artists": Value::Object(artists_obj) }))
}

fn get_artist(state: &AppState, auth: &AuthCtx, params: &[(String, String)]) -> Result<Value, Fail> {
    let id = nonempty(params, "id").ok_or_else(Fail::missing)?;
    let item = state
        .db
        .get_item(id)
        .map_err(|_| Fail::internal())?
        .filter(|i| i.item_type == "MusicArtist")
        .ok_or_else(Fail::not_found)?;
    let items = load_items(state, &[item.library_id.clone()])?;
    let idx = MusicIndex::build(&items);
    let artist = idx
        .artists
        .iter()
        .copied()
        .find(|a| a.id == item.id)
        .ok_or_else(Fail::not_found)?;
    let data = user_data(state, &auth.user_id)?;
    let albums: Vec<Value> = idx
        .albums_for(&artist.id)
        .iter()
        .map(|a| idx.album_value(*a, Some(&data)))
        .collect();
    let mut value = idx.artist_value(artist, Some(&data));
    if let Value::Object(ref mut map) = value {
        if !albums.is_empty() {
            map.insert("album".to_string(), Value::Array(albums));
        }
    }
    Ok(json!({ "artist": value }))
}

fn get_album(state: &AppState, auth: &AuthCtx, params: &[(String, String)]) -> Result<Value, Fail> {
    let id = nonempty(params, "id").ok_or_else(Fail::missing)?;
    let item = state
        .db
        .get_item(id)
        .map_err(|_| Fail::internal())?
        .filter(|i| i.item_type == "MusicAlbum")
        .ok_or_else(Fail::not_found)?;
    let items = load_items(state, &[item.library_id.clone()])?;
    let idx = MusicIndex::build(&items);
    let album = idx
        .albums
        .iter()
        .copied()
        .find(|a| a.id == item.id)
        .ok_or_else(Fail::not_found)?;
    let data = user_data(state, &auth.user_id)?;
    let songs: Vec<Value> = idx
        .tracks_for(&album.id)
        .iter()
        .map(|t| idx.song_value(*t, Some(&data)))
        .collect();
    let mut value = idx.album_value(album, Some(&data));
    if let Value::Object(ref mut map) = value {
        if !songs.is_empty() {
            map.insert("song".to_string(), Value::Array(songs));
        }
    }
    Ok(json!({ "album": value }))
}

fn get_song(state: &AppState, auth: &AuthCtx, params: &[(String, String)]) -> Result<Value, Fail> {
    let id = nonempty(params, "id").ok_or_else(Fail::missing)?;
    let item = state
        .db
        .get_item(id)
        .map_err(|_| Fail::internal())?
        .filter(|i| i.item_type == "Audio")
        .ok_or_else(Fail::not_found)?;
    let items = load_items(state, &[item.library_id.clone()])?;
    let idx = MusicIndex::build(&items);
    let song = idx
        .songs
        .iter()
        .copied()
        .find(|s| s.id == item.id)
        .ok_or_else(Fail::not_found)?;
    let data = user_data(state, &auth.user_id)?;
    Ok(json!({ "song": idx.song_value(song, Some(&data)) }))
}

fn get_album_list(
    state: &AppState,
    auth: &AuthCtx,
    params: &[(String, String)],
    id3: bool,
) -> Result<Value, Fail> {
    let list_type = getp(params, "type").map(str::trim).unwrap_or("");
    if list_type.is_empty() {
        return Err(Fail::missing());
    }
    let size = parse_nonneg(params, "size", 10)?;
    let offset = parse_nonneg(params, "offset", 0)?;
    let ids = selected_library_ids(state, params)?;
    let items = load_items(state, &ids)?;
    let idx = MusicIndex::build(&items);
    let data = user_data(state, &auth.user_id)?;

    let mut albums: Vec<&StoredItem> = idx.albums.clone();
    match list_type {
        "random" => shuffle(&mut albums),
        "newest" => albums.sort_by_cached_key(|a| (Reverse(a.date_created), a.name.to_lowercase(), a.id.clone())),
        "highest" => albums.sort_by(|a, b| {
            b.community_rating
                .unwrap_or(0.0)
                .partial_cmp(&a.community_rating.unwrap_or(0.0))
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.date_created.cmp(&a.date_created))
                .then_with(|| a.id.cmp(&b.id))
        }),
        "frequent" => albums.sort_by_cached_key(|a| {
            (Reverse(idx.album_plays(a, &data)), a.name.to_lowercase(), a.id.clone())
        }),
        "recent" => albums.sort_by_cached_key(|a| {
            (Reverse(idx.recent_played_at(a, &data)), a.name.to_lowercase(), a.id.clone())
        }),
        "alphabeticalByName" => albums.sort_by_cached_key(|a| (a.name.to_lowercase(), a.id.clone())),
        "alphabeticalByArtist" => albums.sort_by_cached_key(|a| {
            (idx.album_artist_sort_name(a), a.name.to_lowercase(), a.id.clone())
        }),
        "byYear" => {
            let from_year = parse_nonneg(params, "fromYear", 0)?;
            let to_year = parse_nonneg(params, "toYear", 9999)?;
            albums.retain(|a| {
                let year = a.production_year.unwrap_or(0);
                year >= from_year && year <= to_year
            });
            albums.sort_by_cached_key(|a| {
                (Reverse(a.production_year.unwrap_or(0)), a.name.to_lowercase(), a.id.clone())
            });
        }
        "starred" => {
            albums.retain(|a| is_favorite(&data, &a.id));
            albums.sort_by_cached_key(|a| album_order_key(a));
        }
        _ => return Err(Fail::invalid()),
    }

    let page = page_slice(&albums, offset, size);
    let values: Vec<Value> = page
        .iter()
        .map(|a| {
            if id3 {
                idx.album_value(*a, Some(&data))
            } else {
                idx.legacy_album_value(*a, Some(&data))
            }
        })
        .collect();
    let mut wrap = Map::new();
    if !values.is_empty() {
        wrap.insert("album".to_string(), Value::Array(values));
    }
    let key = if id3 { "albumList2" } else { "albumList" };
    Ok(json!({ key: Value::Object(wrap) }))
}

fn get_random_songs(state: &AppState, auth: &AuthCtx, params: &[(String, String)]) -> Result<Value, Fail> {
    let size = parse_nonneg(params, "size", 10)?;
    let ids = selected_library_ids(state, params)?;
    let items = load_items(state, &ids)?;
    let idx = MusicIndex::build(&items);
    let data = user_data(state, &auth.user_id)?;
    let genre = getp(params, "genre").map(str::trim).filter(|g| !g.is_empty()).map(|g| g.to_lowercase());
    let from_year = parse_opt_nonneg(params, "fromYear")?;
    let to_year = parse_opt_nonneg(params, "toYear")?;

    let mut songs: Vec<&StoredItem> = idx
        .songs
        .iter()
        .copied()
        .filter(|song| {
            if let Some(target) = genre.as_deref() {
                if !song.genres.iter().any(|g| g.trim().to_lowercase() == target) {
                    return false;
                }
            }
            if let Some(from) = from_year {
                if song.production_year.unwrap_or(0) < from {
                    return false;
                }
            }
            if let Some(to) = to_year {
                if song.production_year.unwrap_or(0) > to {
                    return false;
                }
            }
            true
        })
        .collect();
    shuffle(&mut songs);
    let page = page_slice(&songs, 0, size);
    let values: Vec<Value> = page.iter().map(|s| idx.song_value(*s, Some(&data))).collect();
    let mut wrap = Map::new();
    if !values.is_empty() {
        wrap.insert("song".to_string(), Value::Array(values));
    }
    Ok(json!({ "randomSongs": Value::Object(wrap) }))
}

fn search_music(
    state: &AppState,
    auth: &AuthCtx,
    params: &[(String, String)],
    id3: bool,
) -> Result<Value, Fail> {
    // An empty query intentionally matches everything: OpenSubsonic requires
    // search3 with an empty query to enumerate the full library for offline sync.
    let query = getp(params, "query").unwrap_or("").trim().to_lowercase();
    let artist_count = parse_nonneg(params, "artistCount", 20)?;
    let artist_offset = parse_nonneg(params, "artistOffset", 0)?;
    let album_count = parse_nonneg(params, "albumCount", 20)?;
    let album_offset = parse_nonneg(params, "albumOffset", 0)?;
    let song_count = parse_nonneg(params, "songCount", 20)?;
    let song_offset = parse_nonneg(params, "songOffset", 0)?;
    let ids = selected_library_ids(state, params)?;
    let items = load_items(state, &ids)?;
    let idx = MusicIndex::build(&items);
    let data = user_data(state, &auth.user_id)?;

    let matches = |haystack: &str| -> bool { query.is_empty() || haystack.to_lowercase().contains(&query) };

    let mut artists: Vec<&StoredItem> = idx
        .artists
        .iter()
        .copied()
        .filter(|a| matches(&a.name) || matches(&a.sort_name))
        .collect();
    artists.sort_by_cached_key(|a| (a.name.to_lowercase(), a.id.clone()));
    let artist_page = page_slice(&artists, artist_offset, artist_count);
    let artist_values: Vec<Value> = artist_page
        .iter()
        .map(|a| idx.artist_value(*a, Some(&data)))
        .collect();

    let mut albums: Vec<&StoredItem> = idx
        .albums
        .iter()
        .copied()
        .filter(|a| {
            query.is_empty()
                || matches(&a.name)
                || a.artists.iter().any(|name| matches(name))
                || a.series_name.as_deref().map(|name| matches(name)).unwrap_or(false)
        })
        .collect();
    albums.sort_by_cached_key(|a| album_order_key(a));
    let album_page = page_slice(&albums, album_offset, album_count);
    let album_values: Vec<Value> = album_page
        .iter()
        .map(|a| {
            if id3 {
                idx.album_value(*a, Some(&data))
            } else {
                idx.legacy_album_value(*a, Some(&data))
            }
        })
        .collect();

    let mut songs: Vec<&StoredItem> = idx
        .songs
        .iter()
        .copied()
        .filter(|s| {
            query.is_empty()
                || matches(&s.name)
                || s.album_name.as_deref().map(|name| matches(name)).unwrap_or(false)
                || s.artists.iter().any(|name| matches(name))
                || s.series_name.as_deref().map(|name| matches(name)).unwrap_or(false)
        })
        .collect();
    songs.sort_by_cached_key(|s| song_order_key(s));
    let song_page = page_slice(&songs, song_offset, song_count);
    let song_values: Vec<Value> = song_page
        .iter()
        .map(|s| idx.song_value(*s, Some(&data)))
        .collect();

    let mut wrap = Map::new();
    if !artist_values.is_empty() {
        wrap.insert("artist".to_string(), Value::Array(artist_values));
    }
    if !album_values.is_empty() {
        wrap.insert("album".to_string(), Value::Array(album_values));
    }
    if !song_values.is_empty() {
        wrap.insert("song".to_string(), Value::Array(song_values));
    }
    let key = if id3 { "searchResult3" } else { "searchResult2" };
    Ok(json!({ key: Value::Object(wrap) }))
}

fn get_starred2(state: &AppState, auth: &AuthCtx, params: &[(String, String)]) -> Result<Value, Fail> {
    let ids = selected_library_ids(state, params)?;
    let items = load_items(state, &ids)?;
    let idx = MusicIndex::build(&items);
    let data = user_data(state, &auth.user_id)?;

    let artists: Vec<Value> = idx
        .artists
        .iter()
        .filter(|a| is_favorite(&data, &a.id))
        .map(|a| idx.artist_value(a, Some(&data)))
        .collect();
    let albums: Vec<Value> = idx
        .albums
        .iter()
        .filter(|a| is_favorite(&data, &a.id))
        .map(|a| idx.legacy_album_value(a, Some(&data)))
        .collect();
    let songs: Vec<Value> = idx
        .songs
        .iter()
        .filter(|s| is_favorite(&data, &s.id))
        .map(|s| idx.song_value(s, Some(&data)))
        .collect();

    let mut wrap = Map::new();
    if !artists.is_empty() {
        wrap.insert("artist".to_string(), Value::Array(artists));
    }
    if !albums.is_empty() {
        wrap.insert("album".to_string(), Value::Array(albums));
    }
    if !songs.is_empty() {
        wrap.insert("song".to_string(), Value::Array(songs));
    }
    Ok(json!({ "starred2": Value::Object(wrap) }))
}

enum StarKind {
    Any,
    Album,
    Artist,
}

fn star_or_unstar(
    state: &AppState,
    auth: &AuthCtx,
    params: &[(String, String)],
    star: bool,
) -> Result<Value, Fail> {
    let mut targets: Vec<(String, StarKind)> = Vec::new();
    for id in allp(params, "id") {
        targets.push((id.to_string(), StarKind::Any));
    }
    for id in allp(params, "albumId") {
        targets.push((id.to_string(), StarKind::Album));
    }
    for id in allp(params, "artistId") {
        targets.push((id.to_string(), StarKind::Artist));
    }
    if targets.is_empty() {
        return Err(Fail::missing());
    }

    // Validate everything first so a bad id never leaves a partially applied star/unstar.
    let mut resolved: Vec<String> = Vec::new();
    for (raw_id, kind) in &targets {
        let item = state
            .db
            .get_item(raw_id)
            .map_err(|_| Fail::internal())?
            .ok_or_else(Fail::not_found)?;
        let valid = match kind {
            StarKind::Any => matches!(item.item_type.as_str(), "Audio" | "MusicAlbum" | "MusicArtist"),
            StarKind::Album => item.item_type == "MusicAlbum",
            StarKind::Artist => item.item_type == "MusicArtist",
        };
        if !valid {
            return Err(Fail::not_found());
        }
        if !resolved.contains(&item.id) {
            resolved.push(item.id);
        }
    }
    for id in &resolved {
        state
            .db
            .set_favorite(&auth.user_id, id, star)
            .map_err(|_| Fail::internal())?;
    }
    Ok(json!({}))
}

fn scrobble(state: &AppState, auth: &AuthCtx, params: &[(String, String)]) -> Result<Value, Fail> {
    let ids = allp(params, "id");
    if ids.is_empty() {
        return Err(Fail::missing());
    }
    let submission = parse_bool_param(getp(params, "submission"), true)?;
    let time_ms = match getp(params, "time").map(str::trim) {
        Some(raw) if !raw.is_empty() => Some(raw.parse::<i64>().map_err(|_| Fail::invalid())?),
        _ => None,
    };
    let played_at = time_ms
        .map(|ms| ms.div_euclid(1000))
        .filter(|secs| *secs > 0)
        .unwrap_or_else(now_unix);

    let mut rows: Vec<(String, i64)> = Vec::with_capacity(ids.len());
    for id in &ids {
        let item = state
            .db
            .get_item(id)
            .map_err(|_| Fail::internal())?
            .filter(|i| i.item_type == "Audio")
            .ok_or_else(Fail::not_found)?;
        let position = runtime_of(&item).unwrap_or(0).max(0);
        rows.push((item.id.clone(), position));
    }
    // submission=false is a now-playing-only notification: no play count or timestamp change.
    if submission {
        record_scrobbles(state, &auth.user_id, &rows, played_at)?;
        // A submitted scrobble conventionally marks the end of a listen; start the post-watch
        // grace. The optional idle timeout still covers clients that never scrobble.
        for (id, _) in &rows { crate::lifecycle::stopped(state, Some(id)); }
    } else {
        for (id, _) in &rows { crate::lifecycle::started(state, id); }
    }
    Ok(json!({}))
}

fn record_scrobbles(
    state: &AppState,
    user_id: &str,
    rows: &[(String, i64)],
    played_at: i64,
) -> Result<(), Fail> {
    // A scrobble can repeat on the same song, so increment unconditionally rather than
    // using Db::set_played(true), which only increments when played was previously 0.
    let mut conn = state.db.conn.lock().map_err(|_| Fail::internal())?;
    let tx = conn.transaction().map_err(|_| Fail::internal())?;
    {
        let mut stmt = tx
            .prepare(
                "INSERT INTO user_item_data (user_id, item_id, is_favorite, play_count, playback_position_ticks, last_played_at, played) \
                 VALUES (?1, ?2, 0, 1, ?3, ?4, 1) \
                 ON CONFLICT(user_id, item_id) DO UPDATE SET \
                 play_count = user_item_data.play_count + 1, \
                 played = 1, \
                 last_played_at = excluded.last_played_at, \
                 playback_position_ticks = excluded.playback_position_ticks",
            )
            .map_err(|_| Fail::internal())?;
        for (item_id, position) in rows {
            stmt.execute(rusqlite::params![user_id, item_id, position, played_at])
                .map_err(|_| Fail::internal())?;
        }
    }
    tx.commit().map_err(|_| Fail::internal())?;
    Ok(())
}

fn get_user(state: &AppState, auth: &AuthCtx, params: &[(String, String)]) -> Result<Value, Fail> {
    let requested = getp(params, "username").map(str::trim).unwrap_or("");
    if !requested.is_empty() && !requested.eq_ignore_ascii_case(&auth.username) {
        return Err(Fail::new(50, "User is not authorized for the given operation"));
    }
    let folders: Vec<i64> = (0..music_libraries(state)?.len() as i64).collect();
    let mut user = Map::new();
    user.insert("username".to_string(), json!(auth.username));
    user.insert("scrobblingEnabled".to_string(), json!(true));
    user.insert("adminRole".to_string(), json!(auth.is_admin));
    user.insert("settingsRole".to_string(), json!(false));
    user.insert("downloadRole".to_string(), json!(true));
    user.insert("uploadRole".to_string(), json!(false));
    user.insert("playlistRole".to_string(), json!(false));
    user.insert("coverArtRole".to_string(), json!(false));
    user.insert("commentRole".to_string(), json!(false));
    user.insert("podcastRole".to_string(), json!(false));
    user.insert("streamRole".to_string(), json!(true));
    user.insert("jukeboxRole".to_string(), json!(false));
    user.insert("shareRole".to_string(), json!(false));
    user.insert("videoConversionRole".to_string(), json!(false));
    if !folders.is_empty() {
        user.insert("folder".to_string(), json!(folders));
    }
    Ok(json!({ "user": Value::Object(user) }))
}

// ---------------------------------------------------------------------------
// Lyrics (plain text sidecars only; never fetches remote lyrics)
// ---------------------------------------------------------------------------

fn get_lyrics(state: &AppState, params: &[(String, String)]) -> Result<Value, Fail> {
    let artist = getp(params, "artist").unwrap_or("").trim().to_lowercase();
    let title = getp(params, "title").unwrap_or("").trim().to_lowercase();
    if title.is_empty() {
        return Ok(json!({ "lyrics": { "value": "" } }));
    }
    let libs = music_libraries(state)?;
    for lib in &libs {
        let items = state
            .db
            .list_items_by_library(&lib.id)
            .map_err(|_| Fail::internal())?;
        for item in &items {
            if item.item_type != "Audio" || item.name.trim().to_lowercase() != title {
                continue;
            }
            let item_artist = item
                .artists
                .iter()
                .find(|a| !a.trim().is_empty())
                .cloned()
                .unwrap_or_else(|| item.series_name.clone().unwrap_or_default());
            if !artist.is_empty() {
                let matches_artist = item_artist.trim().to_lowercase() == artist
                    || item.series_name.as_deref().map(|s| s.trim().to_lowercase() == artist).unwrap_or(false)
                    || item.artists.iter().any(|a| a.trim().to_lowercase() == artist);
                if !matches_artist {
                    continue;
                }
            }
            if let Some(text) = read_lyrics_for(item) {
                let mut m = Map::new();
                if !item_artist.trim().is_empty() {
                    m.insert("artist".to_string(), json!(item_artist));
                }
                if !item.name.trim().is_empty() {
                    m.insert("title".to_string(), json!(item.name));
                }
                m.insert("value".to_string(), json!(text));
                return Ok(json!({ "lyrics": Value::Object(m) }));
            }
        }
    }
    Ok(json!({ "lyrics": { "value": "" } }))
}

fn path_extension(path: &str) -> Option<String> {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let (_, ext) = name.rsplit_once('.')?;
    if ext.is_empty() {
        return None;
    }
    Some(ext.to_ascii_lowercase())
}

fn read_small_text(path: &str) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > 1024 * 1024 {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn clean_lyrics(raw: &str, ext: &str) -> String {
    let raw = raw.trim_start_matches('\u{feff}');
    match ext {
        "lrc" => {
            let mut out: Vec<&str> = Vec::new();
            for line in raw.lines() {
                let mut rest = line.trim();
                while let Some(stripped) = rest.strip_prefix('[') {
                    if let Some(end) = stripped.find(']') {
                        rest = stripped[end + 1..].trim_start();
                    } else {
                        break;
                    }
                }
                let rest = rest.trim();
                if !rest.is_empty() {
                    out.push(rest);
                }
            }
            out.join("\n")
        }
        "srt" | "vtt" => {
            let mut out: Vec<&str> = Vec::new();
            for line in raw.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if trimmed.contains("-->") || trimmed.chars().all(|c| c.is_ascii_digit()) {
                    continue;
                }
                if matches!(trimmed.to_ascii_uppercase().as_str(), "WEBVTT" | "NOTE" | "STYLE" | "REGION") {
                    continue;
                }
                out.push(trimmed);
            }
            out.join("\n")
        }
        _ => raw.trim().to_string(),
    }
}

fn read_lyrics_for(item: &StoredItem) -> Option<String> {
    // Subtitle tracks attached to the audio media can reference a lyrics sidecar.
    if let Some(media) = &item.media {
        for sub in &media.subtitles {
            let path = sub.path.trim();
            if path.is_empty() {
                continue;
            }
            let fmt = sub.format.trim().trim_start_matches('.').to_ascii_lowercase();
            let ext = if matches!(fmt.as_str(), "lrc" | "srt" | "txt" | "vtt") {
                Some(fmt)
            } else {
                path_extension(path).filter(|e| matches!(e.as_str(), "lrc" | "srt" | "txt" | "vtt"))
            };
            let Some(ext) = ext else { continue; };
            if let Some(raw) = read_small_text(path) {
                let text = clean_lyrics(&raw, &ext);
                if !text.trim().is_empty() {
                    return Some(text);
                }
            }
        }
    }

    // Sibling sidecar files named after the local audio file.
    let audio_path = item
        .media
        .as_ref()
        .map(|m| m.path.trim())
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .or_else(|| item.path.as_deref().map(str::trim).filter(|p| !p.is_empty()).map(str::to_string))?;
    let audio = std::path::Path::new(&audio_path);
    let parent = audio.parent()?;
    let stem = audio.file_stem()?.to_str()?;
    if stem.is_empty() {
        return None;
    }
    for ext in ["lrc", "srt", "txt"] {
        let candidate = parent.join(format!("{}.{}", stem, ext));
        let Some(candidate) = candidate.to_str() else { continue; };
        if let Some(raw) = read_small_text(candidate) {
            let text = clean_lyrics(&raw, ext);
            if !text.trim().is_empty() {
                return Some(text);
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Binary endpoints: stream, download, getCoverArt
// ---------------------------------------------------------------------------

async fn handle_binary(
    state: &AppState,
    endpoint: &str,
    params: &[(String, String)],
    method: &Method,
    headers: &HeaderMap,
) -> Result<Response, Fail> {
    // Binary endpoints do not use the JSON/XML envelope on success, but require the same
    // Subsonic credentials and use XML error documents on failure.
    let _auth = authenticate(state, params)?;
    match endpoint {
        "stream" | "download" => {
            let id = nonempty(params, "id").ok_or_else(Fail::missing)?;
            let item = state
                .db
                .get_item(id)
                .map_err(|_| Fail::internal())?
                .filter(|i| i.item_type == "Audio")
                .ok_or_else(Fail::not_found)?;
            // Transcoding parameters (maxBitRate, format, timeOffset, estimateContentLength)
            // are intentionally ignored: the original file is always served byte-for-byte.
            // Time-offset seeking still works client-side via HTTP Range if the file allows it.
            let attachment = endpoint == "download";
            crate::media::serve_direct(state, &item.id, method, headers, attachment)
                .await
                .map_err(|e| Fail::from_app(&e))
        }
        "getcoverart" => {
            let id = nonempty(params, "id").ok_or_else(Fail::missing)?;
            serve_cover_art(state, id, headers, method).await
        }
        _ => Err(Fail::not_found()),
    }
}

async fn serve_cover_art(
    state: &AppState,
    id: &str,
    headers: &HeaderMap,
    method: &Method,
) -> Result<Response, Fail> {
    let art_missing = || Fail::new(70, "Artwork not found");
    let item = state
        .db
        .get_item(id)
        .map_err(|_| Fail::internal())?
        .ok_or_else(art_missing)?;
    // size and square are accepted for compatibility but ignored: the stored image is returned as-is.
    let target_id: String = if has_primary(&item) {
        item.id.clone()
    } else {
        // Be lenient when a client sends a song/album/artist item id instead of the
        // coverArt id we handed out earlier, resolving it to the same primary image.
        let items = state
            .db
            .list_items_by_library(&item.library_id)
            .map_err(|_| Fail::internal())?;
        let idx = MusicIndex::build(&items);
        let resolved = match item.item_type.as_str() {
            "Audio" => idx
                .songs
                .iter()
                .copied()
                .find(|s| s.id == item.id)
                .and_then(|song| {
                    let album = audio_album_id(song).and_then(|aid| idx.album_by_id.get(aid).copied());
                    idx.cover_for_song(song, album)
                }),
            "MusicAlbum" => idx
                .albums
                .iter()
                .copied()
                .find(|a| a.id == item.id)
                .and_then(|album| idx.cover_for_album(album)),
            "MusicArtist" => idx
                .artists
                .iter()
                .copied()
                .find(|a| a.id == item.id)
                .and_then(|artist| idx.artist_cover(artist)),
            _ => None,
        };
        resolved.ok_or_else(art_missing)?
    };

    match crate::media::serve_image(state, &target_id, "Primary", 0, headers, method).await {
        Ok(resp) => Ok(resp),
        Err(AppError::NotFound(_)) => Err(art_missing()),
        Err(e) => Err(Fail::from_app(&e)),
    }
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ImageRef, MediaFile, SubtitleTrack};

    #[test]
    fn md5_matches_rfc_vectors_and_subsonic_example() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex(b"a"), "0cc175b9c0f1b6a831c399e269772661");
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(md5_hex(b"message digest"), "f96b697d7cb7938d525a2f31aaf161d0");
        // Classic Subsonic example: password "sesame", salt "c19b2d".
        assert_eq!(md5_hex(b"sesamec19b2d"), "26719a1196d2a940705a59634eb18eab");
    }

    #[test]
    fn hex_decoding_is_strict() {
        assert_eq!(decode_hex("616263"), Some(b"abc".to_vec()));
        assert_eq!(decode_hex("4A"), Some(vec![0x4a]));
        assert_eq!(decode_hex("abc"), None);
        assert_eq!(decode_hex("zz"), None);
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"ab"));
    }

    #[test]
    fn xml_escape_covers_markup_characters() {
        assert_eq!(
            xml_escape("a&b<c>\"d\"'e'"),
            "a&amp;b&lt;c&gt;&quot;d&quot;&apos;e&apos;"
        );
        assert_eq!(xml_escape("ok\t\n"), "ok\t\n");
    }

    #[test]
    fn xml_ok_envelope_and_lyrics_chardata() {
        let payload = json!({
            "lyrics": { "artist": "A & B", "title": "T<1>", "value": "x < y & z" }
        });
        let xml = render_xml_ok(&payload);
        assert!(xml.starts_with("<subsonic-response xmlns=\"http://subsonic.org/restapi\" status=\"ok\" version=\"1.16.1\" type=\"lumen\" serverVersion=\""));
        assert!(xml.contains("openSubsonic=\"true\">"));
        assert!(xml.contains("<lyrics artist=\"A &amp; B\" title=\"T&lt;1&gt;\">x &lt; y &amp; z</lyrics>"));
        assert!(xml.ends_with("</subsonic-response>"));
    }

    #[test]
    fn xml_repeats_arrays_and_open_subsonic_extensions() {
        let payload = json!({
            "openSubsonicExtensions": [{ "name": "formPost", "versions": [1] }],
            "searchResult3": {
                "artist": [{ "id": "ar1", "name": "Artist", "albumCount": 1 }],
                "song": [{ "id": "s1", "title": "Song", "isDir": false, "coverArt": "al1" }]
            },
            "starred2": {}
        });
        let xml = render_xml_ok(&payload);
        assert!(xml.contains("<openSubsonicExtensions name=\"formPost\"><versions>1</versions></openSubsonicExtensions>"));
        // serde_json maps are ordered by key, so attributes are emitted alphabetically.
        assert!(xml.contains("<searchResult3><artist albumCount=\"1\" id=\"ar1\" name=\"Artist\"></artist><song coverArt=\"al1\" id=\"s1\" isDir=\"false\" title=\"Song\"></song></searchResult3>"));
        assert!(xml.contains("<starred2></starred2>"));
    }

    #[test]
    fn json_base_envelope_fields() {
        let base = base_json("ok");
        assert_eq!(base.get("status").and_then(Value::as_str), Some("ok"));
        assert_eq!(base.get("version").and_then(Value::as_str), Some("1.16.1"));
        assert_eq!(base.get("type").and_then(Value::as_str), Some("lumen"));
        assert_eq!(base.get("serverVersion").and_then(Value::as_str), Some(env!("CARGO_PKG_VERSION")));
        assert_eq!(base.get("openSubsonic").and_then(Value::as_bool), Some(true));
        let body = json!({ "subsonic-response": Value::Object(base) });
        assert!(body["subsonic-response"]["openSubsonic"].as_bool().unwrap());
    }

    #[test]
    fn iso8601_is_compact_utc() {
        assert_eq!(iso8601(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso8601(1_700_000_000), "2023-11-14T22:13:20Z");
        assert_eq!(iso8601(-5), "1970-01-01T00:00:00Z");
    }

    #[test]
    fn lyrics_cleanup_removes_timing_lines() {
        let lrc = "[ar:Artist]\n[00:01.20] First line\n[00:03.50][00:04.00] Second line\n";
        assert_eq!(clean_lyrics(lrc, "lrc"), "First line\nSecond line");
        let srt = "\u{feff}1\n00:00:01,000 --> 00:00:02,000\nHello\n\n2\n00:00:02,000 --> 00:00:03,000\nWorld\n";
        assert_eq!(clean_lyrics(srt, "srt"), "Hello\nWorld");
        assert_eq!(clean_lyrics("  plain text  \n", "txt"), "plain text");
    }

    fn audio(id: &str, name: &str, index: i64) -> StoredItem {
        StoredItem {
            id: id.to_string(),
            library_id: "lib".to_string(),
            parent_id: Some("al1".to_string()),
            item_type: "Audio".to_string(),
            name: name.to_string(),
            album_id: Some("al1".to_string()),
            album_name: Some("Album One".to_string()),
            artists: vec!["Artist One".to_string()],
            series_name: Some("Artist One".to_string()),
            index_number: Some(index),
            parent_index_number: Some(1),
            production_year: Some(2020),
            genres: vec!["Rock".to_string()],
            runtime_ticks: Some(125 * TICKS_PER_SECOND),
            size_bytes: 4_000_000,
            media: Some(MediaFile {
                path: String::new(),
                size_bytes: 4_000_000,
                container: "mp3".to_string(),
                duration_ticks: 125 * TICKS_PER_SECOND,
                bitrate: Some(320_000),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn music_fixture() -> Vec<StoredItem> {
        let mut artist = StoredItem {
            id: "ar1".to_string(),
            library_id: "lib".to_string(),
            item_type: "MusicArtist".to_string(),
            name: "Artist One".to_string(),
            sort_name: "artist one".to_string(),
            is_folder: true,
            ..Default::default()
        };
        artist.images.push(ImageRef {
            image_type: "Primary".to_string(),
            index: 0,
            path: "artist.jpg".to_string(),
            tag: "t1".to_string(),
            remote_url: None,
        });
        let album = StoredItem {
            id: "al1".to_string(),
            library_id: "lib".to_string(),
            parent_id: Some("ar1".to_string()),
            item_type: "MusicAlbum".to_string(),
            name: "Album One".to_string(),
            album_id: Some("al1".to_string()),
            album_name: Some("Album One".to_string()),
            artists: vec!["Artist One".to_string()],
            series_name: Some("Artist One".to_string()),
            production_year: Some(2020),
            genres: vec!["Rock".to_string()],
            is_folder: true,
            date_created: 1_700_000_000,
            ..Default::default()
        };
        vec![
            artist,
            album,
            audio("s1", "First Song", 1),
            audio("s2", "Second Song", 2),
            StoredItem {
                id: "movie1".to_string(),
                library_id: "lib".to_string(),
                item_type: "Movie".to_string(),
                name: "Not Music".to_string(),
                ..Default::default()
            },
        ]
    }

    #[test]
    fn mapping_builds_album_artist_song_shapes() {
        let items = music_fixture();
        let idx = MusicIndex::build(&items);
        assert_eq!(idx.artists.len(), 1);
        assert_eq!(idx.albums.len(), 1);
        assert_eq!(idx.songs.len(), 2);
        assert_eq!(idx.tracks_for("al1").len(), 2);
        assert_eq!(idx.tracks_for("al1")[0].id, "s1");
        assert_eq!(idx.albums_for("ar1").len(), 1);

        let album = idx.album_value(idx.albums[0], None);
        assert_eq!(album["id"], "al1");
        assert_eq!(album["name"], "Album One");
        assert_eq!(album["artist"], "Artist One");
        assert_eq!(album["artistId"], "ar1");
        assert_eq!(album["coverArt"], "ar1");
        assert_eq!(album["songCount"], 2);
        assert_eq!(album["duration"], 250);
        assert_eq!(album["year"], 2020);
        assert_eq!(album["genre"], "Rock");
        assert_eq!(album["created"], "2023-11-14T22:13:20Z");
        assert!(album.get("starred").is_none());

        let artist = idx.artist_value(idx.artists[0], None);
        assert_eq!(artist["id"], "ar1");
        assert_eq!(artist["coverArt"], "ar1");
        assert_eq!(artist["albumCount"], 1);

        let song = idx.song_value(idx.songs[1], None);
        assert_eq!(song["id"], "s2");
        assert_eq!(song["isDir"], false);
        assert_eq!(song["title"], "Second Song");
        assert_eq!(song["album"], "Album One");
        assert_eq!(song["albumId"], "al1");
        assert_eq!(song["artist"], "Artist One");
        assert_eq!(song["artistId"], "ar1");
        assert_eq!(song["track"], 2);
        assert_eq!(song["discNumber"], 1);
        assert_eq!(song["duration"], 125);
        assert_eq!(song["bitRate"], 320);
        assert_eq!(song["size"], 4_000_000);
        assert_eq!(song["suffix"], "mp3");
        assert_eq!(song["contentType"], "audio/mpeg");
        // Song borrows the artist's primary image when neither song nor album owns one.
        assert_eq!(song["coverArt"], "ar1");
    }

    #[test]
    fn song_own_primary_image_wins_and_favorite_marker_is_present() {
        let mut items = music_fixture();
        let mut song = items.remove(2);
        song.images.push(ImageRef {
            image_type: "Primary".to_string(),
            index: 0,
            path: "song.jpg".to_string(),
            tag: "t2".to_string(),
            remote_url: None,
        });
        items.push(song);
        let idx = MusicIndex::build(&items);
        let data = UserItemData {
            is_favorite: true,
            play_count: 7,
            ..Default::default()
        };
        let value = song_to_child(
            idx.songs.iter().copied().find(|s| s.id == "s1").unwrap(),
            idx.albums.first().copied(),
            idx.artists.first().copied(),
            Some("s1"),
            Some(&data),
        );
        assert_eq!(value["coverArt"], "s1");
        assert_eq!(value["playCount"], 7);
        assert_eq!(value["starred"], "1970-01-01T00:00:00Z");
    }

    #[test]
    fn letter_index_groups_non_latin_names_under_hash() {
        let mut items = music_fixture();
        let mut chinese = StoredItem {
            id: "ar2".to_string(),
            library_id: "lib".to_string(),
            item_type: "MusicArtist".to_string(),
            name: "王菲".to_string(),
            sort_name: "王菲".to_string(),
            is_folder: true,
            ..Default::default()
        };
        chinese.sort_name = "王菲".to_string();
        items.push(chinese);
        let idx = MusicIndex::build(&items);
        let letters: Vec<String> = idx.artists.iter().map(|a| index_letter(a)).collect();
        assert_eq!(letters, vec!["A".to_string(), "#".to_string()]);
        let song = idx.song_value(idx.songs[0], None);
        assert_eq!(song["id"], "s1");
    }

    #[test]
    fn page_slice_clamps_offsets_and_sizes() {
        let values = ["a", "b", "c"];
        assert_eq!(page_slice(&values, 0, 10), &["a", "b", "c"]);
        assert_eq!(page_slice(&values, 1, 1), &["b"]);
        assert_eq!(page_slice(&values, 5, 1), &[] as &[&str]);
        assert_eq!(page_slice(&values, -3, 2), &["a", "b"]);
        assert_eq!(page_slice(&values, 0, 0), &[] as &[&str]);
    }

    #[test]
    fn lyric_sidecar_reading_supports_srt_subtitle_reference() {
        let dir = std::env::temp_dir().join(format!("lumen-subsonic-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let lrc_path = dir.join("song.lrc");
        std::fs::write(&lrc_path, "[00:01.00] La la\n[00:02.00] La\n").unwrap();
        let mut item = audio("s1", "Song", 1);
        item.path = None;
        item.media.as_mut().unwrap().subtitles.push(SubtitleTrack {
            index: 0,
            path: lrc_path.to_string_lossy().into_owned(),
            format: "lrc".to_string(),
            ..Default::default()
        });
        assert_eq!(read_lyrics_for(&item).as_deref(), Some("La la\nLa"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
