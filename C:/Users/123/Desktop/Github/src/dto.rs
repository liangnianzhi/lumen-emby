use crate::models::*;
use crate::state::AppState;
use crate::timeutil::format_iso8601;
use crate::util::{encode_url_component, stable_id};
use serde_json::{json, Map, Value};

pub fn user_dto(user: &User, server_id: &str, server_name: &str) -> Value {
    json!({
        "Name": user.name,
        "Id": user.id,
        "ServerId": server_id,
        "ServerName": server_name,
        "HasPassword": false,
        "HasConfiguredPassword": false,
        "PrimaryImageTag": Value::Null,
        "LastLoginDate": user.last_login_at.map(format_iso8601),
        "LastActivityDate": user.last_login_at.map(format_iso8601),
        "Policy": {
            "IsAdministrator": user.is_admin,
            "IsHidden": false,
            "IsDisabled": !user.enabled,
            "EnableAllFolders": true,
            "EnabledFolders": [],
            "EnableContentDownloading": true,
            "EnableSyncTranscoding": false,
            "EnableMediaPlayback": true,
            "EnableAudioPlaybackTranscoding": false,
            "EnableVideoPlaybackTranscoding": false,
            "EnablePlaybackRemuxing": false,
            "ForceRemoteSourceTranscoding": false,
            "EnableRemoteControlOfOtherUsers": false,
            "EnableSharedDeviceControl": false,
            "EnableRemoteAccess": true,
            "EnableLiveTvManagement": false,
            "EnableLiveTvAccess": false,
            "EnablePublicSharing": false,
            "BlockedChannels": [],
            "BlockedMediaFolders": [],
            "BlockedTags": [],
            "AllowedTags": []
        },
        "Configuration": {
            "PlayDefaultAudioTrack": true,
            "SubtitleLanguagePreference": "",
            "DisplayMissingEpisodes": false,
            "GroupedFolders": [],
            "SubtitleMode": "Default",
            "DisplayCollectionsView": false,
            "EnableLocalPassword": false,
            "OrderedViews": [],
            "LatestItemsExcludes": [],
            "MyMediaExcludes": [],
            "HidePlayedInLatest": true,
            "RememberAudioSelections": true,
            "RememberSubtitleSelections": true,
            "EnableNextEpisodeAutoPlay": true
        }
    })
}

pub fn public_user_dto(user: &User, server_id: &str, server_name: &str) -> Value {
    json!({
        "Name": user.name,
        "Id": user.id,
        "ServerId": server_id,
        "ServerName": server_name,
        "HasPassword": false,
        "HasConfiguredPassword": false,
        "PrimaryImageTag": Value::Null,
        "PrimaryImageAspectRatio": Value::Null
    })
}

pub fn user_item_data_dto(d: &UserItemData, runtime_ticks: Option<i64>, item_id: Option<&str>) -> Value {
    let pct = runtime_ticks.filter(|r| *r > 0).map(|r| ((d.playback_position_ticks.max(0) as f64 / r as f64) * 100.0).clamp(0.0, 100.0));
    json!({
        "PlaybackPositionTicks": d.playback_position_ticks.max(0),
        "PlayCount": d.play_count.max(0),
        "IsFavorite": d.is_favorite,
        "Played": d.played,
        "LastPlayedDate": d.last_played_at.map(format_iso8601),
        "PlayedPercentage": pct,
        "UnplayedItemCount": Value::Null,
        "ItemId": item_id,
        "Key": item_id
    })
}

pub fn session_info_dto(s: &PlaySession, server_id: &str) -> Value {
    json!({
        "Id": s.id,
        "UserId": s.user_id,
        "UserName": Value::Null,
        "Client": s.client,
        "DeviceId": s.device_id,
        "DeviceName": s.device_name,
        "ApplicationVersion": s.version,
        "Version": s.version,
        "RemoteEndPoint": s.remote_address,
        "ServerId": server_id,
        "LastActivityDate": format_iso8601(s.last_activity_at),
        "SupportsRemoteControl": false,
        "PlayableMediaTypes": ["Video", "Audio"],
        "PlayState": s.play_state,
        "Capabilities": s.capabilities
    })
}

