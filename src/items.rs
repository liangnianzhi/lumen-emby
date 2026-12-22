//! Library browsing, search, recommendations and per-user item state.
use crate::auth::AuthCtx;
use crate::dto::{item_dto, items_dto, library_view_dto, user_item_data_dto};
use crate::error::{AppError, AppResult};
use crate::models::{ItemQuery, StoredItem, UserItemData};
use crate::params::{ci_bool, ci_csv, ci_get, ci_i64, ci_usize, json_bool, json_i64, QueryMap};
use crate::state::AppState;
use crate::util::stable_id;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::Method;
use axum::{Extension, Json};
use serde_json::{json, Value};
use std::sync::Arc;

pub fn ensure_user_access(ctx: &AuthCtx, uid: &str) -> AppResult<()> {
    if ctx.user_id() != uid && !ctx.is_admin() {
        return Err(AppError::Forbidden("You may only access your own library data".into()));
    }
    Ok(())
}

pub fn runtime_of(item: &StoredItem) -> Option<i64> {
    item.runtime_ticks.or_else(|| item.media.as_ref().map(|m| m.duration_ticks)).filter(|r| *r > 0)
}

pub fn build_item_query(q: &QueryMap, user_id: &str) -> ItemQuery {
    let mut sort_by = ci_csv(q, "SortBy");
    if sort_by.is_empty() { sort_by.push("SortName".into()); }
    let sort_descending = ci_get(q, "SortOrder").map(|s| s.eq_ignore_ascii_case("Descending")).unwrap_or(false);
    let mut limit = ci_usize(q, "Limit").unwrap_or(0);
    if limit == 0 { limit = 2000; }
    let mut filters = ci_csv(q, "Filters");
    // Some clients express filters as booleans instead of the Filters list.
    if ci_bool(q, "IsFavorite") == Some(true) { filters.push("IsFavorite".into()); }
    if ci_bool(q, "IsPlayed") == Some(true) { filters.push("IsPlayed".into()); }
    ItemQuery {
        parent_id: ci_get(q, "ParentId").map(|s| s.to_string()),
        library_id: None,
        include_types: ci_csv(q, "IncludeItemTypes"),
        exclude_types: ci_csv(q, "ExcludeItemTypes"),
        recursive: ci_bool(q, "Recursive").unwrap_or(false),
        search_term: ci_get(q, "SearchTerm").map(|s| s.to_string()),
        sort_by,
        sort_descending,
        start_index: ci_usize(q, "StartIndex").unwrap_or(0),
        limit,
        filters,
        genres: ci_csv(q, "Genres"),
        years: ci_csv(q, "Years").iter().filter_map(|y| y.parse::<i64>().ok()).collect(),
        person: ci_get(q, "Person").or_else(|| ci_get(q, "PersonIds")).map(|s| s.to_string()),
        studio: ci_get(q, "Studios").or_else(|| ci_get(q, "Studio")).map(|s| s.to_string()),
        min_rating: ci_get(q, "MinCommunityRating").and_then(|s| s.parse::<f64>().ok()),
        min_year: ci_i64(q, "MinYear"),
        max_year: ci_i64(q, "MaxYear"),
        is_favorite: ci_bool(q, "IsFavorite"),
        is_played: ci_bool(q, "IsPlayed"),
        user_id: Some(user_id.to_string()),
        include_item_ids: ci_csv(q, "Ids"),
        exclude_item_ids: ci_csv(q, "ExcludeItemIds"),
    }
}

fn envelope(items: Vec<Value>, total: usize, start: usize) -> Value {
    json!({ "Items": items, "TotalRecordCount": total, "StartIndex": start })
}

/// GET /Users/{UserId}/Views — libraries as CollectionFolder entries.
pub async fn views(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path(uid): Path<String>) -> AppResult<Json<Value>> {
    ensure_user_access(&ctx, &uid)?;
    let libs = state.db.list_libraries()?;
    let out: Vec<Value> = libs.iter().map(|l| library_view_dto(&state, l)).collect();
    let total = out.len();
    Ok(Json(envelope(out, total, 0)))
}

/// GET /Users/{UserId}/Items — the main query surface used for library grids, filters and search.
pub async fn user_items(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path(uid): Path<String>, Query(q): Query<QueryMap>) -> AppResult<Json<Value>> {
    ensure_user_access(&ctx, &uid)?;
    let iq = build_item_query(&q, &uid);
    let start = iq.start_index;
    let (items, total) = state.db.query_items(&iq)?;
    let dtos = items_dto(&state, &items, Some(&uid), Some(&ctx.token));
    Ok(Json(envelope(dtos, total, start)))
}

