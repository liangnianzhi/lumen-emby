use crate::error::{AppError, AppResult};
use crate::models::*;
use crate::nfo::{parse_nfo, NfoMetadata};
use crate::probe::analyze_media;
use crate::state::AppState;
use crate::timeutil::{now_unix, TICKS_PER_SECOND, unix_from_metadata};
use crate::util::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanSummary {
    pub library_id: String,
    pub library_name: String,
    pub item_count: usize,
    pub removed_count: usize,
    pub media_files: usize,
    pub duration_ms: u128,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone)]
struct CollectedFile {
    path: PathBuf,
    rel: PathBuf,
    ext: String,
    size: i64,
    modified: i64,
}

fn should_skip_dir(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    name.starts_with('.') || name.starts_with('$') || matches!(lower.as_str(), "@eadir" | "#recycle" | "lost+found" | "system volume information" | "node_modules")
}

fn collect_dir(root: &Path, dir: &Path, depth: usize, out: &mut Vec<CollectedFile>) {
    if depth > 32 {
        return;
    }
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) => {
            log::warn!("cannot read directory {}: {e}", dir.display());
            return;
        }
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let meta = match std::fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(_) => continue,
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            if !should_skip_dir(&name) {
                collect_dir(root, &path, depth + 1, out);
            }
        } else if meta.is_file() {
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            let rel = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
            out.push(CollectedFile {
                path,
                rel,
                ext,
                size: meta.len() as i64,
                modified: unix_from_metadata(&meta),
            });
        }
    }
}

