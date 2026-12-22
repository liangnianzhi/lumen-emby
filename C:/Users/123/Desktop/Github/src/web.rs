//! Embedded, dependency-free web console. Assets are compiled into the binary.
use crate::error::AppError;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};

const INDEX: &str = include_str!("../web/index.html");
const CSS: &str = include_str!("../web/app.css");
const JS: &str = include_str!("../web/app.js");
const ADMIN_JS: &str = include_str!("../web/admin-v03.js");
const ADMIN_JS_V04: &str = include_str!("../web/admin-v04.js");
const ADMIN_JS_V05: &str = include_str!("../web/admin-v05.js");
const MANIFEST: &str = include_str!("../web/manifest.json");
const FAVICON: &str = r##"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 64 64'><defs><radialGradient id='g' cx='38%' cy='34%' r='75%'><stop offset='0' stop-color='#fff3c4'/><stop offset='.48' stop-color='#ffb443'/><stop offset='1' stop-color='#e8572a'/></radialGradient></defs><rect width='64' height='64' rx='17' fill='#12100f'/><circle cx='32' cy='32' r='19' fill='url(#g)'/><circle cx='32' cy='32' r='25' fill='none' stroke='#ffcf80' stroke-opacity='.35' stroke-width='2'/></svg>"##;

fn text(body: &'static str, content_type: &'static str) -> Response {
    ([(header::CONTENT_TYPE, content_type), (header::CACHE_CONTROL, "no-cache")], body).into_response()
}

pub async fn index() -> Response { text(INDEX, "text/html; charset=utf-8") }
pub async fn css() -> Response { text(CSS, "text/css; charset=utf-8") }
pub async fn js() -> Response { text(JS, "text/javascript; charset=utf-8") }
pub async fn admin_js() -> Response { text(ADMIN_JS, "text/javascript; charset=utf-8") }
pub async fn admin_v04_js() -> Response { text(ADMIN_JS_V04, "text/javascript; charset=utf-8") }
pub async fn admin_v05_js() -> Response { text(ADMIN_JS_V05, "text/javascript; charset=utf-8") }
pub async fn manifest() -> Response { text(MANIFEST, "application/manifest+json; charset=utf-8") }
pub async fn favicon() -> Response {
    ([(header::CONTENT_TYPE, "image/svg+xml"), (header::CACHE_CONTROL, "public, max-age=86400")], FAVICON).into_response()
}
pub async fn not_found() -> Response { AppError::NotFound("Route not found".into()).into_response() }

#[allow(dead_code)]
fn _status_ok(s: StatusCode) -> StatusCode { s }
