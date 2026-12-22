use std::path::PathBuf;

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
    pub local_user_name: String,
    pub scan_on_start: bool,
    pub seed_libraries: Vec<SeedLibrary>,
    pub automation_poll_secs: u64,
    pub subtitle_languages: Vec<String>,
    pub max_download_bytes: u64,
    pub download_idle_secs: u64,
    pub download_timeout_secs: u64,
    pub assrt_min_interval_ms: u64,
    pub rate_limit_backoff_secs: u64,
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

fn seed(name: &str, kind: &str, env_name: &str) -> Option<SeedLibrary> {
    let raw = std::env::var(env_name).ok()?;
    let paths: Vec<PathBuf> = raw.split('|').map(|s| s.trim()).filter(|s| !s.is_empty()).map(PathBuf::from).collect();
    if paths.is_empty() { None } else { Some(SeedLibrary { name: name.to_string(), collection_type: kind.to_string(), paths }) }
}

impl Config {
    /// Environment-only configuration. No accounts, TLS termination, or external media tools.
    pub fn from_env() -> Self {
        let mut seed_libraries = Vec::new();
        if let Some(l) = seed("电影", "movies", "LUMEN_MOVIES") { seed_libraries.push(l); }
        if let Some(l) = seed("剧集", "tvshows", "LUMEN_TVSHOWS") { seed_libraries.push(l); }
        if let Some(l) = seed("音乐", "music", "LUMEN_MUSIC") { seed_libraries.push(l); }
        let languages = std::env::var("LUMEN_SUBTITLE_LANGUAGES").unwrap_or_else(|_| "zh-cn,zh-tw,zh".to_string());
        Self {
            bind: env_or("LUMEN_BIND", "0.0.0.0:8096"),
            data_dir: PathBuf::from(env_or("LUMEN_DATA_DIR", "./data")),
            server_name: env_or("LUMEN_SERVER_NAME", "Lumen 媒体库"),
            local_user_name: env_or("LUMEN_LOCAL_USER", "客厅"),
            scan_on_start: env_bool("LUMEN_SCAN_ON_START", true),
            seed_libraries,
            automation_poll_secs: env_parse::<u64>("LUMEN_AUTOMATION_POLL_SECS", 60).clamp(5, 3600),
            subtitle_languages: languages.split(',').map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty()).collect(),
            max_download_bytes: env_parse::<u64>("LUMEN_MAX_DOWNLOAD_MB", 8192).clamp(1, 1024 * 1024) * 1024 * 1024,
            download_idle_secs: env_parse::<u64>("LUMEN_DOWNLOAD_IDLE_SECS", 30).clamp(3, 600),
            download_timeout_secs: env_parse::<u64>("LUMEN_DOWNLOAD_TIMEOUT_SECS", 21600).clamp(10, 86400),
            assrt_min_interval_ms: env_parse::<u64>("LUMEN_ASSRT_MIN_INTERVAL_MS", 3100).clamp(0, 60000),
            rate_limit_backoff_secs: env_parse::<u64>("LUMEN_RATE_LIMIT_BACKOFF_SECS", 65).clamp(1, 3600),
        }
    }
}
