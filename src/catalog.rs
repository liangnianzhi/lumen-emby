//! Official TMDB v3 catalog charts with a local, bounded cache for link automation and the Chinese UI.
//!
//! All outgoing requests use the official API base (`tmdb_api_base`, default https://api.themoviedb.org/3)
//! and are serialized page by page. Configuration is read from the `settings` table:
//! `tmdb_api_key` (required), `tmdb_language` (default zh-CN), `tmdb_region` (default CN),
//! `tmdb_api_base` and `tmdb_image_base` (default https://image.tmdb.org/t/p/).

use crate::automation::api_client;
use crate::db::Db;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::timeutil::now_unix;
use rusqlite::{params, Row};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;

const ENTRY_COLS: &str = "key, tmdb_id, media_type, title, original_title, overview, year, rating, poster_url, backdrop_url, popularity, release_date, fetched_at";
const CACHE_TTL_SECS: i64 = 180 * 86_400;
const DEFAULT_API_BASE: &str = "https://api.themoviedb.org/3";
const DEFAULT_IMAGE_BASE: &str = "https://image.tmdb.org/t/p/";
const POSTER_SIZE: &str = "w500";
const BACKDROP_SIZE: &str = "w780";

/// One cached TMDB catalog entry. Serialized field names are PascalCase because the web UI reads them directly.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct TmdbEntry {
    pub key: String,
    pub tmdb_id: i64,
    pub media_type: String,
    pub title: String,
    pub original_title: Option<String>,
    pub overview: Option<String>,
    pub year: Option<i64>,
    pub rating: Option<f64>,
    pub poster_url: Option<String>,
    pub backdrop_url: Option<String>,
    pub popularity: Option<f64>,
    pub release_date: Option<String>,
    pub fetched_at: i64,
}

fn db_err(e: impl std::fmt::Display) -> AppError {
    AppError::Internal(format!("catalog database: {e}"))
}

fn entry_from_row(row: &Row<'_>) -> rusqlite::Result<TmdbEntry> {
    Ok(TmdbEntry {
        key: row.get(0)?,
        tmdb_id: row.get(1)?,
        media_type: row.get(2)?,
        title: row.get(3)?,
        original_title: row.get(4)?,
        overview: row.get(5)?,
        year: row.get(6)?,
        rating: row.get(7)?,
        poster_url: row.get(8)?,
        backdrop_url: row.get(9)?,
        popularity: row.get(10)?,
        release_date: row.get(11)?,
        fetched_at: row.get(12)?,
    })
}

/// Creates the catalog cache table and its lookup indexes. Safe to call repeatedly; touches no other table.
pub fn init_schema(db: &Db) -> AppResult<()> {
    let conn = db.conn.lock().map_err(|_| db_err("lock poisoned"))?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS catalog_entries (
            key TEXT PRIMARY KEY,
            tmdb_id INTEGER NOT NULL,
            media_type TEXT NOT NULL,
            title TEXT NOT NULL,
            original_title TEXT,
            overview TEXT,
            year INTEGER,
            rating REAL,
            poster_url TEXT,
            backdrop_url TEXT,
            popularity REAL,
            release_date TEXT,
            list_key TEXT NOT NULL,
            fetched_at INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_catalog_entries_media_type ON catalog_entries(media_type);
         CREATE INDEX IF NOT EXISTS idx_catalog_entries_popularity ON catalog_entries(popularity);",
    )
    .map_err(db_err)?;
    Ok(())
}

