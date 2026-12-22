use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Persisted item metadata. Core query columns are mirrored in SQLite; the complete record lives in JSON.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StoredItem {
    pub id: String,
    pub library_id: String,
    pub parent_id: Option<String>,
    pub item_type: String,
    pub name: String,
    pub sort_name: String,
    pub original_title: Option<String>,
    pub overview: Option<String>,
    pub production_year: Option<i64>,
    pub premiere_date: Option<String>,
    pub runtime_ticks: Option<i64>,
    pub community_rating: Option<f64>,
    pub official_rating: Option<String>,
    pub tagline: Option<String>,
    pub taglines: Vec<String>,
    pub path: Option<String>,
    pub container: Option<String>,
    pub media_type: Option<String>,
    pub series_id: Option<String>,
    pub series_name: Option<String>,
    pub season_id: Option<String>,
    pub season_name: Option<String>,
    pub index_number: Option<i64>,
    pub parent_index_number: Option<i64>,
    pub album_id: Option<String>,
    pub album_name: Option<String>,
    pub artists: Vec<String>,
    pub genres: Vec<String>,
    pub studios: Vec<String>,
    pub people: Vec<Person>,
    pub provider_ids: BTreeMap<String, String>,
    pub images: Vec<ImageRef>,
    pub tags: Vec<String>,
    pub is_folder: bool,
    pub date_created: i64,
    pub date_modified: i64,
    pub size_bytes: i64,
    pub etag: Option<String>,
    pub media: Option<MediaFile>,
    /// Where this record came from: "scan" for local files, "link" for durable URL references.
    #[serde(default = "default_origin")]
    pub origin: String,
}

fn default_origin() -> String { "scan".to_string() }

impl StoredItem {
    pub fn is_remote(&self) -> bool { self.media.as_ref().and_then(|m| m.link_id.as_ref()).is_some() }

    pub fn new(id: String, library_id: String, item_type: &str, name: &str) -> Self {
        let now = crate::timeutil::now_unix();
        Self {
            id,
            library_id,
            item_type: item_type.to_string(),
            sort_name: sort_name(name),
            name: name.to_string(),
            date_created: now,
            date_modified: now,
            origin: default_origin(),
            ..Default::default()
        }
    }

    pub fn primary_image_tag(&self) -> Option<&str> {
        self.images.iter().find(|i| i.image_type.eq_ignore_ascii_case("Primary")).map(|i| i.tag.as_str())
    }
}

pub fn sort_name(name: &str) -> String {
    let lower = name.trim().to_lowercase();
    for article in ["the ", "a ", "an "] {
        if let Some(rest) = lower.strip_prefix(article) {
            if !rest.is_empty() {
                return rest.to_string();
            }
        }
    }
    lower
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Person {
    pub name: String,
    pub role: Option<String>,
    pub person_type: String,
    pub order: Option<i64>,
    pub id: String,
}

impl Person {
    pub fn new(name: &str, role: Option<&str>, person_type: &str, order: Option<i64>) -> Self {
        Self {
            name: name.to_string(),
            role: role.filter(|r| !r.is_empty()).map(str::to_string),
            person_type: person_type.to_string(),
            order,
            id: crate::util::person_id(name),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ImageRef {
    pub image_type: String,
    pub index: i64,
    pub path: String,
    pub tag: String,
    /// When present the image is fetched by the client directly from this external URL (for example TMDB CDN).
    pub remote_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SubtitleTrack {
    /// Emby MediaStream.Index; unique within a media source.
    pub index: i64,
    pub path: String,
    pub format: String,
    pub language: Option<String>,
    pub title: Option<String>,
    pub is_default: bool,
    pub is_forced: bool,
    pub etag: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StoredStream {
    pub index: i64,
    /// "Video" | "Audio" | "Subtitle"
    pub stream_type: String,
    pub codec: Option<String>,
    pub codec_tag: Option<String>,
    pub language: Option<String>,
    pub title: Option<String>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub bit_rate: Option<i64>,
    pub channels: Option<i64>,
    pub sample_rate: Option<i64>,
    pub channel_layout: Option<String>,
    pub profile: Option<String>,
    pub level: Option<f64>,
    pub pixel_format: Option<String>,
    pub bit_depth: Option<i64>,
    pub real_frame_rate: Option<f64>,
    pub average_frame_rate: Option<f64>,
    pub aspect_ratio: Option<String>,
    pub is_default: bool,
    pub is_forced: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MediaFile {
    pub path: String,
    pub size_bytes: i64,
    pub container: String,
    pub duration_ticks: i64,
    pub bitrate: Option<i64>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub etag: String,
    pub streams: Vec<StoredStream>,
    pub subtitles: Vec<SubtitleTrack>,
    /// Opaque reference to link_targets. No signed media URL is stored on the item.
    pub link_id: Option<String>,
}

impl MediaFile {
    pub fn default_video_stream_index(&self) -> Option<i64> {
        self.streams.iter().find(|s| s.stream_type == "Video").map(|s| s.index)
    }
    pub fn default_audio_stream_index(&self) -> Option<i64> {
        self.streams.iter().find(|s| s.stream_type == "Audio" && s.is_default)
            .or_else(|| self.streams.iter().find(|s| s.stream_type == "Audio"))
            .map(|s| s.index)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub id: String,
    pub name: String,
    pub collection_type: String,
    pub created_at: i64,
    pub last_scan_at: Option<i64>,
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct User {
    pub id: String,
    pub name: String,
    pub password_hash: String,
    pub is_admin: bool,
    pub enabled: bool,
    pub created_at: i64,
    pub last_login_at: Option<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct AuthSession {
    pub token_hash: String,
    pub token: String,
    pub user_id: String,
    pub user_name: String,
    pub is_admin: bool,
    pub session_id: String,
    pub device_id: String,
    pub client: String,
    pub device_name: String,
    pub version: String,
    pub remote_address: Option<String>,
    pub created_at: i64,
    pub expires_at: i64,
    pub last_seen_at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UserItemData {
    pub is_favorite: bool,
    pub play_count: i64,
    pub playback_position_ticks: i64,
    pub last_played_at: Option<i64>,
    pub played: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaySession {
    pub id: String,
    pub user_id: String,
    pub device_id: String,
    pub client: String,
    pub device_name: String,
    pub version: String,
    pub remote_address: Option<String>,
    pub created_at: i64,
    pub last_activity_at: i64,
    pub now_playing_item_id: Option<String>,
    pub play_state: serde_json::Value,
    pub capabilities: serde_json::Value,
}

#[derive(Debug, Clone, Default)]
pub struct ItemQuery {
    pub parent_id: Option<String>,
    pub library_id: Option<String>,
    pub include_types: Vec<String>,
    pub exclude_types: Vec<String>,
    pub recursive: bool,
    pub search_term: Option<String>,
    pub sort_by: Vec<String>,
    pub sort_descending: bool,
    pub start_index: usize,
    pub limit: usize,
    pub filters: Vec<String>,
    pub genres: Vec<String>,
    pub years: Vec<i64>,
    pub person: Option<String>,
    pub studio: Option<String>,
    pub min_rating: Option<f64>,
    pub min_year: Option<i64>,
    pub max_year: Option<i64>,
    pub is_favorite: Option<bool>,
    pub is_played: Option<bool>,
    pub user_id: Option<String>,
    pub include_item_ids: Vec<String>,
    pub exclude_item_ids: Vec<String>,
}
