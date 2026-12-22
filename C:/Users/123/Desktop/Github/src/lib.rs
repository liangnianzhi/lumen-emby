//! Lumen — a small, clean-room Emby-compatible media server library.
#![recursion_limit = "1024"]
pub mod admin;
pub mod auth;
pub mod automation;
pub mod catalog;
pub mod cloud;
pub mod config;
pub mod db;
pub mod dto;
pub mod embedded;
pub mod error;
pub mod items;
pub mod lifecycle;
pub mod links;
pub mod media;
pub mod models;
pub mod nfo;
pub mod params;
pub mod probe;
pub mod scanner;
pub mod state;
pub mod subsonic;
pub mod timeutil;
pub mod transfer;
pub mod util;
pub mod web;

use axum::extract::DefaultBodyLimit;
use axum::routing::{delete, get, post, put};
use axum::{middleware, Router};
use std::sync::Arc;
use state::AppState;

/// Build the full application router. Route parameters use axum 0.7 `:name` syntax.
pub fn build_router(state: Arc<AppState>) -> Router {
    let admin_routes = Router::new()
        .route("/lumen/admin/overview", get(admin::overview))
        .route("/lumen/admin/libraries", get(admin::list_libraries).post(admin::create_library))
        .route("/lumen/admin/libraries/:id", put(admin::update_library).patch(admin::update_library).delete(admin::delete_library))
        .route("/lumen/admin/libraries/:id/scan", post(admin::scan_now))
        .route("/lumen/admin/automation", get(automation::api::snapshot))
        .route("/lumen/admin/sources", post(automation::api::create_source))
        .route("/lumen/admin/sources/:id", put(automation::api::update_source).patch(automation::api::update_source).delete(automation::api::remove_source))
        .route("/lumen/admin/sources/:id/poll", post(automation::api::poll_now))
        .route("/lumen/admin/jobs/clear-finished", post(automation::api::clear_finished))
        .route("/lumen/admin/jobs/:id/retry", post(automation::api::retry_download))
        .route("/lumen/admin/jobs/:id", delete(automation::api::delete_job))
        .route("/lumen/admin/links/:id", delete(automation::api::delete_link))
        .route("/lumen/admin/catalog", delete(automation::api::clear_catalog))
        .route("/lumen/admin/subtitles/scan", post(automation::api::scan_subtitles))
        .route("/lumen/admin/subtitles/:id/retry", post(automation::api::retry_subtitle))
        .route("/lumen/admin/subtitles/:id", delete(automation::api::delete_subtitle))
        .route("/lumen/admin/settings", put(automation::api::update_settings))
        .route("/lumen/admin/storages", get(cloud::list_storages_api).post(cloud::create_storage))
        .route("/lumen/admin/storages/:id", put(cloud::update_storage).patch(cloud::update_storage).delete(cloud::delete_storage))
        .route("/lumen/admin/storages/:id/check", post(cloud::check_storage_api))
        .route("/lumen/admin/storages/:id/list", get(cloud::list_storage_api))
        .route("/lumen/admin/transfers", get(transfer::transfers_snapshot).post(transfer::create_transfer))
        .route("/lumen/admin/transfers/:id", delete(transfer::delete_transfer))
        .route("/lumen/admin/transfers/:id/retry", post(transfer::retry_transfer))
        .route("/lumen/admin/transfers/:id/reclaim", post(transfer::reclaim_transfer))
        .route("/lumen/admin/lifecycle/sweep", post(automation::api::lifecycle_sweep));

    let app = Router::new()
        // Embedded web console
        .route("/", get(web::index))
        .route("/web", get(web::index))
        .route("/web/index.html", get(web::index))
        .route("/web/app.css", get(web::css))
        .route("/web/app.js", get(web::js))
        .route("/web/admin-v03.js", get(web::admin_js))
        .route("/web/admin-v04.js", get(web::admin_v04_js))
        .route("/web/admin-v05.js", get(web::admin_v05_js))
        .route("/web/manifest.json", get(web::manifest))
        .route("/favicon.ico", get(web::favicon))
        // System and authentication
        .route("/health", get(auth::health))
        .route("/system/ping", get(auth::ping))
        .route("/system/info/public", get(auth::system_info_public))
        .route("/system/info", get(auth::system_info))
        .route("/users/public", get(auth::public_users))
        .route("/users/authenticatebyname", post(auth::authenticate_by_name))
        .route("/users/authenticate", post(auth::authenticate_by_name))
        .route("/users/me", get(auth::me))
        .route("/users/:id", get(auth::get_user))
        .route("/users/:id/authenticate", post(auth::authenticate_by_id))
        .route("/sessions/logout", post(auth::logout))
        .route("/sessions", get(auth::list_sessions))
        .route("/sessions/capabilities", post(auth::set_capabilities))
        .route("/sessions/capabilities/full", post(auth::set_capabilities))
        .route("/sessions/:id", delete(auth::delete_session).post(auth::delete_session))
        // Browsing
        .route("/users/:uid/views", get(items::views))
        .route("/users/:uid/items", get(items::user_items))
        .route("/users/:uid/items/resume", get(items::resume))
        .route("/users/:uid/items/latest", get(items::latest))
        .route("/users/:uid/items/:id", get(items::user_item_detail))
        .route("/users/:uid/items/:id/userdata", get(items::get_user_data).post(items::set_user_data))
        .route("/items/:id", get(items::item_detail))
        .route("/items/:id/similar", get(items::similar))
        .route("/shows/nextup", get(items::next_up))
        .route("/shows/:id/episodes", get(items::show_episodes))
        .route("/shows/:id/seasons", get(items::show_seasons))
        .route("/shows/:id/nextup", get(items::show_next_up))
        .route("/search/hints", get(items::search_hints))
        .route("/genres", get(items::genres))
        .route("/studios", get(items::studios))
        .route("/years", get(items::years))
        // Favorites and played state (including legacy POST .../Delete aliases)
        .route("/users/:uid/favoriteitems/:id", post(items::favorite_item).delete(items::unfavorite_item))
        .route("/users/:uid/favoriteitems/:id/delete", post(items::unfavorite_item))
        .route("/users/:uid/playeditems/:id", post(items::played_item).delete(items::unplayed_item))
        .route("/users/:uid/playeditems/:id/delete", post(items::unplayed_item))
        .route("/users/:uid/items/:id/rating", post(items::rate_item).delete(items::rate_item))
        // Images and downloads
        .route("/items/:id/download", get(media::download_item))
        .route("/items/:id/file", get(media::download_item))
        .route("/items/:id/images/:image_type", get(media::item_image))
        .route("/items/:id/images/:image_type/:index", get(media::item_image_index))
        .route("/items/:id/images/:image_type/:index/:tag/:format/:mw/:mh/:pct/:unplayed", get(media::item_image_extended))
        // Playback negotiation and direct streams
        .route("/items/:id/playbackinfo", get(media::playback_info_get).post(media::playback_info_post))
        .route("/videos/:id/:source/subtitles/:index/:file", get(media::subtitle_for_source).head(media::subtitle_for_source))
        .route("/videos/:id/subtitles/:index/:file", get(media::subtitle_direct).head(media::subtitle_direct))
        .route("/videos/:id/:source/:file", get(media::video_file_alias).head(media::video_file_alias))
        .route("/videos/:id/:file", get(media::video_file).head(media::video_file))
        .route("/audio/:id/:file", get(media::audio_file).head(media::audio_file))
        // Playback check-ins
        .route("/sessions/playing", post(media::session_playing))
        .route("/sessions/playing/progress", post(media::session_progress))
        .route("/sessions/playing/stopped", post(media::session_stopped))
        .route("/sessions/playing/ping", post(media::session_ping))
        // Standard Emby library refresh plus the Lumen management API
        .route("/library/refresh", post(admin::refresh_all))
        .merge(admin_routes)
        .fallback(web::not_found)
        .layer(DefaultBodyLimit::max(2 * 1024 * 1024))
        .layer(middleware::from_fn_with_state(state.clone(), auth::auth_middleware))
        .with_state(state.clone());
    // Normalization must run BEFORE routing. A layer installed directly on `app`
    // would only see requests after axum selected a route/fallback, so mixed-case
    // or /emby-prefixed paths would 404 before this middleware ever ran.
    Router::new()
        .fallback_service(app)
        // Subsonic authenticates its own /rest requests with Subsonic parameters, not Emby tokens.
        .merge(crate::subsonic::router(state))
        .layer(middleware::from_fn(auth::normalize_path))
}