/// GET /Users/{UserId}/Items/Resume — wrapped list of in-progress items, most recently played first.
pub async fn resume(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path(uid): Path<String>, Query(q): Query<QueryMap>) -> AppResult<Json<Value>> {
    ensure_user_access(&ctx, &uid)?;
    let mut iq = build_item_query(&q, &uid);
    iq.recursive = true;
    iq.filters.push("IsResumable".into());
    iq.is_played = None;
    if ci_get(&q, "SortBy").is_none() { iq.sort_by = vec!["DatePlayed".into()]; iq.sort_descending = true; }
    if ci_usize(&q, "Limit").is_none() { iq.limit = 20; }
    let start = iq.start_index;
    let (items, total) = state.db.query_items(&iq)?;
    let dtos = items_dto(&state, &items, Some(&uid), Some(&ctx.token));
    Ok(Json(envelope(dtos, total, start)))
}

/// GET /Users/{UserId}/Items/Latest — deliberately a bare JSON array (not a QueryResult).
pub async fn latest(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path(uid): Path<String>, Query(q): Query<QueryMap>) -> AppResult<Json<Value>> {
    ensure_user_access(&ctx, &uid)?;
    let mut iq = build_item_query(&q, &uid);
    iq.recursive = true;
    iq.sort_by = vec!["DateCreated".into()];
    iq.sort_descending = true;
    if ci_usize(&q, "Limit").is_none() { iq.limit = 20; }
    let (items, _) = state.db.query_items(&iq)?;
    Ok(Json(Value::Array(items_dto(&state, &items, Some(&uid), Some(&ctx.token)))))
}

/// GET /Users/{UserId}/Items/{ItemId} — item detail.
pub async fn user_item_detail(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path((uid, id)): Path<(String, String)>) -> AppResult<Json<Value>> {
    ensure_user_access(&ctx, &uid)?;
    let item = state.db.get_item(&id)?.ok_or_else(|| AppError::NotFound("Item not found".into()))?;
    Ok(Json(item_dto(&state, &item, Some(&uid), Some(&ctx.token))))
}

/// GET /Items/{ItemId} — item detail for the authenticated user.
pub async fn item_detail(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    let item = state.db.get_item(&id)?.ok_or_else(|| AppError::NotFound("Item not found".into()))?;
    Ok(Json(item_dto(&state, &item, Some(ctx.user_id()), Some(&ctx.token))))
}

/// GET /Shows/NextUp — the first unwatched episode of each series, in season/episode order.
pub async fn next_up(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Query(q): Query<QueryMap>) -> AppResult<Json<Value>> {
    let uid = ci_get(&q, "UserId").map(|s| s.to_string()).unwrap_or_else(|| ctx.user_id().to_string());
    ensure_user_access(&ctx, &uid)?;
    let mut iq = ItemQuery {
        parent_id: ci_get(&q, "SeriesId").or_else(|| ci_get(&q, "ParentId")).map(|s| s.to_string()),
        include_types: vec!["Episode".into()], recursive: true, is_played: Some(false), user_id: Some(uid.clone()),
        sort_by: vec!["IndexNumber".into()], limit: 5000, ..Default::default()
    };
    if let Some(types) = ci_get(&q, "IncludeItemTypes") { let v = ci_csv(&q, "IncludeItemTypes"); if v.iter().any(|t| t.eq_ignore_ascii_case("Episode")) { iq.include_types = v; } let _ = types; }
    let (eps, _) = state.db.query_items(&iq)?;
    let mut eps = eps;
    eps.sort_by(|a, b| {
        (a.series_id.as_deref().unwrap_or(""), a.parent_index_number.unwrap_or(0), a.index_number.unwrap_or(0), a.sort_name.as_str())
            .cmp(&(b.series_id.as_deref().unwrap_or(""), b.parent_index_number.unwrap_or(0), b.index_number.unwrap_or(0), b.sort_name.as_str()))
    });
    let mut seen = std::collections::HashSet::new();
    let mut chosen = Vec::new();
    for ep in eps {
        let key = ep.series_id.clone().unwrap_or_else(|| ep.id.clone());
        if seen.insert(key) { chosen.push(ep); }
    }
    let total = chosen.len();
    let start = ci_usize(&q, "StartIndex").unwrap_or(0).min(total);
    let limit = ci_usize(&q, "Limit").filter(|n| *n > 0).unwrap_or(20);
    let page: Vec<StoredItem> = chosen.into_iter().skip(start).take(limit).collect();
    let dtos = items_dto(&state, &page, Some(&uid), Some(&ctx.token));
    Ok(Json(envelope(dtos, total, start)))
}