/// Upserts a fetched chart page in one transaction, stamps every row with the current time,
/// then prunes cache rows older than 180 days. Returns the number of input entries written.
pub fn save_entries(db: &Db, list_key: &str, entries: &[TmdbEntry]) -> AppResult<usize> {
    let now = now_unix();
    let mut conn = db.conn.lock().map_err(|_| db_err("lock poisoned"))?;
    let tx = conn.transaction().map_err(db_err)?;
    {
        let mut stmt = tx
            .prepare(
                "INSERT INTO catalog_entries (
                    key, tmdb_id, media_type, title, original_title, overview, year, rating,
                    poster_url, backdrop_url, popularity, release_date, list_key, fetched_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
                 ON CONFLICT(key) DO UPDATE SET
                    tmdb_id = excluded.tmdb_id,
                    media_type = excluded.media_type,
                    title = excluded.title,
                    original_title = excluded.original_title,
                    overview = excluded.overview,
                    year = excluded.year,
                    rating = excluded.rating,
                    poster_url = excluded.poster_url,
                    backdrop_url = excluded.backdrop_url,
                    popularity = excluded.popularity,
                    release_date = excluded.release_date,
                    list_key = excluded.list_key,
                    fetched_at = excluded.fetched_at",
            )
            .map_err(db_err)?;
        for e in entries {
            stmt.execute(params![
                e.key,
                e.tmdb_id,
                e.media_type,
                e.title,
                e.original_title,
                e.overview,
                e.year,
                e.rating,
                e.poster_url,
                e.backdrop_url,
                e.popularity,
                e.release_date,
                list_key,
                now,
            ])
            .map_err(db_err)?;
        }
    }
    tx.execute("DELETE FROM catalog_entries WHERE fetched_at < ?1", params![now - CACHE_TTL_SECS])
        .map_err(db_err)?;
    tx.commit().map_err(db_err)?;
    Ok(entries.len())
}

/// Returns cached entries ordered by popularity (highest first); `limit` is clamped to 1..=500.
pub fn list_entries(db: &Db, limit: i64) -> AppResult<Vec<TmdbEntry>> {
    let limit = limit.clamp(1, 500);
    let conn = db.conn.lock().map_err(|_| db_err("lock poisoned"))?;
    let sql = format!("SELECT {ENTRY_COLS} FROM catalog_entries ORDER BY popularity DESC LIMIT ?1");
    let mut stmt = conn.prepare(&sql).map_err(db_err)?;
    let rows = stmt
        .query_map(params![limit], entry_from_row)
        .map_err(db_err)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(db_err)?;
    Ok(rows)
}

/// Removes every cached catalog entry and returns how many rows were deleted.
pub fn clear_entries(db: &Db) -> AppResult<usize> {
    let conn = db.conn.lock().map_err(|_| db_err("lock poisoned"))?;
    conn.execute("DELETE FROM catalog_entries", []).map_err(db_err)
}