fn collect_all(library: &Library, warnings: &mut Vec<String>) -> Vec<CollectedFile> {
    let mut files = Vec::new();
    for raw in &library.paths {
        let configured = PathBuf::from(raw);
        let root = match std::fs::canonicalize(&configured) {
            Ok(r) => r,
            Err(e) => {
                let msg = format!("Library path unavailable: {} ({e})", configured.display());
                log::warn!("{msg}");
                if !warnings.iter().any(|w| w == &msg) {
                    warnings.push(msg);
                }
                continue;
            }
        };
        if !root.is_dir() {
            let msg = format!("Library path is not a directory: {}", root.display());
            warnings.push(msg);
            continue;
        }
        collect_dir(&root, &root, 0, &mut files);
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files
}

fn clean_stem(stem: &str) -> String {
    let replaced = stem.replace(['.', '_'], " ");
    replaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Derive a human title and a likely release year from a filename stem.
pub fn title_and_year_from_stem(stem: &str) -> (String, Option<i64>) {
    let cleaned = clean_stem(stem);
    let tokens: Vec<&str> = cleaned.split_whitespace().collect();
    let mut year: Option<i64> = None;
    let mut keep: Vec<&str> = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        let trimmed = token.trim_matches(|c: char| c == '(' || c == ')' || c == '[' || c == ']');
        let candidate = trimmed.parse::<i64>().ok().filter(|y| (1900..=2100).contains(y));
        // A leading number belongs to the title (e.g. "2001 A Space Odyssey" or "1917 (2019)").
        if candidate.is_some() && year.is_none() && tokens.len() > 1 && index > 0 {
            year = candidate;
        } else {
            keep.push(token);
        }
    }
    let mut title = keep.join(" ").trim().to_string();
    if title.is_empty() {
        title = cleaned;
    }
    if title.is_empty() {
        title = "Untitled".to_string();
    }
    (title, year)
}

fn read_nfo(path: &Path) -> Option<NfoMetadata> {
    if !path.is_file() {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    parse_nfo(&text, path.parent().unwrap_or_else(|| Path::new(".")))
}

fn apply_metadata(item: &mut StoredItem, nfo: &NfoMetadata) {
    if let Some(v) = &nfo.overview { item.overview = Some(v.clone()); }
    if let Some(v) = nfo.community_rating { item.community_rating = Some(v); }
    if let Some(v) = &nfo.official_rating { item.official_rating = Some(v.clone()); }
    if let Some(v) = &nfo.tagline {
        item.tagline = Some(v.clone());
        item.taglines = vec![v.clone()];
    }
    if !nfo.genres.is_empty() { item.genres = nfo.genres.clone(); }
    if !nfo.studios.is_empty() { item.studios = nfo.studios.clone(); }
    if !nfo.tags.is_empty() { item.tags = nfo.tags.clone(); }
    if !nfo.people.is_empty() { item.people = nfo.people.clone(); }
    for (k, v) in &nfo.provider_ids {
        if !k.starts_with('_') {
            item.provider_ids.insert(k.clone(), v.clone());
        }
    }
}

fn is_image_ext(ext: &str) -> bool {
    matches!(ext, "jpg" | "jpeg" | "png" | "webp" | "gif" | "avif")
}

fn add_image(images: &mut Vec<ImageRef>, seen: &mut HashSet<String>, kind: &str, path: &Path) {
    if !path.is_file() {
        return;
    }
    let key = path.to_string_lossy().to_string();
    if !seen.insert(key.clone()) {
        return;
    }
    let index = images.iter().filter(|i| i.image_type == kind).count() as i64;
    images.push(ImageRef { image_type: kind.to_string(), index, path: key, tag: file_etag(path) });
}

/// Collect conventional artwork from a directory. When allow_generic is true, names such as
/// poster.jpg / folder.jpg / fanart.jpg apply to the folder's single main item (series, album, movie).
fn add_dir_images(images: &mut Vec<ImageRef>, seen: &mut HashSet<String>, dir: &Path, stem: Option<&str>, allow_generic: bool) {
    let Ok(entries) = std::fs::read_dir(dir) else { return; };
    let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
    files.sort();
    let stem_lower = stem.map(|s| s.to_ascii_lowercase());
    for path in files {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue; };
        let lower = name.to_ascii_lowercase();
        let ext = lower.rsplit('.').next().unwrap_or("").to_string();
        if !is_image_ext(&ext) { continue; }
        let base = lower.rsplit_once('.').map(|(b, _)| b).unwrap_or(&lower);
        let mut kind: Option<&str> = None;
        if let Some(stem_l) = &stem_lower {
            if let Some(rest) = base.strip_prefix(stem_l) {
                if rest.starts_with('-') || rest.starts_with('.') {
                    let rest = rest.trim_start_matches(['-', '.']);
                    kind = match rest {
                        "poster" | "cover" | "thumb" | "still" | "primary" => Some("Primary"),
                        "fanart" | "backdrop" | "background" => Some("Backdrop"),
                        "banner" => Some("Banner"),
                        "logo" | "clearlogo" => Some("Logo"),
                        "landscape" => Some("Thumb"),
                        _ => None,
                    };
                }
            }
        }
        if kind.is_none() && allow_generic {
            kind = match base {
                "poster" | "folder" | "cover" | "movie" | "default" | "poster-default" => Some("Primary"),
                "fanart" | "backdrop" | "background" | "fanart1" => Some("Backdrop"),
                "banner" => Some("Banner"),
                "logo" | "clearlogo" => Some("Logo"),
                "landscape" => Some("Thumb"),
                _ => None,
            };
        }
        if let Some(kind) = kind {
            add_image(images, seen, kind, &path);
        }
    }
}

fn add_nfo_images(images: &mut Vec<ImageRef>, seen: &mut HashSet<String>, nfo: &NfoMetadata) {
    for (kind, path) in &nfo.images {
        add_image(images, seen, kind, Path::new(path));
    }
}

fn map_language(token: &str) -> Option<&'static str> {
    match token.to_ascii_lowercase().as_str() {
        "en" | "eng" | "english" => Some("eng"),
        "zh" | "zho" | "chi" | "chs" | "cht" | "cn" | "chinese" | "zh-cn" | "zh-hans" | "zh-hant" | "zh-tw" | "zh-hk" | "chs&eng" | "cht&eng" => Some("zho"),
        "ja" | "jpn" | "japanese" => Some("jpn"),
        "ko" | "kor" | "korean" => Some("kor"),
        "fr" | "fra" | "fre" | "french" => Some("fra"),
        "de" | "deu" | "ger" | "german" => Some("deu"),
        "es" | "spa" | "spanish" => Some("spa"),
        "it" | "ita" | "italian" => Some("ita"),
        "ru" | "rus" | "russian" => Some("rus"),
        "pt" | "por" | "portuguese" => Some("por"),
        "ar" | "ara" | "arabic" => Some("ara"),
        "hi" | "hin" | "hindi" => Some("hin"),
        "th" | "tha" | "thai" => Some("tha"),
        "vi" | "vie" | "vietnamese" => Some("vie"),
        "sv" | "swe" | "swedish" => Some("swe"),
        "nl" | "nld" | "dut" | "dutch" => Some("nld"),
        "pl" | "pol" | "polish" => Some("pol"),
        "tr" | "tur" | "turkish" => Some("tur"),
        _ => None,
    }
}