/// GET /Items/{ItemId}/Similar — same-type, same-library recommendations ordered by rating.
pub async fn similar(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path(id): Path<String>, Query(q): Query<QueryMap>) -> AppResult<Json<Value>> {
    let uid = ci_get(&q, "UserId").map(|s| s.to_string()).unwrap_or_else(|| ctx.user_id().to_string());
    ensure_user_access(&ctx, &uid)?;
    let item = state.db.get_item(&id)?.ok_or_else(|| AppError::NotFound("Item not found".into()))?;
    let iq = ItemQuery { library_id: Some(item.library_id.clone()), include_types: vec![item.item_type.clone()], recursive: true, sort_by: vec!["CommunityRating".into()], sort_descending: true, limit: 5000, ..Default::default() };
    let (candidates, _) = state.db.query_items(&iq)?;
    let mut pool: Vec<StoredItem> = candidates.into_iter().filter(|c| c.id != item.id).collect();
    // Prefer titles sharing genres with the seed item while keeping deterministic order.
    if !item.genres.is_empty() {
        pool.sort_by(|a, b| {
            let score = |c: &StoredItem| c.genres.iter().filter(|g| item.genres.iter().any(|x| x.eq_ignore_ascii_case(g))).count();
            score(b).cmp(&score(a)).then_with(|| b.community_rating.unwrap_or(0.0).partial_cmp(&a.community_rating.unwrap_or(0.0)).unwrap_or(std::cmp::Ordering::Equal))
        });
    }
    let total = pool.len();
    let start = ci_usize(&q, "StartIndex").unwrap_or(0).min(total);
    let limit = ci_usize(&q, "Limit").filter(|n| *n > 0).unwrap_or(12);
    let page: Vec<StoredItem> = pool.into_iter().skip(start).take(limit).collect();
    let dtos = items_dto(&state, &page, Some(&uid), Some(&ctx.token));
    Ok(Json(envelope(dtos, total, start)))
}

/// Shared implementation for /Shows/{Id}/Episodes and /Shows/{Id}/Seasons.
async fn series_children(state: &AppState, ctx: &AuthCtx, series_id: &str, q: &QueryMap, kind: &str) -> AppResult<Json<Value>> {
    let uid = ci_get(q, "UserId").map(|s| s.to_string()).unwrap_or_else(|| ctx.user_id().to_string());
    ensure_user_access(ctx, &uid)?;
    let series = state.db.get_item(series_id)?.ok_or_else(|| AppError::NotFound("Series not found".into()))?;
    if series.item_type != "Series" { return Err(AppError::BadRequest("Item is not a series".into())); }
    let mut iq = build_item_query(q, &uid);
    let season = ci_get(q, "SeasonId").map(|s| s.to_string());
    iq.parent_id = Some(if kind == "Episode" { season.unwrap_or_else(|| series_id.to_string()) } else { series_id.to_string() });
    iq.include_types = vec![kind.to_string()];
    iq.recursive = true;
    if ci_get(q, "SortBy").is_none() { iq.sort_by = vec!["IndexNumber".into()]; }
    let start = iq.start_index;
    let (items, total) = state.db.query_items(&iq)?;
    let dtos = items_dto(state, &items, Some(&uid), Some(&ctx.token));
    Ok(Json(envelope(dtos, total, start)))
}

/// GET /Shows/{Id}/Episodes — episodes of one series, optionally restricted to SeasonId.
pub async fn show_episodes(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path(id): Path<String>, Query(q): Query<QueryMap>) -> AppResult<Json<Value>> {
    series_children(&state, &ctx, &id, &q, "Episode").await
}

/// GET /Shows/{Id}/Seasons — seasons of one series.
pub async fn show_seasons(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path(id): Path<String>, Query(q): Query<QueryMap>) -> AppResult<Json<Value>> {
    series_children(&state, &ctx, &id, &q, "Season").await
}

/// GET /Shows/{Id}/NextUp — compatibility alias scoped to one series.
pub async fn show_next_up(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path(id): Path<String>, Query(mut q): Query<QueryMap>) -> AppResult<Json<Value>> {
    q.insert("SeriesId".into(), id);
    next_up(State(state), Extension(ctx), Query(q)).await
}

