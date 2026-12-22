use rand::rngs::OsRng;
use rand::RngCore;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::Path;
use std::time::UNIX_EPOCH;

pub fn random_bytes(n: usize) -> Vec<u8> {
    let mut buf = vec![0u8; n];
    OsRng.fill_bytes(&mut buf);
    buf
}

pub fn random_hex(n: usize) -> String {
    hex::encode(random_bytes(n))
}

/// Opaque bearer token handed to clients. Only its SHA-256 digest is persisted.
pub fn new_access_token() -> String {
    random_hex(24)
}

pub fn hash_token(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

pub fn hash_password(password: &str, salt: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; 32];
    pbkdf2::pbkdf2_hmac::<Sha256>(password.as_bytes(), salt, 600_000, &mut out);
    out
}

/// Stable 32-character Emby-style identifier derived from namespaced inputs.
pub fn stable_id(parts: &[&str]) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"lumen:id:v1\0");
    for part in parts {
        hasher.update(&(part.len() as u64).to_le_bytes());
        hasher.update(part.as_bytes());
    }
    hex::encode(&hasher.finalize().as_bytes()[..16])
}

pub fn person_id(name: &str) -> String {
    stable_id(&["person", &name.to_lowercase()])
}

/// Human-readable filesystem path without Windows verbatim prefixes (`\\?\`).
/// The stripped form is still a valid native path for File/ffmpeg on Windows.
pub fn clean_path(path: &Path) -> String {
    #[cfg(windows)]
    {
        let s = path.to_string_lossy();
        if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
            return format!(r"\\{}", rest);
        }
        if let Some(rest) = s.strip_prefix(r"\\?\") {
            return rest.to_string();
        }
        s.into_owned()
    }
    #[cfg(not(windows))]
    {
        path.to_string_lossy().into_owned()
    }
}

pub fn file_etag(path: &Path) -> String {
    let meta = std::fs::metadata(path).ok();
    let len = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let mtime = meta
        .as_ref()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut h = blake3::Hasher::new();
    h.update(path.to_string_lossy().as_bytes());
    h.update(&len.to_le_bytes());
    h.update(&mtime.to_le_bytes());
    hex::encode(&h.finalize().as_bytes()[..8])
}

/// Parse an Emby/MediaBrowser authorization header such as:
/// Emby Client="Infuse", Device="Apple TV", DeviceId="abc", Version="8.0", Token="..."
pub fn parse_emby_auth_header(value: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let lower = value.trim().to_ascii_lowercase();
    let rest = if lower.starts_with("mediabrowser ") {
        &value[13..]
    } else if lower.starts_with("emby ") {
        &value[5..]
    } else {
        value
    };
    let mut chars = rest.chars().peekable();
    loop {
        while let Some(c) = chars.peek() {
            if c.is_whitespace() || *c == ',' {
                chars.next();
            } else {
                break;
            }
        }
        let mut key = String::new();
        while let Some(c) = chars.peek() {
            if *c == '=' {
                chars.next();
                break;
            }
            if *c == ',' || c.is_whitespace() {
                break;
            }
            key.push(*c);
            chars.next();
        }
        if key.is_empty() {
            if chars.next().is_none() {
                break;
            }
            continue;
        }
        let mut val = String::new();
        while let Some(c) = chars.peek() {
            if c.is_whitespace() {
                chars.next();
            } else {
                break;
            }
        }
        if chars.peek() == Some(&'"') {
            chars.next();
            while let Some(c) = chars.next() {
                if c == '"' {
                    break;
                }
                if c == '\\' {
                    if let Some(next) = chars.next() {
                        val.push(next);
                    }
                } else {
                    val.push(c);
                }
            }
        } else {
            while let Some(c) = chars.peek() {
                if *c == ',' {
                    break;
                }
                val.push(*c);
                chars.next();
            }
        }
        out.insert(key.to_ascii_lowercase(), val.trim().to_string());
    }
    out
}