fn attach_subtitles(media: &mut MediaFile, video: &CollectedFile, all_files: &[CollectedFile]) {
    let video_dir = video.path.parent();
    let video_stem = video.path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    if video_stem.is_empty() { return; }
    let mut next_index = media.streams.iter().map(|s| s.index).max().map(|i| i + 1).unwrap_or(0);
    let mut tracks: Vec<SubtitleTrack> = Vec::new();
    for candidate in all_files.iter().filter(|f| f.path.parent() == video_dir && is_subtitle_extension(&f.ext)) {
        let Some(stem) = candidate.path.file_stem().and_then(|s| s.to_str()) else { continue; };
        if !stem.starts_with(video_stem) { continue; }
        let rest = &stem[video_stem.len()..];
        if !rest.is_empty() && !rest.starts_with('.') && !rest.starts_with('_') && !rest.starts_with('-') { continue; }
        let suffix = rest.trim_start_matches(['.', '_', '-']);
        let tokens: Vec<&str> = suffix.split(['.', '_', '-']).filter(|t| !t.is_empty()).collect();
        let mut language = None;
        let mut forced = false;
        let mut flags_only = true;
        for token in &tokens {
            let lower = token.to_ascii_lowercase();
            if lower == "forced" || lower == "foreign" { forced = true; }
            else if lower == "default" || lower == "sdh" || lower == "cc" || lower == "hi" { /* flags */ }
            else if let Some(lang) = map_language(token) { language = Some(lang.to_string()); }
            else { flags_only = false; }
        }
        if tokens.is_empty() { flags_only = true; }
        let _ = flags_only;
        tracks.push(SubtitleTrack {
            index: next_index,
            path: crate::util::clean_path(&candidate.path),
            format: candidate.ext.clone(),
            language,
            title: if suffix.is_empty() { None } else { Some(suffix.replace(['.', '_'], " ")) },
            is_default: false,
            is_forced: forced,
            etag: file_etag(&candidate.path),
        });
        next_index += 1;
    }
    if let Some(first) = tracks.first_mut() {
        first.is_default = true;
    }
    media.subtitles = tracks;
}