/// GET /Search/Hints — compact search results for clients using the dedicated search surface.
pub async fn search_hints(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Query(q): Query<QueryMap>) -> AppResult<Json<Value>> {
    let uid = ci_get(&q, "UserId").map(|s| s.to_string()).unwrap_or_else(|| ctx.user_id().to_string());
    ensure_user_access(&ctx, &uid)?;
    let mut iq = build_item_query(&q, &uid);
    iq.recursive = true;
    if iq.include_types.is_empty() { iq.include_types = ci_csv(&q, "IncludeItemTypes"); }
    if ci_usize(&q, "Limit").is_none() { iq.limit = 30; }
    let (items, total) = state.db.query_items(&iq)?;
    let hints: Vec<Value> = items.iter().map(|it| json!({
        "Id": it.id, "Name": it.name, "Type": it.item_type, "MediaType": it.media_type, "IsFolder": it.is_folder,
        "PrimaryImageTag": it.primary_image_tag(), "RunTimeTicks": runtime_of(it), "ProductionYear": it.production_year,
        "IndexNumber": it.index_number, "ParentIndexNumber": it.parent_index_number, "SeriesName": it.series_name,
        "Album": it.album_name, "Artists": it.artists, "ServerId": state.server_id
    })).collect();
    Ok(Json(json!({ "SearchHints": hints, "TotalRecordCount": total })))
}

fn chip_items(values: Vec<String>, kind: &str) -> Vec<Value> {
    values.into_iter().map(|name| json!({
        "Name": name, "Id": stable_id(&[kind, &name.to_lowercase()]), "Type": kind, "IsFolder": false
    })).collect()
}

/// GET /Genres — genre filter chips.
pub async fn genres(State(state): State<Arc<AppState>>, Query(q): Query<QueryMap>) -> AppResult<Json<Value>> {
    let lib = ci_get(&q, "ParentId").or_else(|| ci_get(&q, "UserId")).filter(|id| id.len() == 32 && state.db.get_library(id).ok().flatten().is_some());
    let values = state.db.distinct_json_values(lib, "genres")?;
    let out = chip_items(values, "Genre"); let total = out.len();
    Ok(Json(envelope(out, total, 0)))
}

/// GET /Studios — studio filter chips.
pub async fn studios(State(state): State<Arc<AppState>>, Query(q): Query<QueryMap>) -> AppResult<Json<Value>> {
    let lib = ci_get(&q, "ParentId").filter(|id| state.db.get_library(id).ok().flatten().is_some());
    let values = state.db.distinct_json_values(lib, "studios")?;
    let out = chip_items(values, "Studio"); let total = out.len();
    Ok(Json(envelope(out, total, 0)))
}

/// GET /Years — production-year filter chips, newest first.
pub async fn years(State(state): State<Arc<AppState>>, Query(q): Query<QueryMap>) -> AppResult<Json<Value>> {
    let iq = ItemQuery { library_id: ci_get(&q, "ParentId").filter(|id| state.db.get_library(id).ok().flatten().is_some()).map(|s| s.to_string()), recursive: true, limit: 5000, ..Default::default() };
    let (items, _) = state.db.query_items(&iq)?;
    let mut years: Vec<i64> = items.iter().filter_map(|i| i.production_year).collect();
    years.sort_unstable(); years.dedup(); years.reverse();
    let out: Vec<Value> = years.iter().map(|y| json!({"Name": y.to_string(), "Id": y.to_string(), "Type": "Year"})).collect();
    let total = out.len();
    Ok(Json(envelope(out, total, 0)))
}

fn item_for_user(state: &AppState, ctx: &AuthCtx, uid: &str, id: &str) -> AppResult<(StoredItem, UserItemData)> {
    ensure_user_access(ctx, uid)?;
    if state.db.find_user_by_id(uid)?.is_none() { return Err(AppError::NotFound("User not found".into())); }
    let item = state.db.get_item(id)?.ok_or_else(|| AppError::NotFound("Item not found".into()))?;
    let data = state.db.get_user_item_data(uid, id)?;
    Ok((item, data))
}

fn favorite_core(state: &AppState, ctx: &AuthCtx, uid: &str, id: &str, favorite: bool) -> AppResult<Json<Value>> {
    let (item, _) = item_for_user(state, ctx, uid, id)?;
    let data = state.db.set_favorite(uid, id, favorite)?;
    Ok(Json(user_item_data_dto(&data, runtime_of(&item), Some(&item.id))))
}