/// Extract a token from either token headers or an Authorization: MediaBrowser header.
pub fn token_from_headers(headers: &axum::http::HeaderMap) -> Option<String> {
    for name in ["x-emby-token", "x-mediabrowser-token", "x-lumen-token"] {
        if let Some(v) = headers.get(name).and_then(|v| v.to_str().ok()) {
            let v = v.trim();
            if !v.is_empty() {
                return Some(v.to_string());
            }
        }
    }
    if let Some(v) = headers.get(axum::http::header::AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        let v = v.trim();
        let lower = v.to_ascii_lowercase();
        if lower.starts_with("mediabrowser ") || lower.starts_with("emby ") {
            if let Some(token) = parse_emby_auth_header(v).get("token") {
                if !token.is_empty() {
                    return Some(token.clone());
                }
            }
        } else if lower.starts_with("bearer ") {
            return Some(v[7..].trim().to_string());
        }
    }
    None
}

/// Parse an optional Range header for a single byte range. Returns inclusive offsets.
pub fn parse_range(header: &str, total: u64) -> Result<(u64, u64), ()> {
    let header = header.trim();
    let spec = header.strip_prefix("bytes=").ok_or(())?;
    if spec.contains(',') || total == 0 {
        return Err(());
    }
    let (start_s, end_s) = spec.split_once('-').ok_or(())?;
    let (start, end) = if start_s.is_empty() {
        let suffix: u64 = end_s.trim().parse().map_err(|_| ())?;
        if suffix == 0 {
            return Err(());
        }
        (total.saturating_sub(suffix), total - 1)
    } else {
        let start: u64 = start_s.trim().parse().map_err(|_| ())?;
        if start >= total {
            return Err(());
        }
        let end = if end_s.trim().is_empty() {
            total - 1
        } else {
            let end: u64 = end_s.trim().parse().map_err(|_| ())?;
            if end < start {
                return Err(());
            }
            end.min(total - 1)
        };
        (start, end)
    };
    Ok((start, end))
}

pub fn content_disposition_attachment(filename: &str) -> String {
    let fallback: String = filename
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' })
        .collect();
    let encoded = percent_encoding::utf8_percent_encode(filename, percent_encoding::NON_ALPHANUMERIC);
    format!("attachment; filename=\"{fallback}\"; filename*=UTF-8''{encoded}")
}

/// Percent-encode a value for safe use inside a URL query component.
/// Tokens, job IDs and device IDs are opaque UTF-8 strings; they must round-trip
/// through the HTTP query parser unchanged (not merely look URL-safe).
pub fn encode_url_component(value: &str) -> String {
    percent_encoding::utf8_percent_encode(value, percent_encoding::NON_ALPHANUMERIC).to_string()
}

pub fn escape_like(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 4);
    for c in value.chars() {
        match c {
            '%' | '_' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

pub fn mime_for_media(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
        "mp4" | "m4v" => "video/mp4",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        "avi" => "video/x-msvideo",
        "mov" => "video/quicktime",
        "ts" | "m2ts" | "mts" => "video/mp2t",
        "flv" => "video/x-flv",
        "wmv" => "video/x-ms-wmv",
        "mpg" | "mpeg" => "video/mpeg",
        "ogv" => "video/ogg",
        "3gp" => "video/3gpp",
        "mp3" => "audio/mpeg",
        "flac" => "audio/flac",
        "m4a" | "m4b" | "alac" => "audio/mp4",
        "aac" => "audio/aac",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "wma" => "audio/x-ms-wma",
        "ape" => "audio/x-ape",
        "wv" => "audio/x-wavpack",
        _ => "application/octet-stream",
    }
}

pub fn mime_for_image(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "avif" => "image/avif",
        _ => "application/octet-stream",
    }
}

pub fn mime_for_subtitle_format(format: &str) -> &'static str {
    match format.to_ascii_lowercase().as_str() {
        "srt" | "sub" => "application/x-subrip; charset=utf-8",
        "vtt" => "text/vtt; charset=utf-8",
        "ass" | "ssa" => "text/x-ssa; charset=utf-8",
        _ => "text/plain; charset=utf-8",
    }
}