/// Parse SxxEyy, SxEy or NxNN patterns from an episode filename stem.
pub fn parse_episode_code(stem: &str) -> Option<(i64, i64)> {
    let chars: Vec<char> = stem.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if (c == 'S' || c == 's') && (i == 0 || !chars[i - 1].is_ascii_alphanumeric()) {
            let mut j = i + 1;
            let start = j;
            while j < chars.len() && chars[j].is_ascii_digit() { j += 1; }
            if j > start {
                let season: i64 = chars[start..j].iter().collect::<String>().parse().ok()?;
                while j < chars.len() && matches!(chars[j], ' ' | '.' | '_' | '-') { j += 1; }
                if j < chars.len() && matches!(chars[j], 'E' | 'e') {
                    let start2 = j + 1;
                    let mut k = start2;
                    while k < chars.len() && chars[k].is_ascii_digit() { k += 1; }
                    if k > start2 {
                        let episode: i64 = chars[start2..k].iter().collect::<String>().parse().ok()?;
                        if season <= 999 && episode <= 9999 {
                            return Some((season, episode));
                        }
                    }
                }
            }
        }
        if c.is_ascii_digit() && (i == 0 || !chars[i - 1].is_ascii_alphanumeric()) {
            let mut j = i;
            while j < chars.len() && chars[j].is_ascii_digit() { j += 1; }
            if j < chars.len() && matches!(chars[j], 'x' | 'X') {
                let season: i64 = chars[i..j].iter().collect::<String>().parse().ok()?;
                let start2 = j + 1;
                let mut k = start2;
                while k < chars.len() && chars[k].is_ascii_digit() { k += 1; }
                if k > start2 {
                    let episode: i64 = chars[start2..k].iter().collect::<String>().parse().ok()?;
                    if season >= 0 && season <= 100 && episode <= 9999 {
                        return Some((season, episode));
                    }
                }
            }
        }
        i += 1;
    }
    None
}

fn format_season_name(n: i64) -> String {
    if n == 0 { "Specials".to_string() } else { format!("Season {n}") }
}

async fn scan_movies(library: &Library, files: &[CollectedFile], ffprobe: Option<&Path>) -> (Vec<StoredItem>, usize) {
    let mut items = Vec::new();
    let mut media_files = 0usize;
    for file in files.iter().filter(|f| is_video_extension(&f.ext)) {
        media_files += 1;
        let path_str = file.path.to_string_lossy().to_string();
        let dir = file.path.parent().unwrap_or_else(|| Path::new("."));
        let stem = file.path.file_stem().and_then(|s| s.to_str()).unwrap_or("video");
        let nfo = read_nfo(&dir.join(format!("{stem}.nfo"))).or_else(|| read_nfo(&dir.join("movie.nfo")));
        let (fallback_title, fallback_year) = title_and_year_from_stem(stem);
        let id = stable_id(&["movie", &library.id, &path_str]);
        let mut item = StoredItem::new(id, library.id.clone(), "Movie", &fallback_title);
        item.parent_id = Some(library.id.clone());
        item.media_type = Some("Video".to_string());
        item.container = Some(file.ext.clone());
        item.path = Some(path_str.clone());
        item.size_bytes = file.size;
        item.date_created = file.modified;
        item.date_modified = file.modified;
        item.production_year = fallback_year;
        let mut seen_images = HashSet::new();
        if let Some(nfo) = &nfo {
            if let Some(title) = &nfo.title { item.name = title.clone(); }
            if let Some(title) = &nfo.original_title { item.original_title = Some(title.clone()); }
            if let Some(year) = nfo.year { item.production_year = Some(year); }
            if let Some(date) = &nfo.premiere_date { item.premiere_date = Some(date.clone()); }
            apply_metadata(&mut item, nfo);
            add_nfo_images(&mut item.images, &mut seen_images, nfo);
        }
        item.sort_name = nfo.as_ref().and_then(|n| n.sort_title.clone()).unwrap_or_else(|| sort_name(&item.name));
        let etag = file_etag(&file.path);
        let mut media = analyze_media(&file.path, ffprobe, &etag).await;
        attach_subtitles(&mut media, file, files);
        item.runtime_ticks = nfo.as_ref().and_then(|n| n.runtime_ticks()).or_else(|| if media.duration_ticks > 0 { Some(media.duration_ticks) } else { None });
        item.etag = Some(etag);
        add_dir_images(&mut item.images, &mut seen_images, dir, Some(stem), true);
        item.media = Some(media);
        items.push(item);
    }
    (items, media_files)
}