fn display_language(code: &str) -> String {
    match code.to_ascii_lowercase().as_str() {
        "eng" | "en" => "English",
        "zho" | "chi" | "zh" => "Chinese",
        "jpn" | "ja" => "Japanese",
        "kor" | "ko" => "Korean",
        "fra" | "fre" | "fr" => "French",
        "deu" | "ger" | "de" => "German",
        "spa" | "es" => "Spanish",
        "ita" | "it" => "Italian",
        "rus" | "ru" => "Russian",
        "por" | "pt" => "Portuguese",
        "ara" | "ar" => "Arabic",
        "hin" | "hi" => "Hindi",
        "tha" | "th" => "Thai",
        "vie" | "vi" => "Vietnamese",
        "swe" | "sv" => "Swedish",
        "nld" | "dut" | "nl" => "Dutch",
        "pol" | "pl" => "Polish",
        "tur" | "tr" => "Turkish",
        "und" => "Unknown",
        other => return other.to_ascii_uppercase(),
    }.to_string()
}

fn display_title_for_stream(stream_type: &str, codec: Option<&str>, language: Option<&str>, title: Option<&str>, width: Option<i64>, height: Option<i64>, channels: Option<i64>) -> String {
    let codec = codec.unwrap_or("unknown").to_ascii_uppercase();
    let mut parts: Vec<String> = Vec::new();
    if let Some(t) = title.filter(|t| !t.trim().is_empty()) { parts.push(t.to_string()); }
    if stream_type == "Video" {
        if let (Some(w), Some(h)) = (width, height) { parts.push(format!("{w}x{h}")); }
        parts.push(codec);
    } else if stream_type == "Audio" {
        if let Some(l) = language.filter(|l| !l.is_empty()) { parts.push(display_language(l)); }
        parts.push(codec);
        if let Some(c) = channels { parts.push(format!("{c}.0")); }
    } else {
        if let Some(l) = language.filter(|l| !l.is_empty()) { parts.push(display_language(l)); }
        parts.push(codec);
    }
    parts.join(" - ")
}

fn stored_stream_dto(s: &StoredStream) -> Value {
    let display_language = s.language.as_deref().map(display_language);
    let display_title = display_title_for_stream(&s.stream_type, s.codec.as_deref(), s.language.as_deref(), s.title.as_deref(), s.width, s.height, s.channels);
    let mut v = json!({
        "Index": s.index,
        "Type": s.stream_type,
        "Codec": s.codec,
        "CodecTag": s.codec_tag,
        "Language": s.language,
        "DisplayLanguage": display_language,
        "Title": s.title,
        "DisplayTitle": display_title,
        "IsDefault": s.is_default,
        "IsForced": s.is_forced,
        "IsExternal": false,
        "Width": s.width,
        "Height": s.height,
        "BitRate": s.bit_rate,
        "Channels": s.channels,
        "SampleRate": s.sample_rate,
        "ChannelLayout": s.channel_layout,
        "Profile": s.profile,
        "Level": s.level,
        "PixelFormat": s.pixel_format,
        "BitDepth": s.bit_depth,
        "RealFrameRate": s.real_frame_rate,
        "AverageFrameRate": s.average_frame_rate,
        "AspectRatio": s.aspect_ratio,
        "VideoRange": if s.stream_type == "Video" { Some("SDR") } else { None },
        "IsTextSubtitleStream": s.stream_type == "Subtitle" && matches!(s.codec.as_deref(), Some("subrip" | "mov_text" | "ass" | "ssa" | "vtt" | "webvtt")),
        "SupportsExternalStream": false
    });
    if s.stream_type == "Video" {
        if let Some(o) = v.as_object_mut() { o.insert("RefFrames".into(), json!(null)); }
    }
    v
}