/// Lowercases and keeps only Unicode alphanumerics: whitespace, punctuation and symbols are dropped.
fn normalize_title(title: &str) -> String {
    title
        .chars()
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// 0 = exact year, 1 = within one year, 2 = at least one side lacks a year, None = incompatible years.
fn year_rank(entry_year: Option<i64>, wanted_year: Option<i64>) -> Option<u8> {
    match (wanted_year, entry_year) {
        (Some(wanted), Some(found)) => {
            let diff = wanted.abs_diff(found);
            (diff <= 1).then_some(diff as u8)
        }
        _ => Some(2),
    }
}

fn popularity_of(entry: &TmdbEntry) -> f64 {
    entry.popularity.filter(|p| p.is_finite()).unwrap_or(f64::NEG_INFINITY)
}

/// Fuzzy-free lookup: normalized title must match exactly. Both-known years must differ by at most one;
/// a known year is preferred over a year-less entry, then higher popularity wins.
pub fn find_match(db: &Db, title: &str, year: Option<i64>) -> AppResult<Option<TmdbEntry>> {
    let wanted = normalize_title(title);
    if wanted.is_empty() {
        return Ok(None);
    }
    let conn = db.conn.lock().map_err(|_| db_err("lock poisoned"))?;
    let sql = format!("SELECT {ENTRY_COLS} FROM catalog_entries ORDER BY popularity DESC, key ASC LIMIT 2000");
    let mut stmt = conn.prepare(&sql).map_err(db_err)?;
    let rows = stmt
        .query_map([], entry_from_row)
        .map_err(db_err)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(db_err)?;
    let mut best: Option<(&TmdbEntry, u8)> = None;
    for entry in &rows {
        if normalize_title(&entry.title) != wanted {
            continue;
        }
        let Some(rank) = year_rank(entry.year, year) else { continue; };
        let better = match best {
            None => true,
            Some((current, current_rank)) => {
                rank < current_rank
                    || (rank == current_rank && popularity_of(entry) > popularity_of(current))
            }
        };
        if better {
            best = Some((entry, rank));
        }
    }
    Ok(best.map(|(entry, _)| entry.clone()))
}

// ---------- TMDB client ----------

fn setting(db: &Db, key: &str, default: &str) -> Result<String, String> {
    match db.get_setting(key) {
        Ok(Some(value)) if !value.trim().is_empty() => Ok(value.trim().to_string()),
        Ok(_) => Ok(default.to_string()),
        Err(e) => Err(format!("读取 TMDB 设置失败：{e}")),
    }
}

/// Replaces every http(s) URL (and anything to the end of an unbounded URL) with a placeholder.
fn scrub_urls(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    loop {
        let next = match (rest.find("http://"), rest.find("https://")) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) | (None, Some(a)) => Some(a),
            (None, None) => None,
        };
        let Some(idx) = next else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..idx]);
        out.push_str("[链接已隐藏]");
        let tail = &rest[idx..];
        let end = tail
            .char_indices()
            .skip(1)
            .find(|(_, c)| {
                c.is_whitespace()
                    || matches!(c, ')' | ']' | '}' | '"' | '\'' | '>' | ',' | ';' | '，' | '。' | '；')
            })
            .map(|(i, _)| i);
        rest = match end {
            Some(i) => &tail[i..],
            None => "",
        };
    }
    out
}

/// Redacts the API key in both raw and query-encoded form, erases http(s) URLs, and bounds the text.
fn sanitize_message(message: &str, api_key: &str) -> String {
    let mut out = message.to_string();
    if !api_key.is_empty() {
        if let Ok(mut probe) = url::Url::parse("https://redaction.invalid/") {
            probe.query_pairs_mut().append_pair("k", api_key);
            if let Some(encoded) = probe.query().and_then(|q| q.strip_prefix("k=")) {
                out = out.replace(encoded, "***");
            }
        }
        out = out.replace(api_key, "***");
    }
    let scrubbed = scrub_urls(&out);
    if scrubbed.chars().count() > 300 {
        let mut capped: String = scrubbed.chars().take(300).collect();
        capped.push('…');
        capped
    } else {
        scrubbed
    }
}

