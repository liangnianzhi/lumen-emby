//! Source adapters. Only public/authorized interfaces are used; no cookies, account scraping or CAPTCHA bypass.
use super::{api_client, get_source, trunc, Discovered, Job, PollOutcome, Source};
use crate::state::AppState;
use crate::util::{is_audio_extension, is_video_extension};
use futures_util::StreamExt;
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use serde_json::{json, Value};
use std::sync::Arc;
use url::Url;

fn cfg<'a>(s: &'a Source, key: &str) -> &'a str { s.config.get(key).and_then(Value::as_str).unwrap_or("") }
fn extension(name: &str) -> String { std::path::Path::new(name).extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase() }
fn supported(name: &str) -> bool { let e = extension(name); is_video_extension(&e) || is_audio_extension(&e) }
fn mime_ext(mime: &str) -> Option<&'static str> {
    match mime.split(';').next().unwrap_or("").trim().to_ascii_lowercase().as_str() {
        "video/mp4" => Some("mp4"), "video/webm" => Some("webm"), "video/quicktime" => Some("mov"),
        "video/x-matroska" => Some("mkv"), "video/mpeg" => Some("mpeg"), "audio/mpeg" => Some("mp3"),
        "audio/flac" | "audio/x-flac" => Some("flac"), "audio/mp4" | "audio/x-m4a" => Some("m4a"),
        "audio/ogg" => Some("ogg"), "audio/wav" | "audio/x-wav" => Some("wav"), _ => None,
    }
}
fn file_name_from_url(raw: &str) -> Option<String> {
    let u = Url::parse(raw).ok()?;
    let last = u.path_segments()?.last()?.trim();
    if last.is_empty() { return None; }
    Some(percent_encoding::percent_decode_str(last).decode_utf8_lossy().to_string())
}
fn check_http(raw: &str) -> Result<Url, String> {
    let u = Url::parse(raw.trim()).map_err(|_| "地址格式无效".to_string())?;
    if !matches!(u.scheme(), "http" | "https") { return Err("只支持 http/https 地址".into()); }
    if u.host_str().is_none() { return Err("地址缺少主机名".into()); }
    Ok(u)
}
fn redact_secret(message: &str, secret: &str) -> String {
    if secret.is_empty() { message.to_string() } else { message.replace(secret, "***") }
}

pub async fn poll(state: &Arc<AppState>, source: &Source) -> Result<PollOutcome, String> {
    match source.kind.as_str() {
        "rss" | "atom" => poll_feed(source).await,
        "url" => poll_direct(source),
        "telegram" => poll_telegram(state, source).await,
        "cloud115" => poll_115(state, source).await,
        "openlist" => poll_openlist(state, source).await,
        other => Err(format!("不支持的来源类型：{other}")),
    }
}

fn poll_direct(source: &Source) -> Result<PollOutcome, String> {
    let url = check_http(cfg(source, "url"))?.to_string();
    let name = file_name_from_url(&url).ok_or_else(|| "无法从链接识别文件名，请改用带扩展名的媒体直链".to_string())?;
    if !supported(&name) { return Err("直链不是受支持的音视频文件扩展名".into()); }
    let title = { let t = cfg(source, "title").trim(); if t.is_empty() { name.clone() } else { t.to_string() } };
    Ok(PollOutcome { items: vec![Discovered { dedupe: format!("direct:{url}"), title, url: url.clone(), headers: json!({}), file_name: Some(name), size: None }], cursor: None, warnings: Vec::new() })
}

async fn fetch_small(client: &reqwest::Client, url: &str, limit: usize) -> Result<Vec<u8>, String> {
    check_http(url)?;
    let resp = client.get(url).header("Accept", "application/rss+xml, application/atom+xml, application/xml, text/xml, */*;q=0.5").send().await.map_err(|e| format!("请求失败：{}", redact_secret(&e.to_string(), url)))?;
    if !resp.status().is_success() { return Err(format!("服务器返回 HTTP {}", resp.status().as_u16())); }
    let mut out = Vec::new();
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await { let chunk = chunk.map_err(|e| format!("读取订阅失败：{e}"))?; if out.len() + chunk.len() > limit { return Err(format!("订阅内容超过 {} KiB 上限", limit / 1024)); } out.extend_from_slice(&chunk); }
    Ok(out)
}