/// Build the combined media streams list: container tracks (including detected embedded subtitles)
/// plus servable external subtitle sidecars. Embedded tracks are advertised for direct-play demuxers;
/// they intentionally have no DeliveryUrl because this build does not extract them.
pub fn media_streams_dto(item: &StoredItem, token: Option<&str>) -> Vec<Value> {
    let Some(media) = &item.media else { return Vec::new(); };
    let mut streams: Vec<Value> = Vec::new();
    for s in &media.streams {
        if s.stream_type == "Subtitle" && s.codec.is_none() { continue; }
        streams.push(stored_stream_dto(s));
    }
    for sub in &media.subtitles {
        let display_language = sub.language.as_deref().map(display_language);
        let title = sub.title.clone().or_else(|| display_language.clone()).unwrap_or_else(|| format!("External {}", sub.format.to_ascii_uppercase()));
        let codec = match sub.format.as_str() {
            "srt" => "subrip",
            "ass" | "ssa" => "ass",
            "vtt" => "vtt",
            "pgs" | "sup" => "pgs",
            other => other,
        };
        let text = matches!(sub.format.as_str(), "srt" | "ass" | "ssa" | "vtt");
        let delivery = format!("/emby/Videos/{}/{}/Subtitles/{}/Stream.{}", item.id, item.id, sub.index, sub.format);
        let delivery_url = match token {
            Some(t) if !t.is_empty() => format!("{delivery}?api_key={}", encode_url_component(t)),
            _ => delivery,
        };
        let display_title = format!("{} - {} - {}", title, display_language.clone().unwrap_or_else(|| "Unknown".into()), codec.to_ascii_uppercase());
        streams.push(json!({
            "Index": sub.index,
            "Type": "Subtitle",
            "Codec": codec,
            "Language": sub.language,
            "DisplayLanguage": display_language,
            "Title": title,
            "DisplayTitle": display_title,
            "IsDefault": sub.is_default,
            "IsForced": sub.is_forced,
            "IsExternal": true,
            "IsTextSubtitleStream": text,
            "SupportsExternalStream": true,
            "DeliveryMethod": "External",
            "DeliveryUrl": delivery_url,
            "Path": sub.path
        }));
    }
    streams.sort_by_key(|v| v.get("Index").and_then(Value::as_i64).unwrap_or(0));
    streams
}

#[derive(Debug, Clone)]
pub struct MediaSourceOptions {
    pub allow_transcode: bool,
    pub device_id: Option<String>,
    pub play_session_id: Option<String>,
    pub max_bitrate: Option<i64>,
    pub audio_index: Option<i64>,
    pub base_url: String,
}

impl Default for MediaSourceOptions {
    fn default() -> Self {
        Self { allow_transcode: true, device_id: None, play_session_id: None, max_bitrate: None, audio_index: None, base_url: String::new() }
    }
}

pub fn direct_stream_url(item: &StoredItem, token: Option<&str>, device_id: Option<&str>) -> Option<String> {
    let media = item.media.as_ref()?;
    let route = if item.item_type == "Audio" { "Audio" } else { "Videos" };
    let container = media.container.trim_start_matches('.');
    let mut url = format!("/emby/{route}/{}/stream.{}?static=true&MediaSourceId={}", item.id, container, item.id);
    if let Some(d) = device_id.filter(|d| !d.is_empty()) { url.push_str(&format!("&DeviceId={}", encode_url_component(d))); }
    if let Some(t) = token.filter(|t| !t.is_empty()) { url.push_str(&format!("&api_key={}", encode_url_component(t))); }
    Some(url)
}

/// Build a MediaSourceInfo. Transcoding is only advertised for video when ffmpeg is available and enabled.
pub fn media_source_dto(state: &AppState, item: &StoredItem, token: Option<&str>, opts: &MediaSourceOptions) -> Option<Value> {
    let media = item.media.as_ref()?;
    let streams = media_streams_dto(item, token);
    let default_audio = media.default_audio_stream_index();
    let default_sub = media.subtitles.iter().find(|s| s.is_default).map(|s| s.index);
    let direct_url = direct_stream_url(item, token, opts.device_id.as_deref());
    let remote = media.link_id.is_some();
    // Link-backed sources keep the Lumen stream route (which relays bytes); no upstream URL or credential is returned.
    let v = json!({
        "Id": item.id,
        "Path": if remote { direct_url.clone().unwrap_or_default() } else { crate::util::clean_path(std::path::Path::new(&media.path)) },
        "Protocol": if remote { "Http" } else { "File" },
        "Type": "Default",
        "Container": media.container,
        "Size": if remote && media.size_bytes <= 0 { Value::Null } else { json!(media.size_bytes) },
        "Name": item.name,
        "SortName": item.sort_name,
        "RunTimeTicks": if item.runtime_ticks.unwrap_or(0) > 0 { item.runtime_ticks } else if media.duration_ticks > 0 { Some(media.duration_ticks) } else { None },
        "Bitrate": media.bitrate,
        "MediaStreams": streams,
        "DefaultAudioStreamIndex": default_audio,
        "DefaultSubtitleStreamIndex": default_sub,
        "SupportsDirectPlay": true,
        "SupportsDirectStream": true,
        "SupportsTranscoding": false,
        "DirectStreamUrl": direct_url,
        "AddApiKeyToDirectStreamUrl": false,
        "IsRemote": remote,
        "HasMixedProtocols": false,
        "ReadAtNativeFramerate": false,
        "ItemId": item.id,
        "ServerId": state.server_id,
        "BufferMs": 0,
        "Chapters": [],
        "Formats": [],
        "RequiredHttpHeaders": {}
    });
    Some(v)
}