async fn scan_tv(library: &Library, files: &[CollectedFile], ffprobe: Option<&Path>) -> (Vec<StoredItem>, usize) {
    let mut season_map: BTreeMap<String, StoredItem> = BTreeMap::new();
    let mut episodes: Vec<StoredItem> = Vec::new();
    let mut media_files = 0usize;
    // Cache of show metadata keyed by show directory.
    let mut show_cache: HashMap<PathBuf, (StoredItem, NfoMetadata)> = HashMap::new();

    for file in files.iter().filter(|f| is_video_extension(&f.ext)) {
        let Some((season_num, episode_num)) = parse_episode_code(file.path.file_stem().and_then(|s| s.to_str()).unwrap_or("")) else { continue; };
        media_files += 1;
        let dir = file.path.parent().unwrap_or_else(|| Path::new("."));
        let mut comps = file.rel.components();
        let show_dir = match comps.next() {
            Some(first) if file.rel.components().count() > 1 => dir.ancestors().find(|a| a.file_name() == Some(first.as_os_str())).map(Path::to_path_buf).unwrap_or_else(|| dir.to_path_buf()),
            _ => dir.to_path_buf(),
        };
        let show_key = show_dir.to_string_lossy().to_string();
        if !show_cache.contains_key(&show_dir) {
            let show_nfo = read_nfo(&show_dir.join("tvshow.nfo"));
            let (dir_title, dir_year) = title_and_year_from_stem(show_dir.file_name().and_then(|s| s.to_str()).unwrap_or("TV Show"));
            let title = show_nfo.as_ref().and_then(|n| n.title.clone()).unwrap_or(dir_title);
            let series_id = stable_id(&["series", &library.id, &show_key]);
            let mut series = StoredItem::new(series_id.clone(), library.id.clone(), "Series", &title);
            series.parent_id = Some(library.id.clone());
            series.is_folder = true;
            series.production_year = dir_year;
            let mut seen = HashSet::new();
            if let Some(nfo) = &show_nfo {
                if let Some(y) = nfo.year { series.production_year = Some(y); }
                if let Some(d) = &nfo.premiere_date { series.premiere_date = Some(d.clone()); }
                apply_metadata(&mut series, nfo);
                add_nfo_images(&mut series.images, &mut seen, nfo);
            }
            series.sort_name = show_nfo.as_ref().and_then(|n| n.sort_title.clone()).unwrap_or_else(|| sort_name(&series.name));
            add_dir_images(&mut series.images, &mut seen, &show_dir, None, true);
            let meta = show_nfo.unwrap_or_default();
            show_cache.insert(show_dir.clone(), (series, meta));
        }
        let (series, _) = show_cache.get(&show_dir).expect("series inserted above");
        let series_id = series.id.clone();
        let series_name = series.name.clone();
        let season_id = stable_id(&["season", &library.id, &series_id, &season_num.to_string()]);
        let season_name = format_season_name(season_num);
        season_map.entry(season_id.clone()).or_insert_with(|| {
            let mut s = StoredItem::new(season_id.clone(), library.id.clone(), "Season", &season_name);
            s.parent_id = Some(series_id.clone());
            s.series_id = Some(series_id.clone());
            s.series_name = Some(series_name.clone());
            s.index_number = Some(season_num);
            s.is_folder = true;
            s.images = series.images.clone();
            s
        });

        let path_str = file.path.to_string_lossy().to_string();
        let stem = file.path.file_stem().and_then(|s| s.to_str()).unwrap_or("episode");
        let ep_nfo = read_nfo(&dir.join(format!("{stem}.nfo")));
        let fallback_title = if stem.trim().is_empty() { format!("Episode {episode_num}") } else { clean_stem(stem) };
        let id = stable_id(&["episode", &library.id, &path_str]);
        let mut ep = StoredItem::new(id, library.id.clone(), "Episode", &fallback_title);
        ep.parent_id = Some(season_id.clone());
        ep.series_id = Some(series_id.clone());
        ep.series_name = Some(series_name.clone());
        ep.season_id = Some(season_id.clone());
        ep.season_name = Some(season_name.clone());
        ep.index_number = Some(episode_num);
        ep.parent_index_number = Some(season_num);
        ep.media_type = Some("Video".to_string());
        ep.container = Some(file.ext.clone());
        ep.path = Some(path_str.clone());
        ep.size_bytes = file.size;
        ep.date_created = file.modified;
        ep.date_modified = file.modified;
        let mut seen_images = HashSet::new();
        if let Some(nfo) = &ep_nfo {
            if let Some(title) = &nfo.title { ep.name = title.clone(); }
            if let Some(y) = nfo.year { ep.production_year = Some(y); }
            if let Some(d) = &nfo.premiere_date { ep.premiere_date = Some(d.clone()); }
            apply_metadata(&mut ep, nfo);
            add_nfo_images(&mut ep.images, &mut seen_images, nfo);
        }
        ep.sort_name = ep_nfo.as_ref().and_then(|n| n.sort_title.clone()).unwrap_or_else(|| sort_name(&ep.name));
        let etag = file_etag(&file.path);
        let mut media = analyze_media(&file.path, ffprobe, &etag).await;
        attach_subtitles(&mut media, file, files);
        ep.runtime_ticks = ep_nfo.as_ref().and_then(|n| n.runtime_ticks()).or_else(|| if media.duration_ticks > 0 { Some(media.duration_ticks) } else { None });
        ep.etag = Some(etag);
        add_dir_images(&mut ep.images, &mut seen_images, dir, Some(stem), false);
        ep.media = Some(media);
        episodes.push(ep);
    }
    // Only emit shows/seasons that actually have at least one episode.
    let mut active_series: HashSet<String> = HashSet::new();
    let mut active_seasons: HashSet<String> = HashSet::new();
    for ep in &episodes {
        if let Some(s) = &ep.series_id { active_series.insert(s.clone()); }
        if let Some(s) = &ep.season_id { active_seasons.insert(s.clone()); }
    }
    let mut items: Vec<StoredItem> = Vec::new();
    for (_, series) in show_cache {
        if active_series.contains(&series.0.id) { items.push(series.0); }
    }
    for (id, season) in season_map {
        if active_seasons.contains(&id) { items.push(season); }
    }
    items.extend(episodes);
    (items, media_files)
}