async fn poll_feed(source: &Source) -> Result<PollOutcome, String> {
    let url = cfg(source, "url");
    let client = api_client(25).map_err(|e| e.to_string())?;
    let bytes = fetch_small(&client, url, 4 * 1024 * 1024).await?;
    let text = String::from_utf8_lossy(&bytes);
    let items = parse_feed(&text)?;
    Ok(PollOutcome { items, cursor: None, warnings: Vec::new() })
}

/// Parse RSS 2.0 and Atom feeds into direct downloadable media entries. MIME types are used only
/// to infer an extension when the enclosure URL itself has none. Magnet/torrent links are ignored.
/// Malformed XML or HTML is an error, never a successful empty poll.
pub fn parse_feed(xml: &str) -> Result<Vec<Discovered>, String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| format!("订阅 XML 解析失败：{e}"))?;
    let root = doc.root_element().tag_name().name();
    if !matches!(root, "rss" | "feed" | "RDF") { return Err(format!("订阅内容不是 RSS/Atom（根元素为 {root}）")); }
    let mut out = Vec::new();
    for node in doc.descendants().filter(|n| n.is_element() && matches!(n.tag_name().name(), "item" | "entry")) {
        let child = |name: &str| node.children().find(|c| c.is_element() && c.tag_name().name() == name);
        let title = child("title").and_then(|n| n.text()).unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
        let guid = child("guid").or_else(|| child("id")).and_then(|n| n.text()).unwrap_or("").trim().to_string();
        let mut url = String::new(); let mut mime = String::new();
        if let Some(enc) = child("enclosure") {
            url = enc.attribute("url").unwrap_or("").trim().to_string();
            mime = enc.attribute("type").unwrap_or("").to_string();
        }
        if url.is_empty() {
            for link in node.children().filter(|c| c.is_element() && c.tag_name().name() == "link") {
                let rel = link.attribute("rel").unwrap_or("alternate");
                let candidate = link.attribute("href").unwrap_or("").trim().to_string();
                let typ = link.attribute("type").unwrap_or("").to_string();
                if rel == "enclosure" || (rel == "alternate" && (typ.starts_with("video/") || typ.starts_with("audio/"))) { url = candidate; mime = typ; break; }
                if rel == "alternate" && url.is_empty() { url = candidate; }
            }
        }
        if url.is_empty() {
            if let Some(media) = node.children().find(|c| c.is_element() && c.tag_name().name() == "content" && c.attribute("url").is_some()) {
                url = media.attribute("url").unwrap_or("").trim().to_string(); mime = media.attribute("type").unwrap_or("").to_string();
            }
        }
        if url.is_empty() { if let Some(link) = child("link") { if link.attribute("href").is_none() { url = link.text().unwrap_or("").trim().to_string(); } } }
        if !(url.starts_with("http://") || url.starts_with("https://")) { continue; }
        let mut file_name = file_name_from_url(&url).unwrap_or_default();
        if !supported(&file_name) {
            if let Some(ext) = mime_ext(&mime) { file_name = format!("{}.{}", if title.is_empty() { "media" } else { title.as_str() }, ext); } else { continue; }
        }
        let clean_title = if title.is_empty() { file_name.clone() } else { title };
        out.push(Discovered { dedupe: format!("feed:{}", if guid.is_empty() { &url } else { &guid }), title: trunc(&clean_title, 200), url, headers: json!({}), file_name: Some(file_name), size: None });
    }
    Ok(out)
}

async fn telegram_file_path(client: &reqwest::Client, base: &str, token: &str, file_id: &str) -> Result<String, String> {
    let info_url = format!("{base}/bot{token}/getFile");
    let info = client.get(&info_url).query(&[("file_id", file_id)]).send().await.map_err(|e| redact_secret(&e.to_string(), token))?;
    let info: Value = info.json().await.map_err(|e| redact_secret(&e.to_string(), token))?;
    if info.get("ok").and_then(Value::as_bool) != Some(true) {
        let desc = info.get("description").and_then(Value::as_str).unwrap_or("未知错误");
        return Err(format!("Telegram getFile 失败：{}。官方云 Bot API 下载上限为 20 MB，大文件需自建 Local Bot API 并填写其地址。", redact_secret(desc, token)));
    }
    info.pointer("/result/file_path").and_then(Value::as_str).map(str::to_string).ok_or_else(|| "Telegram 未返回 file_path".to_string())
}