fn optional_text(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn finite_number(value: Option<&Value>) -> Option<f64> {
    value.and_then(Value::as_f64).filter(|n| n.is_finite())
}

fn parse_year(date: &str) -> Option<i64> {
    let head: String = date.trim().chars().take(4).collect();
    if head.len() != 4 || !head.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    head.parse::<i64>().ok()
}

fn image_url(image_base: &str, size: &str, path: &str) -> Option<String> {
    let base = image_base.trim().trim_end_matches('/');
    let path = path.trim().trim_matches('/');
    if base.is_empty() || path.is_empty() {
        return None;
    }
    Some(format!("{base}/{size}/{path}"))
}

/// Maps the official results array into cache entries, skipping rows without a numeric id or title.
fn parse_results(results: &[Value], media_type: &str, image_base: &str, fetched_at: i64) -> Vec<TmdbEntry> {
    let is_tv = media_type == "tv";
    let mut entries = Vec::new();
    for item in results {
        if item.get("adult").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let Some(tmdb_id) = item.get("id").and_then(Value::as_i64) else { continue; };
        let title = item
            .get(if is_tv { "name" } else { "title" })
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        if title.is_empty() {
            continue;
        }
        let original_title = optional_text(item.get(if is_tv { "original_name" } else { "original_title" }));
        let overview = optional_text(item.get("overview"));
        let release_date = optional_text(item.get(if is_tv { "first_air_date" } else { "release_date" }));
        let year = release_date.as_deref().and_then(parse_year);
        let rating = finite_number(item.get("vote_average"));
        let popularity = finite_number(item.get("popularity"));
        let poster_url = optional_text(item.get("poster_path")).and_then(|p| image_url(image_base, POSTER_SIZE, &p));
        let backdrop_url = optional_text(item.get("backdrop_path")).and_then(|p| image_url(image_base, BACKDROP_SIZE, &p));
        entries.push(TmdbEntry {
            key: format!("tmdb:{media_type}:{tmdb_id}"),
            tmdb_id,
            media_type: media_type.to_string(),
            title: title.to_string(),
            original_title,
            overview,
            year,
            rating,
            poster_url,
            backdrop_url,
            popularity,
            release_date,
            fetched_at,
        });
    }
    entries
}

fn config_str(config: &Value, key: &str, default: &str) -> Result<String, String> {
    match config.get(key) {
        None | Some(Value::Null) => Ok(default.to_string()),
        Some(Value::String(s)) => {
            let value = s.trim().to_ascii_lowercase();
            if value.is_empty() { Ok(default.to_string()) } else { Ok(value) }
        }
        _ => Err(format!("{key} 必须是字符串")),
    }
}

fn config_pages(value: Option<&Value>) -> i64 {
    let raw = match value {
        Some(Value::Number(n)) => n
            .as_i64()
            .or_else(|| n.as_f64().filter(|f| f.is_finite()).map(|f| f.trunc() as i64)),
        Some(Value::String(s)) => s.trim().parse::<i64>().ok(),
        _ => None,
    };
    raw.unwrap_or(1).clamp(1, 3)
}

fn validate_chart(media_type: &str, chart: &str) -> Result<(), String> {
    let allowed = match media_type {
        "movie" => matches!(chart, "popular" | "top_rated" | "now_playing" | "upcoming" | "trending_day" | "trending_week"),
        "tv" => matches!(chart, "popular" | "top_rated" | "on_the_air" | "airing_today" | "trending_day" | "trending_week"),
        _ => false,
    };
    if allowed {
        return Ok(());
    }
    Err(match chart {
        "now_playing" | "upcoming" => "now_playing 和 upcoming 榜单仅支持 movie".to_string(),
        "on_the_air" | "airing_today" => "on_the_air 和 airing_today 榜单仅支持 tv".to_string(),
        _ => format!("不支持的 TMDB 榜单：{chart}"),
    })
}

/// Builds an official v3 endpoint URL with an encoded query. `region` is sent only for the four
/// movie charts whose official documentation accepts it.
fn build_url(
    api_base: &str,
    media_type: &str,
    chart: &str,
    api_key: &str,
    language: &str,
    region: &str,
    page: i64,
) -> Result<String, String> {
    let base = api_base.trim().trim_end_matches('/');
    let endpoint = match chart {
        "trending_day" => format!("{base}/trending/{media_type}/day"),
        "trending_week" => format!("{base}/trending/{media_type}/week"),
        other => format!("{base}/{media_type}/{other}"),
    };
    let mut url = url::Url::parse(&endpoint).map_err(|_| "TMDB API 地址格式无效，请检查 tmdb_api_base 设置".to_string())?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err("TMDB API 地址格式无效，请检查 tmdb_api_base 设置".to_string());
    }
    {
        let mut query = url.query_pairs_mut();
        query.append_pair("api_key", api_key);
        query.append_pair("language", language);
        if media_type == "movie" && matches!(chart, "popular" | "top_rated" | "now_playing" | "upcoming") {
            query.append_pair("region", region);
        }
        query.append_pair("page", &page.to_string());
    }
    Ok(url.to_string())
}