pub fn is_media_extension(ext: &str) -> bool {
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "mp4" | "m4v" | "mkv" | "webm" | "avi" | "mov" | "ts" | "m2ts" | "mts" | "flv" | "wmv" | "mpg" | "mpeg" | "ogv" | "3gp"
            | "mp3" | "flac" | "m4a" | "m4b" | "aac" | "ogg" | "oga" | "opus" | "wav" | "wma" | "ape" | "wv" | "alac"
    )
}

pub fn is_video_extension(ext: &str) -> bool {
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "mp4" | "m4v" | "mkv" | "webm" | "avi" | "mov" | "ts" | "m2ts" | "mts" | "flv" | "wmv" | "mpg" | "mpeg" | "ogv" | "3gp"
    )
}

pub fn is_audio_extension(ext: &str) -> bool {
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "mp3" | "flac" | "m4a" | "m4b" | "aac" | "ogg" | "oga" | "opus" | "wav" | "wma" | "ape" | "wv" | "alac"
    )
}

pub fn is_subtitle_extension(ext: &str) -> bool {
    matches!(ext.to_ascii_lowercase().as_str(), "srt" | "ass" | "ssa" | "vtt")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_forms() {
        assert_eq!(parse_range("bytes=0-9", 100), Ok((0, 9)));
        assert_eq!(parse_range("bytes=90-", 100), Ok((90, 99)));
        assert_eq!(parse_range("bytes=-10", 100), Ok((90, 99)));
        assert_eq!(parse_range("bytes=-500", 100), Ok((0, 99)));
        assert_eq!(parse_range("bytes=50-500", 100), Ok((50, 99)));
        assert!(parse_range("bytes=100-", 100).is_err());
        assert!(parse_range("bytes=9-2", 100).is_err());
        assert!(parse_range("items=0-1", 100).is_err());
        assert!(parse_range("bytes=0-1", 0).is_err());
        assert!(parse_range("bytes=0-1,5-6", 100).is_err());
    }

    #[test]
    fn emby_auth_header_parsing() {
        let h = parse_emby_auth_header("Emby Client=\"Infuse\", Device=\"Living Room, Apple TV\", DeviceId=\"dev-1\", Version=\"8.0\", Token=\"tok\"");
        assert_eq!(h.get("client").map(String::as_str), Some("Infuse"));
        assert_eq!(h.get("device").map(String::as_str), Some("Living Room, Apple TV"));
        assert_eq!(h.get("deviceid").map(String::as_str), Some("dev-1"));
        assert_eq!(h.get("version").map(String::as_str), Some("8.0"));
        assert_eq!(h.get("token").map(String::as_str), Some("tok"));
        let h2 = parse_emby_auth_header("MediaBrowser Client=Yamby, Device=Pixel, DeviceId=d2, Version=1.2");
        assert_eq!(h2.get("client").map(String::as_str), Some("Yamby"));
        assert_eq!(h2.get("deviceid").map(String::as_str), Some("d2"));
    }

    #[test]
    fn ids_are_stable_and_emby_sized() {
        let a = stable_id(&["movie", "lib", "a.mkv"]);
        assert_eq!(a.len(), 32);
        assert_eq!(a, stable_id(&["movie", "lib", "a.mkv"]));
        assert_ne!(a, stable_id(&["movie", "lib", "b.mkv"]));
        assert_eq!(person_id("Tom Hanks"), person_id("tom hanks"));
    }

    #[test]
    fn password_hash_is_salted_and_verifiable() {
        let salt = random_bytes(16);
        let h = hash_password("correct horse battery staple", &salt);
        assert_eq!(h.len(), 32);
        assert_eq!(h, hash_password("correct horse battery staple", &salt));
        assert_ne!(h, hash_password("wrong", &salt));
    }

    #[test]
    fn like_escaping() {
        assert_eq!(escape_like("100%_a\\b"), "100\\%\\_a\\\\b");
    }
}