async fn poll_telegram(state: &Arc<AppState>, source: &Source) -> Result<PollOutcome, String> {
    let token = cfg(source, "bot_token").trim();
    if token.is_empty() { return Err("缺少 Telegram Bot Token".into()); }
    let chat_filter = cfg(source, "chat_id").trim();
    if chat_filter.is_empty() { return Err("缺少频道 Chat ID（例如 -1001234567890）".into()); }
    let base = { let b = cfg(source, "api_base").trim().trim_end_matches('/'); if b.is_empty() { "https://api.telegram.org" } else { b } };
    check_http(base)?;
    let offset = source.cursor.as_deref().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
    let client = api_client(30).map_err(|e| e.to_string())?;
    let method_url = format!("{base}/bot{token}/getUpdates");
    let response = client.post(&method_url).json(&json!({"offset": offset, "timeout": 0, "allowed_updates": ["channel_post", "edited_channel_post"]})).send().await.map_err(|e| redact_secret(&e.to_string(), token))?;
    let status = response.status();
    let body: Value = response.json().await.map_err(|e| format!("Telegram 响应无法解析（HTTP {}）：{}", status.as_u16(), redact_secret(&e.to_string(), token)))?;
    if body.get("ok").and_then(Value::as_bool) != Some(true) {
        let desc = body.get("description").and_then(Value::as_str).unwrap_or("未知错误");
        return Err(format!("Telegram getUpdates 失败：{}（请确认 Bot 是目标频道管理员，且未设置 Webhook）", redact_secret(desc, token)));
    }
    let updates = body.get("result").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut next_offset = offset; let mut items = Vec::new(); let mut warnings = Vec::new();
    for update in &updates {
        if let Some(id) = update.get("update_id").and_then(Value::as_i64) { next_offset = next_offset.max(id + 1); }
        let msg = match update.get("channel_post").or_else(|| update.get("edited_channel_post")) { Some(m) => m, None => continue };
        let chat = msg.get("chat").cloned().unwrap_or(Value::Null);
        let chat_id = chat.get("id").map(|v| v.to_string()).unwrap_or_default();
        let username = chat.get("username").and_then(Value::as_str).unwrap_or("");
        let filter_num = chat_filter.trim_start_matches('@');
        if chat_id != filter_num && !(!username.is_empty() && username.eq_ignore_ascii_case(filter_num)) { continue; }
        let message_id = msg.get("message_id").and_then(Value::as_i64).unwrap_or(0);
        let caption = msg.get("caption").or_else(|| msg.get("text")).and_then(Value::as_str).unwrap_or("").trim();
        let media = msg.get("video").or_else(|| msg.get("document")).or_else(|| msg.get("audio"));
        let Some(media) = media else { continue };
        let Some(file_id) = media.get("file_id").and_then(Value::as_str) else { continue };
        let mime = media.get("mime_type").and_then(Value::as_str).unwrap_or("");
        let mut name = media.get("file_name").and_then(Value::as_str).unwrap_or("").to_string();
        if name.is_empty() { let ext = mime_ext(mime).unwrap_or(if msg.get("video").is_some() { "mp4" } else { "" }); if ext.is_empty() { continue; } name = format!("{}.{}", if caption.is_empty() { "telegram-media" } else { caption.lines().next().unwrap_or("telegram-media") }, ext); }
        if !supported(&name) { continue; }
        // A single oversized/unavailable attachment must not pin the update cursor forever.
        let path = match telegram_file_path(&client, base, token, file_id).await {
            Ok(path) => path,
            Err(e) => { warnings.push(format!("消息 {message_id} 已跳过：{}", trunc(&e, 260))); continue; }
        };
        let encoded: Vec<String> = path.split('/').map(|p| utf8_percent_encode(p, NON_ALPHANUMERIC).to_string()).collect();
        let url = format!("{base}/file/bot{token}/{}", encoded.join("/"));
        let title = if caption.is_empty() { name.clone() } else { caption.lines().next().unwrap_or("").to_string() };
        items.push(Discovered { dedupe: format!("tg:{chat_id}:{message_id}"), title: trunc(&title, 200), url, headers: json!({"_lumen_file_path":path}), file_name: Some(name), size: media.get("file_size").and_then(Value::as_i64) });
    }
    let _ = state;
    Ok(PollOutcome { items, cursor: Some(next_offset.to_string()), warnings })
}

fn find_download_url(v: &Value) -> Option<String> {
    match v {
        Value::Object(map) => {
            if let Some(u) = map.get("url").and_then(Value::as_str) { if u.starts_with("http://") || u.starts_with("https://") { return Some(u.to_string()); } }
            if let Some(u) = map.get("url").and_then(Value::as_object).and_then(|o| o.get("url")).and_then(Value::as_str) { if u.starts_with("http") { return Some(u.to_string()); } }
            for (_, child) in map { if let Some(u) = find_download_url(child) { return Some(u); } }
            None
        }
        Value::Array(a) => a.iter().find_map(find_download_url), _ => None,
    }
}