fn image_maps(images: &[ImageRef]) -> (Map<String, Value>, Vec<String>) {
    let mut sorted: Vec<&ImageRef> = images.iter().collect();
    sorted.sort_by_key(|i| (i.image_type.clone(), i.index));
    let mut tags = Map::new();
    let mut backdrops = Vec::new();
    for img in sorted {
        if img.image_type == "Backdrop" { backdrops.push(img.tag.clone()); }
        tags.entry(img.image_type.clone()).or_insert_with(|| json!(img.tag));
    }
    (tags, backdrops)
}

fn item_dto_inner(state: &AppState, item: &StoredItem, user_data: Option<&UserItemData>, user_id: Option<&str>, token: Option<&str>) -> Value {
    let media = item.media.as_ref();
    let runtime = item.runtime_ticks.or_else(|| media.map(|m| m.duration_ticks)).filter(|r| *r > 0);
    let etag = item.etag.clone().unwrap_or_else(|| stable_id(&["etag", &item.id, &item.date_modified.to_string()]));

    // Episodes inherit artwork from their series when they do not have their own.
    let mut inherited_images: Vec<ImageRef> = Vec::new();
    let mut parent_backdrop_id: Option<String> = None;
    let mut series_primary_tag: Option<String> = None;
    if item.item_type == "Episode" {
        if let Some(series_id) = &item.series_id {
            if let Ok(Some(series)) = state.db.get_item(series_id) {
                if let Some(tag) = series.primary_image_tag() { series_primary_tag = Some(tag.to_string()); }
                if !series.images.is_empty() {
                    if item.images.iter().all(|i| i.image_type != "Primary") || item.images.iter().all(|i| i.image_type != "Backdrop") {
                        parent_backdrop_id = Some(series.id.clone());
                    }
                    inherited_images = series.images.clone();
                }
            }
        }
    }
    let mut effective_images = item.images.clone();
    if !inherited_images.is_empty() {
        for img in inherited_images {
            let have = effective_images.iter().any(|i| i.image_type == img.image_type && i.index == img.index);
            if !have { effective_images.push(img); }
        }
    }
    let (image_tags, backdrop_tags) = image_maps(&effective_images);
    let has_primary = image_tags.contains_key("Primary");
    let aspect = if has_primary {
        Some(if matches!(item.item_type.as_str(), "Audio" | "MusicAlbum" | "MusicArtist") { 1.0 } else { 0.6666666666666666 })
    } else { None };
    let tags: Vec<String> = item.taglines.clone().into_iter().chain(if item.taglines.is_empty() { item.tagline.clone().into_iter().collect() } else { Vec::new() }).collect();

    let media_sources = media.and_then(|_| {
        let opts = MediaSourceOptions::default();
        media_source_dto(state, item, token, &opts)
    });
    let media_streams = media_streams_dto(item, token);
    let has_subtitles = media_streams.iter().any(|s| s.get("Type").and_then(Value::as_str) == Some("Subtitle"));
    let can_download = media.is_some();

    let mut dto = json!({
        "Id": item.id,
        "Name": item.name,
        "ServerId": state.server_id,
        "Etag": etag,
        "Type": item.item_type,
        "MediaType": item.media_type,
        "IsFolder": item.is_folder,
        "ParentId": item.parent_id,
        "Overview": item.overview,
        "ProductionYear": item.production_year,
        "PremiereDate": item.premiere_date,
        "RunTimeTicks": runtime,
        "CommunityRating": item.community_rating,
        "OfficialRating": item.official_rating,
        "Tagline": item.tagline,
        "Taglines": tags,
        "Genres": item.genres,
        "GenreItems": item.genres.iter().map(|g| json!({"Name": g, "Id": stable_id(&["genre", &g.to_lowercase()])})).collect::<Vec<_>>(),
        "Studios": item.studios.iter().map(|s| json!({"Name": s, "Id": stable_id(&["studio", &s.to_lowercase()])})).collect::<Vec<_>>(),
        "People": item.people.iter().map(|p| json!({"Name": p.name, "Id": p.id, "Role": p.role, "Type": p.person_type})).collect::<Vec<_>>(),
        "ProviderIds": item.provider_ids.iter().filter(|(k, _)| !k.starts_with('_')).map(|(k, v)| (k.clone(), json!(v))).collect::<Map<String, Value>>(),
        "Path": item.path.as_deref().map(|p| crate::util::clean_path(std::path::Path::new(p))),
        "Container": item.container,
        "SortName": item.sort_name,
        "OriginalTitle": item.original_title,
        "Tags": item.tags,
        "SeriesName": item.series_name,
        "SeriesId": item.series_id,
        "SeasonId": item.season_id,
        "SeasonName": item.season_name,
        "IndexNumber": item.index_number,
        "ParentIndexNumber": item.parent_index_number,
        "Album": item.album_name,
        "AlbumId": item.album_id,
        "AlbumArtist": item.artists.first(),
        "Artists": item.artists,
        "ArtistItems": item.artists.iter().map(|a| json!({"Name": a, "Id": stable_id(&["artist", &item.library_id, &a.to_lowercase()])})).collect::<Vec<_>>(),
        "AlbumArtists": item.artists.iter().map(|a| json!({"Name": a, "Id": stable_id(&["artist", &item.library_id, &a.to_lowercase()])})).collect::<Vec<_>>(),
        "ImageTags": Value::Object(image_tags),
        "BackdropImageTags": backdrop_tags,
        "PrimaryImageAspectRatio": aspect,
        "SeriesPrimaryImageTag": series_primary_tag,
        "ParentBackdropItemId": parent_backdrop_id,
        "ParentBackdropImageTags": if parent_backdrop_id.is_some() { json!(backdrop_tags) } else { Value::Null },
        "DateCreated": format_iso8601(item.date_created),
        "LocationType": if media.and_then(|m| m.link_id.as_ref()).is_some() { "Remote" } else if media.is_some() { "FileSystem" } else { "Virtual" },
        "MediaSources": media_sources.clone().map(|s| vec![s]).unwrap_or_default(),
        "MediaStreams": media_streams,
        "HasSubtitles": has_subtitles,
        "SupportsResume": media.is_some(),
        "PartCount": if media.is_some() { 1 } else { 0 },
        "SpecialFeatureCount": 0,
        "Chapters": [],
        "RemoteTrailers": [],
        "PlayAccess": "Full",
        "CanDownload": can_download,
        "CanDelete": false,
        "PresentationUniqueKey": item.id
    });
    if let Some(uid) = user_id {
        let default = UserItemData::default();
        let data = user_data.unwrap_or(&default);
        if let Some(obj) = dto.as_object_mut() {
            obj.insert("UserData".into(), user_item_data_dto(data, runtime, Some(&item.id)));
            if item.item_type == "Series" {
                // Calculate unplayed episode count for series cards when cheap to do so.
                let q = ItemQuery { parent_id: Some(item.id.clone()), recursive: true, include_types: vec!["Episode".into()], is_played: Some(false), user_id: Some(uid.to_string()), limit: 1, ..Default::default() };
                if let Ok((_, count)) = state.db.query_items(&q) {
                    if let Some(ud) = obj.get_mut("UserData").and_then(Value::as_object_mut) { ud.insert("UnplayedItemCount".into(), json!(count)); }
                }
            }
        }
    }
    dto
}