fn leading_track_number(stem: &str) -> Option<i64> {
    let digits: String = stem.trim_start().chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() || digits.len() > 3 { return None; }
    digits.parse().ok()
}

async fn scan_music(library: &Library, files: &[CollectedFile], ffprobe: Option<&Path>) -> (Vec<StoredItem>, usize) {
    let mut artists: BTreeMap<String, StoredItem> = BTreeMap::new();
    let mut albums: BTreeMap<String, StoredItem> = BTreeMap::new();
    let mut tracks: Vec<StoredItem> = Vec::new();
    let mut media_files = 0usize;
    for file in files.iter().filter(|f| is_audio_extension(&f.ext)) {
        media_files += 1;
        let dir = file.path.parent().unwrap_or_else(|| Path::new("."));
        let album_nfo = read_nfo(&dir.join("album.nfo"));
        let stem = file.path.file_stem().and_then(|s| s.to_str()).unwrap_or("track");
        let track_nfo = read_nfo(&dir.join(format!("{stem}.nfo")));
        let (dir_title, dir_year) = title_and_year_from_stem(dir.file_name().and_then(|s| s.to_str()).unwrap_or("Unknown Album"));
        let album_title = album_nfo.as_ref().and_then(|n| n.title.clone()).unwrap_or(dir_title);
        let album_key = dir.to_string_lossy().to_string();
        let album_id = stable_id(&["album", &library.id, &album_key]);
        // Artist name: prefer tags, otherwise use the parent folder when it is below the library root.
        let parent_dir = dir.parent();
        let derived_artist = parent_dir
            .filter(|p| !library.paths.iter().any(|raw| std::fs::canonicalize(raw).map(|c| c == **p).unwrap_or(false)))
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .map(clean_stem)
            .filter(|s| !s.is_empty());
        let artist_name = album_nfo
            .as_ref()
            .and_then(|n| n.provider_ids.get("_artist").cloned())
            .or_else(|| derived_artist)
            .unwrap_or_else(|| "Unknown Artist".to_string());
        let artist_id = stable_id(&["artist", &library.id, &artist_name.to_lowercase()]);
        let artist_dir = parent_dir.filter(|p| !library.paths.iter().any(|raw| std::fs::canonicalize(raw).map(|c| c == **p).unwrap_or(false))).unwrap_or(dir);
        artists.entry(artist_id.clone()).or_insert_with(|| {
            let artist_nfo = read_nfo(&artist_dir.join("artist.nfo"));
            let mut artist = StoredItem::new(artist_id.clone(), library.id.clone(), "MusicArtist", &artist_name);
            artist.parent_id = Some(library.id.clone());
            artist.is_folder = true;
            if let Some(nfo) = &artist_nfo {
                if let Some(t) = &nfo.title { artist.name = t.clone(); }
                apply_metadata(&mut artist, nfo);
            }
            artist.sort_name = artist_nfo.as_ref().and_then(|n| n.sort_title.clone()).unwrap_or_else(|| sort_name(&artist.name));
            let mut seen = HashSet::new();
            if let Some(nfo) = &artist_nfo { add_nfo_images(&mut artist.images, &mut seen, nfo); }
            add_dir_images(&mut artist.images, &mut seen, &artist_dir, None, true);
            artist
        });
        if !albums.contains_key(&album_id) {
            let mut album = StoredItem::new(album_id.clone(), library.id.clone(), "MusicAlbum", &album_title);
            album.parent_id = Some(artist_id.clone());
            album.album_id = Some(album_id.clone());
            album.album_name = Some(album_title.clone());
            album.artists = vec![artist_name.clone()];
            album.series_name = Some(artist_name.clone());
            album.is_folder = true;
            album.production_year = dir_year;
            let mut seen = HashSet::new();
            if let Some(nfo) = &album_nfo {
                if let Some(y) = nfo.year { album.production_year = Some(y); }
                if let Some(d) = &nfo.premiere_date { album.premiere_date = Some(d.clone()); }
                apply_metadata(&mut album, nfo);
                add_nfo_images(&mut album.images, &mut seen, nfo);
            }
            album.sort_name = album_nfo.as_ref().and_then(|n| n.sort_title.clone()).unwrap_or_else(|| sort_name(&album.name));
            add_dir_images(&mut album.images, &mut seen, dir, None, true);
            albums.insert(album_id.clone(), album);
        }
        let album = albums.get(&album_id).expect("album inserted above");
        let album_name = album.name.clone();
        let album_images = album.images.clone();
        let album_genres = album.genres.clone();
        let album_year = album.production_year;
        let path_str = file.path.to_string_lossy().to_string();
        let (fallback_title, _) = title_and_year_from_stem(stem);
        let id = stable_id(&["audio", &library.id, &path_str]);
        let mut track = StoredItem::new(id, library.id.clone(), "Audio", &fallback_title);
        track.parent_id = Some(album_id.clone());
        track.album_id = Some(album_id.clone());
        track.album_name = Some(album_name);
        track.artists = vec![artist_name.clone()];
        track.series_name = Some(artist_name.clone());
        track.index_number = track_nfo.as_ref().and_then(|n| n.track_number).or_else(|| leading_track_number(stem));
        track.parent_index_number = track_nfo.as_ref().and_then(|n| n.disc_number);
        track.production_year = album_year;
        track.media_type = Some("Audio".to_string());
        track.container = Some(file.ext.clone());
        track.path = Some(path_str.clone());
        track.size_bytes = file.size;
        track.date_created = file.modified;
        track.date_modified = file.modified;
        track.genres = album_genres;
        track.images = album_images;
        let mut seen = HashSet::new();
        if let Some(nfo) = &track_nfo {
            if let Some(title) = &nfo.title { track.name = title.clone(); }
            apply_metadata(&mut track, nfo);
            add_nfo_images(&mut track.images, &mut seen, nfo);
        }
        track.sort_name = track_nfo.as_ref().and_then(|n| n.sort_title.clone()).unwrap_or_else(|| sort_name(&track.name));
        let etag = file_etag(&file.path);
        let media = analyze_media(&file.path, ffprobe, &etag).await;
        track.runtime_ticks = if media.duration_ticks > 0 { Some(media.duration_ticks) } else { track_nfo.as_ref().and_then(|n| n.runtime_ticks()) };
        track.etag = Some(etag);
        track.media = Some(media);
        tracks.push(track);
    }
    let mut items: Vec<StoredItem> = Vec::new();
    items.extend(artists.into_values());
    items.extend(albums.into_values());
    items.extend(tracks);
    (items, media_files)
}