async fn fetch_page(
    client: &reqwest::Client,
    url: &str,
    api_key: &str,
    media_type: &str,
    image_base: &str,
) -> Result<Vec<TmdbEntry>, String> {
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("请求失败：{}", sanitize_message(&e.to_string(), api_key)))?;
    let status = response.status();
    if !status.is_success() {
        let hint = match status.as_u16() {
            401 => "，请检查 TMDB API Key 是否有效",
            403 => "，TMDB 拒绝了当前 API Key",
            404 => "，TMDB 接口不存在或榜单不受支持",
            429 => "，请求过于频繁，请稍后再试",
            _ => "",
        };
        return Err(format!("请求失败（HTTP {}）{hint}", status.as_u16()));
    }
    let body = response
        .text()
        .await
        .map_err(|e| format!("响应读取失败：{}", sanitize_message(&e.to_string(), api_key)))?;
    let value: Value = serde_json::from_str(&body).map_err(|_| "响应解析失败：TMDB 未返回有效 JSON".to_string())?;
    let results = value
        .get("results")
        .and_then(Value::as_array)
        .ok_or_else(|| "响应解析失败：TMDB 返回中缺少 results 列表".to_string())?;
    Ok(parse_results(results, media_type, image_base, now_unix()))
}

/// Fetches an official TMDB chart, at most three pages serially. Every successful page is persisted
/// immediately under `tmdb:{media_type}:{chart}`. If a later page fails, pages already saved are returned;
/// if the first page fails, a sanitized Chinese error is returned. Error strings never contain the API key or a URL.
pub async fn fetch_chart(state: &Arc<AppState>, config: &Value) -> Result<Vec<TmdbEntry>, String> {
    let api_key = match state.db.get_setting("tmdb_api_key") {
        Ok(Some(value)) => value.trim().to_string(),
        Ok(None) => String::new(),
        Err(e) => return Err(format!("读取 TMDB 设置失败：{e}")),
    };
    if api_key.is_empty() {
        return Err("尚未配置 TMDB API Key，请先在媒体中心的目录设置中填写".to_string());
    }
    let language = setting(&state.db, "tmdb_language", "zh-CN")?;
    let region = setting(&state.db, "tmdb_region", "CN")?;
    let api_base = setting(&state.db, "tmdb_api_base", DEFAULT_API_BASE)?;
    let image_base = setting(&state.db, "tmdb_image_base", DEFAULT_IMAGE_BASE)?;

    let media_type = config_str(config, "media_type", "movie")?;
    if media_type != "movie" && media_type != "tv" {
        return Err("TMDB 媒体类型只支持 movie 或 tv".to_string());
    }
    let chart = config_str(config, "chart", "popular")?;
    validate_chart(&media_type, &chart)?;
    let pages = config_pages(config.get("pages"));
    let list_key = format!("tmdb:{media_type}:{chart}");

    let client = api_client(20).map_err(|e| {
        format!("初始化 TMDB HTTP 客户端失败：{}", sanitize_message(&e.to_string(), &api_key))
    })?;
    let mut collected: Vec<TmdbEntry> = Vec::new();
    for page in 1..=pages {
        let url = build_url(&api_base, &media_type, &chart, &api_key, &language, &region, page)?;
        match fetch_page(&client, &url, &api_key, &media_type, &image_base).await {
            Ok(page_entries) => {
                if page_entries.is_empty() {
                    continue;
                }
                if let Err(e) = save_entries(&state.db, &list_key, &page_entries) {
                    return Err(format!("保存 TMDB 缓存失败（第 {page} 页）：{e}"));
                }
                collected.extend(page_entries);
            }
            Err(reason) => {
                if collected.is_empty() {
                    return Err(format!("TMDB 第 {page} 页{reason}"));
                }
                log::warn!("TMDB 第 {page} 页请求失败，返回已获取的 {} 条缓存：{reason}", collected.len());
                return Ok(collected);
            }
        }
    }
    Ok(collected)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::Path;

    fn sample(id: i64, title: &str, year: Option<i64>, popularity: Option<f64>) -> TmdbEntry {
        TmdbEntry {
            key: format!("tmdb:movie:{id}"),
            tmdb_id: id,
            media_type: "movie".to_string(),
            title: title.to_string(),
            original_title: None,
            overview: None,
            year,
            rating: Some(7.5),
            poster_url: None,
            backdrop_url: None,
            popularity,
            release_date: year.map(|y| format!("{y}-01-01")),
            fetched_at: 0,
        }
    }

    #[test]
    fn normalizes_titles_across_punctuation_and_case() {
        assert_eq!(normalize_title("  Spider-Man: No Way Home! "), "spidermannowayhome");
        assert_eq!(normalize_title("《千与千寻》· 神隐少女"), "千与千寻神隐少女");
        assert_eq!(normalize_title("DUNE — Part Two"), "duneparttwo");
        assert_eq!(normalize_title("Amélie & Co."), "amélieco");
        assert_eq!(normalize_title("!! ?? --"), "");
    }

    #[test]
    fn year_matching_is_exact_plus_minus_one_or_title_only() {
        assert_eq!(year_rank(Some(2024), Some(2024)), Some(0));
        assert_eq!(year_rank(Some(2024), Some(2025)), Some(1));
        assert_eq!(year_rank(Some(2024), Some(2023)), Some(1));
        assert_eq!(year_rank(Some(2024), Some(2026)), None);
        assert_eq!(year_rank(Some(2024), Some(2022)), None);
        assert_eq!(year_rank(None, Some(2024)), Some(2));
        assert_eq!(year_rank(Some(2024), None), Some(2));
        assert_eq!(year_rank(None, None), Some(2));
    }

    #[test]
    fn parses_official_payloads_and_builds_image_urls() {
        let payload = json!([
            {"id": 693134, "title": "沙丘2", "original_title": "Dune: Part Two", "overview": "  ", "release_date": "2024-02-27", "vote_average": 8.2, "popularity": 123.4, "poster_path": "/p.jpg", "backdrop_path": "b.jpg", "adult": false},
            {"id": 1, "title": "   "},
            {"id": 2, "name": "only tv name"},
            {"id": "3", "title": "bad id"},
            {"id": 4, "title": "Adult", "adult": true}
        ]);
        let entries = parse_results(payload.as_array().unwrap(), "movie", "https://image.tmdb.org/t/p/", 1_700_000_000);
        assert_eq!(entries.len(), 1);
        let e = &entries[0];
        assert_eq!(e.key, "tmdb:movie:693134");
        assert_eq!(e.title, "沙丘2");
        assert_eq!(e.original_title.as_deref(), Some("Dune: Part Two"));
        assert_eq!(e.overview, None);
        assert_eq!(e.year, Some(2024));
        assert_eq!(e.release_date.as_deref(), Some("2024-02-27"));
        assert_eq!(e.rating, Some(8.2));
        assert_eq!(e.popularity, Some(123.4));
        assert_eq!(e.poster_url.as_deref(), Some("https://image.tmdb.org/t/p/w500/p.jpg"));
        assert_eq!(e.backdrop_url.as_deref(), Some("https://image.tmdb.org/t/p/w780/b.jpg"));
        assert_eq!(e.fetched_at, 1_700_000_000);

        let tv = parse_results(
            &[json!({"id": 1396, "name": "绝命毒师", "original_name": "Breaking Bad", "first_air_date": "2008-01-20", "poster_path": null})],
            "tv",
            "https://img.example/t/p",
            42,
        );
        assert_eq!(tv.len(), 1);
        assert_eq!(tv[0].key, "tmdb:tv:1396");
        assert_eq!(tv[0].title, "绝命毒师");
        assert_eq!(tv[0].original_title.as_deref(), Some("Breaking Bad"));
        assert_eq!(tv[0].year, Some(2008));
        assert_eq!(tv[0].poster_url, None);
        assert_eq!(parse_year("2024"), Some(2024));
        assert_eq!(parse_year("2024-05-01"), Some(2024));
        assert_eq!(parse_year("abcd-01-01"), None);
        assert_eq!(parse_year("24-01-01"), None);
        assert_eq!(parse_year(""), None);
    }

    #[test]
    fn builds_official_endpoints_and_encodes_configuration() {
        let movie = build_url(DEFAULT_API_BASE, "movie", "now_playing", "k&1", "zh-CN", "CN", 2).unwrap();
        assert!(movie.starts_with("https://api.themoviedb.org/3/movie/now_playing?"));
        assert!(movie.contains("api_key=k%261"));
        assert!(movie.contains("language=zh-CN"));
        assert!(movie.contains("region=CN"));
        assert!(movie.contains("page=2"));
        let tv = build_url("https://api.themoviedb.org/3/", "tv", "airing_today", "k", "zh-CN", "CN", 1).unwrap();
        assert!(tv.starts_with("https://api.themoviedb.org/3/tv/airing_today?"));
        assert!(!tv.contains("region="));
        let trending = build_url(DEFAULT_API_BASE, "tv", "trending_week", "k", "zh-CN", "CN", 3).unwrap();
        assert!(trending.starts_with("https://api.themoviedb.org/3/trending/tv/week?"));
        assert!(trending.contains("page=3"));
        assert!(build_url("not a url", "movie", "popular", "k", "zh-CN", "CN", 1).is_err());

        assert_eq!(config_pages(Some(&json!(0))), 1);
        assert_eq!(config_pages(Some(&json!(-4))), 1);
        assert_eq!(config_pages(Some(&json!(2))), 2);
        assert_eq!(config_pages(Some(&json!(99))), 3);
        assert_eq!(config_pages(Some(&json!("7"))), 3);
        assert_eq!(config_pages(None), 1);
        assert!(validate_chart("movie", "upcoming").is_ok());
        assert!(validate_chart("movie", "trending_day").is_ok());
        assert!(validate_chart("tv", "on_the_air").is_ok());
        assert!(validate_chart("tv", "airing_today").is_ok());
        assert!(validate_chart("movie", "on_the_air").is_err());
        assert!(validate_chart("tv", "upcoming").is_err());
    }

    #[test]
    fn sanitizer_removes_api_keys_and_urls_from_errors() {
        let key = "sk-secret/123 +x";
        let encoded = "sk-secret%2F123+%2Bx";
        let raw = format!("error sending request for url (https://api.themoviedb.org/3/movie/popular?api_key={encoded}&language=zh-CN): connection refused; raw={key}");
        let safe = sanitize_message(&raw, key);
        assert!(!safe.contains("sk-secret"));
        assert!(!safe.contains("secret"));
        assert!(!safe.contains("api_key"));
        assert!(!safe.contains("http://") && !safe.contains("https://"));
        assert!(!safe.contains("api.themoviedb.org"));
        assert!(safe.contains("***"));
        assert!(safe.contains("[链接已隐藏]"));
        let unbounded = scrub_urls("see https://example.com/a?api_key=abc");
        assert_eq!(unbounded, "see [链接已隐藏]");
    }

    #[test]
    fn entry_serializes_with_pascal_case_for_ui() {
        let value = serde_json::to_value(sample(7, "Title", Some(2024), Some(1.0))).unwrap();
        for field in ["Key", "TmdbId", "MediaType", "Title", "OriginalTitle", "Overview", "Year", "Rating", "PosterUrl", "BackdropUrl", "Popularity", "ReleaseDate", "FetchedAt"] {
            assert!(value.get(field).is_some(), "missing {field}");
        }
        let back: TmdbEntry = serde_json::from_value(value).unwrap();
        assert_eq!(back.key, "tmdb:movie:7");
        assert_eq!(back.tmdb_id, 7);
    }

    #[test]
    fn db_round_trip_upsert_cleanup_match_and_clear() {
        let db = Db::open(Path::new(":memory:")).expect("open in-memory db");
        init_schema(&db).unwrap();
        init_schema(&db).unwrap();
        let now = now_unix();
        let mut dune = sample(1, "Dune", Some(2021), Some(50.0));
        dune.original_title = Some("Dune".to_string());
        dune.overview = Some("沙漠星球".to_string());
        dune.rating = Some(8.0);
        dune.poster_url = Some("https://image.tmdb.org/t/p/w500/a.jpg".to_string());
        dune.backdrop_url = Some("https://image.tmdb.org/t/p/w780/b.jpg".to_string());
        let full = vec![
            dune.clone(),
            sample(2, "Dune", Some(1984), Some(10.0)),
            sample(3, "Dune", None, Some(100.0)),
            sample(4, "Dune: Part Two", Some(2024), Some(80.0)),
            sample(5, "DUNE!", Some(2022), Some(20.0)),
        ];
        assert_eq!(save_entries(&db, "tmdb:movie:popular", &full).unwrap(), 5);
        let listed = list_entries(&db, 500).unwrap();
        assert_eq!(listed.len(), 5);
        assert_eq!(listed[0].tmdb_id, 3);
        assert!(listed.iter().all(|e| e.fetched_at >= now));
        let saved = listed.iter().find(|e| e.tmdb_id == 1).unwrap();
        assert_eq!(saved.original_title.as_deref(), Some("Dune"));
        assert_eq!(saved.overview.as_deref(), Some("沙漠星球"));
        assert_eq!(saved.rating, Some(8.0));
        assert_eq!(saved.poster_url.as_deref(), Some("https://image.tmdb.org/t/p/w500/a.jpg"));
        assert_eq!(saved.backdrop_url.as_deref(), Some("https://image.tmdb.org/t/p/w780/b.jpg"));
        assert_eq!(saved.release_date.as_deref(), Some("2021-01-01"));
        assert_eq!(list_entries(&db, 2).unwrap().len(), 2);
        assert_eq!(list_entries(&db, -9).unwrap().len(), 1);

        let pick = |title: &str, year: Option<i64>| find_match(&db, title, year).unwrap().map(|e| e.tmdb_id);
        assert_eq!(pick("  dUne ", Some(2021)), Some(1));
        assert_eq!(pick("DUNE", Some(2023)), Some(5));
        assert_eq!(pick("Dune!", Some(2025)), Some(3));
        assert_eq!(pick("Dune", None), Some(3));
        assert_eq!(pick("dune part two", Some(2025)), Some(4));
        assert_eq!(pick("dune part two", Some(2026)), None);
        assert_eq!(pick("《Dune》", Some(2021)), Some(1));
        assert_eq!(pick("   !!! ", None), None);

        let mut updated = dune.clone();
        updated.title = "Dune (Updated)".to_string();
        updated.popularity = Some(999.0);
        updated.overview = None;
        assert_eq!(save_entries(&db, "tmdb:movie:top_rated", &[updated]).unwrap(), 1);
        let listed = list_entries(&db, 500).unwrap();
        assert_eq!(listed.len(), 5);
        assert_eq!(listed[0].title, "Dune (Updated)");
        assert_eq!(listed[0].overview, None);
        {
            let conn = db.conn.lock().unwrap();
            let list_key: String = conn
                .query_row("SELECT list_key FROM catalog_entries WHERE key = ?1", params!["tmdb:movie:1"], |r| r.get(0))
                .unwrap();
            assert_eq!(list_key, "tmdb:movie:top_rated");
            conn.execute("UPDATE catalog_entries SET fetched_at = ?1 WHERE key = ?2", params![now - 181 * 86_400, "tmdb:movie:2"]).unwrap();
            conn.execute("UPDATE catalog_entries SET fetched_at = ?1 WHERE key = ?2", params![now - 100 * 86_400, "tmdb:movie:5"]).unwrap();
        }
        assert_eq!(save_entries(&db, "tmdb:movie:popular", &[]).unwrap(), 0);
        let keys: Vec<String> = list_entries(&db, 500).unwrap().into_iter().map(|e| e.key).collect();
        assert_eq!(keys.len(), 4);
        assert!(keys.contains(&"tmdb:movie:1".to_string()));
        assert!(keys.contains(&"tmdb:movie:5".to_string()));
        assert!(!keys.contains(&"tmdb:movie:2".to_string()));
        assert_eq!(clear_entries(&db).unwrap(), 4);
        assert!(list_entries(&db, 10).unwrap().is_empty());
        assert_eq!(clear_entries(&db).unwrap(), 0);
    }
}
