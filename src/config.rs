use std::path::PathBuf;
use std::process::{Command, Stdio};

#[derive(Debug, Clone)]
pub struct SeedLibrary {
    pub name: String,
    pub collection_type: String,
    pub paths: Vec<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub bind: String,
    pub data_dir: PathBuf,
    pub server_name: String,
    pub admin_user: String,
    pub admin_password: Option<String>,
    pub ffprobe: Option<PathBuf>,
    pub ffmpeg: Option<PathBuf>,
    pub max_transcodes: usize,
    pub transcode_idle_secs: u64,
    pub token_ttl_secs: i64,
    pub scan_on_start: bool,
    pub seed_libraries: Vec<SeedLibrary>,
}

fn env_or(name: &str, default: &str) -> String {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty()).unwrap_or_else(|| default.to_string())
}

fn env_bool(name: &str, default: bool) -> bool {
    match std::env::var(name).ok().map(|v| v.trim().to_ascii_lowercase()) {
        Some(v) if matches!(v.as_str(), "1" | "true" | "yes" | "on") => true,
        Some(v) if matches!(v.as_str(), "0" | "false" | "no" | "off") => false,
        _ => default,
    }
}

fn env_parse<T: std::str::FromStr>(name: &str, default: T) -> T {
    std::env::var(name).ok().and_then(|v| v.trim().parse::<T>().ok()).unwrap_or(default)
}

fn find_tool(name: &str) -> Option<PathBuf> {
    if name.trim().is_empty() {
        return None;
    }
    let candidate = PathBuf::from(name);
    let ok = Command::new(&candidate)
        .arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if ok {
        Some(candidate)
    } else {
        log::warn!("optional tool '{name}' was not found or failed to run; related features are disabled");
        None
    }
}

fn seed(name: &str, kind: &str, env_name: &str) -> Option<SeedLibrary> {
    let raw = std::env::var(env_name).ok()?;
    let paths: Vec<PathBuf> = raw
        .split('|')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect();
    if paths.is_empty() {
        None
    } else {
        Some(SeedLibrary { name: name.to_string(), collection_type: kind.to_string(), paths })
    }
}

impl Config {
    /// Configuration is environment-only on purpose: it keeps the binary tiny and container setup trivial.
    pub fn from_env() -> Self {
        let transcode_requested = env_bool("LUMEN_TRANSCODE", true);
        let ffmpeg = if transcode_requested { find_tool(&env_or("LUMEN_FFMPEG", "ffmpeg")) } else { None };
        let ffprobe = find_tool(&env_or("LUMEN_FFPROBE", "ffprobe"));
        let ttl_days: i64 = env_parse("LUMEN_TOKEN_TTL_DAYS", 90).clamp(1, 3650);
        let mut seed_libraries = Vec::new();
        if let Some(l) = seed("Movies", "movies", "LUMEN_MOVIES") {
            seed_libraries.push(l);
        }
        if let Some(l) = seed("TV Shows", "tvshows", "LUMEN_TVSHOWS") {
            seed_libraries.push(l);
        }
        if let Some(l) = seed("Music", "music", "LUMEN_MUSIC") {
            seed_libraries.push(l);
        }
        Self {
            bind: env_or("LUMEN_BIND", "0.0.0.0:8096"),
            data_dir: PathBuf::from(env_or("LUMEN_DATA_DIR", "./data")),
            server_name: env_or("LUMEN_SERVER_NAME", "Lumen Media Server"),
            admin_user: env_or("LUMEN_ADMIN_USER", "admin"),
            admin_password: std::env::var("LUMEN_ADMIN_PASSWORD").ok().filter(|v| !v.is_empty()),
            ffprobe,
            ffmpeg,
            max_transcodes: env_parse::<usize>("LUMEN_MAX_TRANSCODES", 2).clamp(1, 16),
            transcode_idle_secs: env_parse::<u64>("LUMEN_TRANSCODE_IDLE_SECS", 120).clamp(10, 3600),
            token_ttl_secs: ttl_days * 86400,
            scan_on_start: env_bool("LUMEN_SCAN_ON_START", true),
            seed_libraries,
        }
    }

    pub fn transcode_enabled(&self) -> bool {
        self.ffmpeg.is_some()
    }
}