/// Scan a library and atomically swap in its new item set. A process-wide async mutex serializes scans.
pub async fn scan_library(state: &Arc<AppState>, library_id: &str) -> AppResult<ScanSummary> {
    let _guard = state.scan_lock.lock().await;
    let started = Instant::now();
    let library = state.db.get_library(library_id)?.ok_or_else(|| AppError::NotFound("Library not found".into()))?;
    let mut warnings = Vec::new();
    let files = collect_all(&library, &mut warnings);
    let ffprobe = state.config.ffprobe.as_deref();
    let (items, media_files) = match library.collection_type.as_str() {
        "movies" => scan_movies(&library, &files, ffprobe).await,
        "tvshows" => scan_tv(&library, &files, ffprobe).await,
        "music" => scan_music(&library, &files, ffprobe).await,
        other => return Err(AppError::BadRequest(format!("Unsupported library type: {other}"))),
    };
    let now = now_unix();
    let item_count = items.len();
    let removed_count = state.db.replace_library_items(&library.id, &items, now)?;
    let summary = ScanSummary {
        library_id: library.id.clone(),
        library_name: library.name.clone(),
        item_count,
        removed_count,
        media_files,
        duration_ms: started.elapsed().as_millis(),
        warnings,
    };
    log::info!("Scanned '{}': {} items ({} media files), removed {}, {} ms", summary.library_name, item_count, media_files, removed_count, summary.duration_ms);
    Ok(summary)
}