/// Exchange a short-lived pick_code for a fresh signed URL. Never include the signed URL in errors.
async fn fetch_115_url(client: &reqwest::Client, base: &str, token: &str, pick: &str) -> Result<String, String> {
    let resp = client.post(format!("{base}/open/ufile/downurl")).bearer_auth(token).form(&[("pick_code", pick)]).send().await.map_err(|e| format!("115 获取下载地址失败：{}", redact_secret(&e.to_string(), token)))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("115 下载地址响应读取失败：{}", redact_secret(&e.to_string(), token)))?;
    let down: Value = serde_json::from_str(&text).map_err(|_| format!("115 下载地址响应无法解析（HTTP {}）", status.as_u16()))?;
    if down.get("state").and_then(Value::as_bool) == Some(false) || !status.is_success() {
        let msg = down.get("message").or_else(|| down.get("error")).and_then(Value::as_str).unwrap_or("未知错误");
        return Err(format!("115 获取下载地址被拒绝：{}", super::scrub_urls(&redact_secret(msg, token))));
    }
    find_download_url(down.get("data").unwrap_or(&Value::Null)).ok_or_else(|| "115 未返回可用下载地址（可能需要开通对应官方权限）".to_string())
}

/// Called by the downloader for cloud115 jobs. The signed URL obtained during polling may expire,
/// so exchange the stored pick_code again immediately before transfer (including manual retries).
pub async fn resolve_115_url(state: &Arc<AppState>, job: &Job) -> Result<String, String> {
    let pick = job.headers.get("_lumen_pick_code").and_then(Value::as_str).ok_or_else(|| "115 下载任务缺少 pick_code，请重试来源".to_string())?;
    let source_id = job.source_id.as_deref().ok_or_else(|| "115 下载任务缺少来源信息".to_string())?;
    resolve_115_source_pick(state, source_id, pick).await
}

/// Resolve a stored pick_code using the owning source's official credentials. Used by both the
/// optional downloader and link-first playback, so every request gets a fresh short-lived URL.
pub async fn resolve_115_source_pick(state: &AppState, source_id: &str, pick: &str) -> Result<String, String> {
    let source = get_source(&state.db, source_id).map_err(|e| e.to_string())?.ok_or_else(|| "原 115 来源已删除，无法刷新临时下载地址；请重新添加来源".to_string())?;
    if source.kind != "cloud115" { return Err("来源类型已变化，无法刷新 115 下载地址".into()); }
    let token = cfg(&source, "access_token").trim();
    if token.is_empty() { return Err("115 来源缺少访问令牌".into()); }
    let base = { let b = cfg(&source, "api_base").trim().trim_end_matches('/'); if b.is_empty() { "https://proapi.115.com" } else { b } };
    check_http(base)?;
    let client = api_client(30).map_err(|e| e.to_string())?;
    fetch_115_url(&client, base, token, pick).await
}

