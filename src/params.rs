//! Case-insensitive, forgiving parameter parsing shared by the HTTP handlers.
//!
//! Emby clients disagree about PascalCase vs camelCase and some send blank values
//! for optional filters. Everything here treats keys case-insensitively and treats
//! an empty string as an omitted optional parameter.
use serde_json::Value;
use std::collections::HashMap;

pub type QueryMap = HashMap<String, String>;

pub fn ci_get<'a>(m: &'a QueryMap, key: &str) -> Option<&'a str> {
    m.iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.trim())
        .filter(|v| !v.is_empty())
}

pub fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

pub fn ci_bool(m: &QueryMap, key: &str) -> Option<bool> {
    ci_get(m, key).and_then(parse_bool)
}

pub fn ci_i64(m: &QueryMap, key: &str) -> Option<i64> {
    ci_get(m, key).and_then(|v| v.parse::<i64>().ok())
}

pub fn ci_usize(m: &QueryMap, key: &str) -> Option<usize> {
    ci_get(m, key).and_then(|v| v.parse::<usize>().ok())
}

/// Splits a comma separated query value, dropping blank entries.
pub fn ci_csv(m: &QueryMap, key: &str) -> Vec<String> {
    ci_get(m, key)
        .map(|v| {
            v.split(',')
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .collect()
        })
        .unwrap_or_default()
}

pub fn ci_csv_lower(m: &QueryMap, key: &str) -> Vec<String> {
    ci_csv(m, key).into_iter().map(|s| s.to_ascii_lowercase()).collect()
}

pub fn json_get_ci<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    v.as_object()?
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, val)| val)
}

pub fn json_str(v: &Value, key: &str) -> Option<String> {
    let val = json_get_ci(v, key)?;
    match val {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

pub fn json_bool(v: &Value, key: &str) -> Option<bool> {
    match json_get_ci(v, key)? {
        Value::Bool(b) => Some(*b),
        Value::String(s) => parse_bool(s),
        Value::Number(n) => Some(n.as_i64().unwrap_or(0) != 0),
        _ => None,
    }
}

pub fn json_i64(v: &Value, key: &str) -> Option<i64> {
    match json_get_ci(v, key)? {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Value::String(s) if !s.trim().is_empty() => s.trim().parse::<i64>().ok(),
        _ => None,
    }
}

pub fn json_csv(v: &Value, key: &str) -> Vec<String> {
    match json_get_ci(v, key) {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|x| x.as_str().map(|s| s.to_string()))
            .filter(|s| !s.is_empty())
            .collect(),
        Some(Value::String(s)) => s
            .split(',')
            .map(|x| x.trim())
            .filter(|x| !x.is_empty())
            .map(|x| x.to_string())
            .collect(),
        _ => Vec::new(),
    }
}

pub fn first_nonempty(values: &[Option<String>]) -> Option<String> {
    values.iter().flatten().find(|s| !s.is_empty()).cloned()
}