/// Return the duration ticks for an item (0 when unknown).
pub fn item_runtime_ticks(item: &StoredItem) -> i64 {
    item.runtime_ticks.or_else(|| item.media.as_ref().map(|m| m.duration_ticks)).unwrap_or(0)
}

pub fn runtime_ticks_from_seconds(seconds: f64) -> i64 {
    (seconds.max(0.0) * TICKS_PER_SECOND as f64).round() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn episode_patterns() {
        assert_eq!(parse_episode_code("Show.Name.S01E02.1080p"), Some((1, 2)));
        assert_eq!(parse_episode_code("Show s2e10"), Some((2, 10)));
        assert_eq!(parse_episode_code("Show - 1x03 - title"), Some((1, 3)));
        assert_eq!(parse_episode_code("Show.S00E01"), Some((0, 1)));
        assert_eq!(parse_episode_code("Movie.1920x1080"), None);
        assert_eq!(parse_episode_code("No episode code here"), None);
    }

    #[test]
    fn titles_and_years() {
        assert_eq!(title_and_year_from_stem("The.Matrix.1999.1080p"), ("The Matrix 1080p".to_string(), Some(1999)));
        assert_eq!(title_and_year_from_stem("Amelie (2001)"), ("Amelie".to_string(), Some(2001)));
        assert_eq!(title_and_year_from_stem("Plain_Title"), ("Plain Title".to_string(), None));
        assert_eq!(title_and_year_from_stem("2001 A Space Odyssey"), ("2001 A Space Odyssey".to_string(), None));
    }

    #[test]
    fn language_mapping() {
        assert_eq!(map_language("zh-Hans"), Some("zho"));
        assert_eq!(map_language("ENG"), Some("eng"));
        assert_eq!(map_language("klingon"), None);
    }

    #[test]
    fn track_numbers() {
        assert_eq!(leading_track_number("03 - Song"), Some(3));
        assert_eq!(leading_track_number("Song 2"), None);
        assert_eq!(leading_track_number("12345"), None);
    }
}