async fn poll_115(state: &Arc<AppState>, source: &Source) -> Result<PollOutcome, String> {
    let token = cfg(source, "access_token").trim();
    if token.is_empty() { return Err("缺少 115 开放平台访问令牌。请先在 115 官方开放平台授权；本项目不读取账号 Cookie。".into()); }
    let folder = { let f = cfg(source, "folder_id").trim(); if f.is_empty() { "0" } else { f } };
    let offset = source.cursor.as_deref().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
    let client = api_client(30).map_err(|e| e.to_string())?;
    // Defaults to the official Open Platform; api_base is an advanced override for local gateways/tests.
    let base = { let b = cfg(source, "api_base").trim().trim_end_matches('/'); if b.is_empty() { "https://proapi.115.com" } else { b } };
    check_http(base)?;
    let list_url = format!("{base}/open/ufile/files");
    let resp = client.get(&list_url).bearer_auth(token).query(&[("cid", folder), ("limit", "100"), ("offset", &offset.to_string()), ("type", "4")]).send().await.map_err(|e| format!("115 列表请求失败：{}", redact_secret(&e.to_string(), token)))?;
    let status = resp.status();
    let body: Value = resp.json().await.map_err(|e| format!("115 列表响应无法解析（HTTP {}）：{}", status.as_u16(), redact_secret(&e.to_string(), token)))?;
    if body.get("state").and_then(Value::as_bool) == Some(false) || !status.is_success() {
        let code = body.get("code").map(|c| c.to_string()).unwrap_or_default();
        let msg = body.get("message").or_else(|| body.get("error")).and_then(Value::as_str).unwrap_or("官方接口拒绝请求");
        return Err(format!("115 官方接口返回错误 {code}：{}。开放平台服务可能调整或令牌已过期，请查阅 115 开放平台公告；Lumen 不会回退到非官方接口。", super::scrub_urls(&redact_secret(msg, token))));
    }
    let files = body.get("data").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut items = Vec::new(); let mut warnings = Vec::new(); let mut next = offset + files.len();
    for file in &files {
        let file_id = file.get("file_id").or_else(|| file.get("fid")).map(|v| v.to_string()).unwrap_or_default();
        let name = file.get("file_name").or_else(|| file.get("name")).or_else(|| file.get("fn")).and_then(Value::as_str).unwrap_or("").to_string();
        if name.is_empty() || !supported(&name) { continue; }
        let pick = file.get("pick_code").or_else(|| file.get("pc")).and_then(Value::as_str).map(str::to_string).unwrap_or_default();
        if pick.is_empty() { warnings.push(format!("115 文件「{}」缺少 pick_code，已跳过", trunc(&name, 80))); continue; }
        match fetch_115_url(&client, base, token, &pick).await {
            Ok(url) => items.push(Discovered { dedupe: format!("115:{file_id}"), title: name.clone(), url, headers: json!({"_lumen_pick_code":pick}), file_name: Some(name), size: file.get("file_size").or_else(|| file.get("size")).or_else(|| file.get("fs")).and_then(Value::as_i64) }),
            Err(e) => warnings.push(format!("115 文件「{}」已跳过：{}", trunc(&name, 80), e)),
        }
    }
    if files.len() < 100 { next = 0; }
    let _ = state;
    Ok(PollOutcome { items, cursor: Some(next.to_string()), warnings })
}

async fn poll_openlist(state:&Arc<AppState>,source:&Source)->Result<PollOutcome,String>{
    let sid=cfg(source,"storage_id").trim(); if sid.is_empty(){return Err("OpenList 来源缺少存储连接".into());}
    let base=crate::cloud::clean_vfs_path(cfg(source,"path"),true)?;
    let entries=crate::cloud::list_openlist_entries(state,sid,&base).await?; let mut items=Vec::new(); let warnings=Vec::new();
    for e in entries { if e.get("is_dir").and_then(Value::as_bool).unwrap_or(false){continue;} let name=e.get("name").and_then(Value::as_str).unwrap_or("").trim(); if name.is_empty()||name.contains(['/','\\'])||name.chars().any(char::is_control)||!supported(name){continue;}
        let remote=if base=="/"{format!("/{name}")}else{format!("{base}/{name}")};
        items.push(Discovered{dedupe:format!("openlist:{sid}:{remote}"),title:name.to_string(),url:String::new(),headers:json!({"_lumen_storage_id":sid,"_lumen_remote_path":remote}),file_name:Some(name.to_string()),size:e.get("size").and_then(Value::as_i64)}); }
    let _=warnings; Ok(PollOutcome{items,cursor:None,warnings})
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_rss_and_atom_media() {
        let rss = r#"<rss><channel><item><title>演示 影片</title><guid>abc</guid><enclosure url="https://example.test/a%20b.mp4" type="video/mp4" length="123"/></item><item><title>磁力</title><link>magnet:?xt=abc</link></item></channel></rss>"#;
        let v = parse_feed(rss).unwrap(); assert_eq!(v.len(), 1); assert_eq!(v[0].title, "演示 影片"); assert_eq!(v[0].file_name.as_deref(), Some("a b.mp4"));
        let atom = r#"<feed xmlns="http://www.w3.org/2005/Atom"><entry><title>Audio</title><id>tag:x</id><link rel="enclosure" href="https://example.test/song" type="audio/mpeg"/></entry></feed>"#;
        let a = parse_feed(atom).unwrap(); assert_eq!(a.len(), 1); assert_eq!(a[0].file_name.as_deref(), Some("Audio.mp3"));
        assert!(parse_feed("<html><body>登录页</body></html>").is_err());
        assert!(parse_feed("not xml at all").is_err());
    }
    #[test]
    fn extracts_115_nested_url() { let v = json!({"f1":{"url":{"url":"https://cdn.test/x?a=1"}}}); assert_eq!(find_download_url(&v).as_deref(), Some("https://cdn.test/x?a=1")); }
}