fn played_core(state: &AppState, ctx: &AuthCtx, uid: &str, id: &str, played: bool) -> AppResult<Json<Value>> {
    let (item, _) = item_for_user(state, ctx, uid, id)?;
    let data = state.db.set_played(uid, id, played, runtime_of(&item))?;
    Ok(Json(user_item_data_dto(&data, runtime_of(&item), Some(&item.id))))
}

/// POST|DELETE /Users/{UserId}/FavoriteItems/{ItemId}
pub async fn favorite_item(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path((uid, id)): Path<(String, String)>, method: Method) -> AppResult<Json<Value>> {
    favorite_core(&state, &ctx, &uid, &id, method != Method::DELETE)
}

/// POST /Users/{UserId}/FavoriteItems/{ItemId}/Delete — compatibility alias.
pub async fn unfavorite_item(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path((uid, id)): Path<(String, String)>) -> AppResult<Json<Value>> {
    favorite_core(&state, &ctx, &uid, &id, false)
}

/// POST|DELETE /Users/{UserId}/PlayedItems/{ItemId}
pub async fn played_item(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path((uid, id)): Path<(String, String)>, method: Method) -> AppResult<Json<Value>> {
    played_core(&state, &ctx, &uid, &id, method != Method::DELETE)
}

/// POST /Users/{UserId}/PlayedItems/{ItemId}/Delete — compatibility alias.
pub async fn unplayed_item(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path((uid, id)): Path<(String, String)>) -> AppResult<Json<Value>> {
    played_core(&state, &ctx, &uid, &id, false)
}

/// GET /Users/{UserId}/Items/{ItemId}/UserData
pub async fn get_user_data(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path((uid, id)): Path<(String, String)>) -> AppResult<Json<Value>> {
    let (item, data) = item_for_user(&state, &ctx, &uid, &id)?;
    Ok(Json(user_item_data_dto(&data, runtime_of(&item), Some(&item.id))))
}

/// POST /Users/{UserId}/Items/{ItemId}/UserData — used by Kodi to save explicit watch state.
pub async fn set_user_data(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path((uid, id)): Path<(String, String)>, body: Bytes) -> AppResult<Json<Value>> {
    let (item, _) = item_for_user(&state, &ctx, &uid, &id)?;
    let runtime = runtime_of(&item);
    let value: Value = if body.is_empty() { json!({}) } else { serde_json::from_slice(&body).map_err(|_| AppError::BadRequest("Request body must be valid JSON".into()))? };
    let position = json_i64(&value, "PlaybackPositionTicks");
    let played = json_bool(&value, "Played");
    if let Some(pos) = position { state.db.update_playback_position(&uid, &id, pos, runtime)?; }
    if let Some(flag) = played { state.db.set_played(&uid, &id, flag, runtime)?; }
    // set_played(true) parks the resume point at the end and set_played(false) clears it.
    // If the caller explicitly supplied both fields, its position is authoritative.
    if let (Some(_), Some(pos)) = (played, position) { state.db.set_playback_position_exact(&uid, &id, pos)?; }
    if let Some(favorite) = json_bool(&value, "IsFavorite") { state.db.set_favorite(&uid, &id, favorite)?; }
    let data = state.db.get_user_item_data(&uid, &id)?;
    Ok(Json(user_item_data_dto(&data, runtime, Some(&item.id))))
}

/// POST|DELETE /Users/{UserId}/Items/{ItemId}/Rating?Likes=true|false
pub async fn rate_item(State(state): State<Arc<AppState>>, Extension(ctx): Extension<AuthCtx>, Path((uid, id)): Path<(String, String)>, Query(q): Query<QueryMap>, method: Method) -> AppResult<Json<Value>> {
    let (item, _) = item_for_user(&state, &ctx, &uid, &id)?;
    let likes = if method == Method::DELETE { Some(false) } else { ci_bool(&q, "Likes") };
    let data = state.db.get_user_item_data(&uid, &id)?;
    let mut v = user_item_data_dto(&data, runtime_of(&item), Some(&item.id));
    if let Some(obj) = v.as_object_mut() { obj.insert("Rating".into(), likes.map(|b| if b { 5.0 } else { 1.0 }).map(|f| json!(f)).unwrap_or(Value::Null)); }
    Ok(Json(v))
}