pub fn item_dto(state: &AppState, item: &StoredItem, user_id: Option<&str>, token: Option<&str>) -> Value {
    let data = match user_id {
        Some(uid) => state.db.get_user_item_data(uid, &item.id).ok(),
        None => None,
    };
    item_dto_inner(state, item, data.as_ref(), user_id, token)
}

pub fn items_dto(state: &AppState, items: &[StoredItem], user_id: Option<&str>, token: Option<&str>) -> Vec<Value> {
    let data_map = match user_id {
        Some(uid) => state.db.user_data_map(uid).unwrap_or_default(),
        None => Default::default(),
    };
    items.iter().map(|it| item_dto_inner(state, it, data_map.get(&it.id), user_id, token)).collect()
}

pub fn query_result_dto(items: Vec<Value>, total: usize) -> Value {
    json!({ "Items": items, "TotalRecordCount": total, "StartIndex": 0 })
}

pub fn library_view_dto(state: &AppState, library: &Library) -> Value {
    json!({
        "Id": library.id,
        "Name": library.name,
        "ServerId": state.server_id,
        "Etag": stable_id(&["library-etag", &library.id, &library.name]),
        "Type": "CollectionFolder",
        "CollectionType": library.collection_type,
        "IsFolder": true,
        "ImageTags": {},
        "BackdropImageTags": [],
        "ChildCount": state.db.library_counts().ok().and_then(|m| m.get(&library.id).copied()).unwrap_or(0),
        "DateCreated": format_iso8601(library.created_at),
        "MediaType": Value::Null,
        "LocationType": "Virtual"
    })
}
