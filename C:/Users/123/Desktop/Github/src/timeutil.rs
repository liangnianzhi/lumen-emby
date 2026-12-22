use std::time::{SystemTime, UNIX_EPOCH};

pub const TICKS_PER_SECOND: i64 = 10_000_000;

pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Emby uses ISO-8601 UTC timestamps with seven fractional digits, e.g. 2026-01-02T03:04:05.0000000Z.
pub fn format_iso8601(unix_seconds: i64) -> String {
    match time::OffsetDateTime::from_unix_timestamp(unix_seconds) {
        Ok(dt) => format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.0000000Z",
            dt.year(),
            u8::from(dt.month()),
            dt.day(),
            dt.hour(),
            dt.minute(),
            dt.second()
        ),
        Err(_) => "1970-01-01T00:00:00.0000000Z".to_string(),
    }
}

pub fn format_iso8601_opt(unix_seconds: Option<i64>) -> Option<String> {
    unix_seconds.map(format_iso8601)
}

pub fn ticks_from_seconds(seconds: f64) -> i64 {
    if !seconds.is_finite() || seconds <= 0.0 {
        return 0;
    }
    (seconds * TICKS_PER_SECOND as f64).round() as i64
}

pub fn ticks_from_millis(millis: i64) -> i64 {
    millis.max(0).saturating_mul(10_000)
}

pub fn seconds_from_ticks(ticks: i64) -> f64 {
    ticks.max(0) as f64 / TICKS_PER_SECOND as f64
}

pub fn unix_from_metadata(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or_else(now_unix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_format_is_emby_friendly() {
        assert_eq!(format_iso8601(0), "1970-01-01T00:00:00.0000000Z");
        assert_eq!(format_iso8601(1_700_000_000), "2023-11-14T22:13:20.0000000Z");
    }

    #[test]
    fn ticks_round_trip() {
        assert_eq!(ticks_from_seconds(12.5), 125_000_000);
        assert_eq!(ticks_from_millis(2500), 25_000_000);
        assert!((seconds_from_ticks(125_000_000) - 12.5).abs() < 1e-9);
        assert_eq!(ticks_from_seconds(f64::NAN), 0);
    }
}
