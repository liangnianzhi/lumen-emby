//! v0.5 resource routing: user-owned storage connections. OpenList credentials never leave the
//! server; official 115 uploads use only Open Platform init + standard OSS multipart operations.
use crate::automation::api_client;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::timeutil::now_unix;
use crate::util::random_hex;
use axum::body::Bytes;
use axum::extract::{Path as AxPath, Query, State};
use axum::{Extension, Json};
use base64::Engine;
use hmac::{Hmac, Mac};
use reqwest::header::AUTHORIZATION;
use reqwest::multipart::Form;
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Map, Value};
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use sha1::{Digest, Sha1};
use sha2::Sha256;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

fn dberr(e: impl std::fmt::Display) -> AppError { AppError::Internal(format!("storage database: {e}")) }
const STORAGE_SECRETS: [&str; 7] = ["token", "password", "access_token", "refresh_token", "session_token", "otp_code", "callback"];
const OL_SALT: &str = "https://github.com/alist-org/alist";

#[derive(Debug, Clone)]
pub struct Storage { pub id: String, pub kind: String, pub name: String, pub config: Value, pub enabled: bool, pub created_at: i64, pub last_check_at: Option<i64>, pub last_error: Option<String> }
#[derive(Debug, Clone)]
pub struct Uploaded { pub remote_path: String, pub remote_id: String, pub remote_size: u64, pub provider: String }

fn row_storage(row: &rusqlite::Row<'_>) -> rusqlite::Result<Storage> {
    let raw: String = row.get(3)?;
    Ok(Storage { id: row.get(0)?, kind: row.get(1)?, name: row.get(2)?, config: serde_json::from_str(&raw).unwrap_or_else(|_| json!({})), enabled: row.get::<_,i64>(4)? != 0, created_at: row.get(5)?, last_check_at: row.get(6)?, last_error: row.get(7)? })
}
pub fn init_schema(db: &crate::db::Db) -> AppResult<()> {
    let c = db.conn.lock().map_err(|_| dberr("lock poisoned"))?;
    c.execute_batch("CREATE TABLE IF NOT EXISTS cloud_storages (
        id TEXT PRIMARY KEY, kind TEXT NOT NULL, name TEXT NOT NULL, config TEXT NOT NULL,
        enabled INTEGER NOT NULL DEFAULT 1, created_at INTEGER NOT NULL, last_check_at INTEGER, last_error TEXT
      );").map_err(dberr)?;
    Ok(())
}
pub fn list_storages(db: &crate::db::Db) -> AppResult<Vec<Storage>> {
    let c = db.conn.lock().map_err(|_| dberr("lock poisoned"))?;
    let mut st = c.prepare("SELECT id,kind,name,config,enabled,created_at,last_check_at,last_error FROM cloud_storages ORDER BY created_at ASC").map_err(dberr)?;
    let rows = st.query_map([], row_storage).map_err(dberr)?.collect::<rusqlite::Result<Vec<_>>>().map_err(dberr); rows
}
pub fn get_storage(db: &crate::db::Db, id: &str) -> AppResult<Option<Storage>> {
    let c = db.conn.lock().map_err(|_| dberr("lock poisoned"))?;
    c.query_row("SELECT id,kind,name,config,enabled,created_at,last_check_at,last_error FROM cloud_storages WHERE id=?1", params![id], row_storage).optional().map_err(dberr)
}
pub fn save_storage(db: &crate::db::Db, s: &Storage) -> AppResult<()> {
    let c = db.conn.lock().map_err(|_| dberr("lock poisoned"))?;
    c.execute("INSERT INTO cloud_storages(id,kind,name,config,enabled,created_at,last_check_at,last_error) VALUES (?1,?2,?3,?4,?5,?6,?7,?8) ON CONFLICT(id) DO UPDATE SET kind=excluded.kind,name=excluded.name,config=excluded.config,enabled=excluded.enabled,last_error=excluded.last_error", params![s.id,s.kind,s.name,s.config.to_string(),s.enabled as i64,s.created_at,s.last_check_at,s.last_error]).map_err(dberr)?;
    Ok(())
}
fn update_config(db: &crate::db::Db, id: &str, patch: &Value) -> AppResult<()> {
    let c = db.conn.lock().map_err(|_| dberr("lock poisoned"))?;
    let raw: String = c.query_row("SELECT config FROM cloud_storages WHERE id=?1", params![id], |r| r.get(0)).map_err(dberr)?;
    let mut cfg: Value = serde_json::from_str(&raw).unwrap_or_else(|_| json!({}));
    if let (Some(dst), Some(src)) = (cfg.as_object_mut(), patch.as_object()) { for (k, v) in src { if v.is_null() { dst.remove(k); } else { dst.insert(k.clone(), v.clone()); } } }
    c.execute("UPDATE cloud_storages SET config=?1 WHERE id=?2", params![cfg.to_string(),id]).map_err(dberr)?;
    Ok(())
}
fn set_check(db: &crate::db::Db, id: &str, err: Option<&str>) {
    if let Ok(c) = db.conn.lock() { let _ = c.execute("UPDATE cloud_storages SET last_check_at=?1,last_error=?2 WHERE id=?3", params![now_unix(), err.map(|s| s.chars().take(600).collect::<String>()), id]); }
}
fn scrub_http(text: &str) -> String {
    let mut rest = text; let mut out = String::new();
    loop {
        let idx = match (rest.find("http://"), rest.find("https://")) { (Some(a), Some(b)) => Some(a.min(b)), (Some(a), None) | (None, Some(a)) => Some(a), _ => None };
        let Some(i) = idx else { out.push_str(rest); break; };
        out.push_str(&rest[..i]); out.push_str("[地址已隐藏]");
        let tail = &rest[i..]; rest = match tail.find(char::is_whitespace) { Some(n) => &tail[n..], None => "" };
    }
    out
}
fn redact(s: &Storage, message: &str) -> String {
    let mut out = message.to_string();
    if let Some(o) = s.config.as_object() { for key in STORAGE_SECRETS { if let Some(v) = o.get(key).and_then(Value::as_str) { if v.len() >= 4 { out = out.replace(v, "***"); } } } }
    scrub_http(&out).chars().take(700).collect()
}
fn cfg_str<'a>(cfg: &'a Value, key: &str) -> &'a str { cfg.get(key).and_then(Value::as_str).unwrap_or("").trim() }
fn valid_http_url(raw: &str) -> Result<String, String> {
    let u = url::Url::parse(raw.trim()).map_err(|_| "地址格式无效".to_string())?;
    if !matches!(u.scheme(), "http" | "https") || u.host_str().is_none() { return Err("只支持带主机名的 http/https 地址".into()); }
    if !u.username().is_empty() || u.password().is_some() { return Err("服务地址中不能包含用户名或密码，请使用独立凭据字段".into()); }
    Ok(raw.trim().trim_end_matches('/').to_string())
}
pub fn validate_storage(kind: &str, config: &Value) -> Result<(), String> {
    let Some(_) = config.as_object() else { return Err("连接配置必须是对象".into()); };
    match kind {
        "openlist" => {
            valid_http_url(cfg_str(config,"base_url"))?;
            let mode = { let m = cfg_str(config,"auth_mode"); if m.is_empty() { "token" } else { m } };
            if !matches!(mode,"token"|"password") { return Err("OpenList 认证方式只支持 token 或 password".into()); }
            if mode == "token" && cfg_str(config,"token").is_empty() { return Err("请填写 OpenList 管理员 API Token".into()); }
            if mode == "password" && (cfg_str(config,"username").is_empty() || cfg_str(config,"password").is_empty()) { return Err("请填写 OpenList 用户名和密码".into()); }
            for key in ["token","password","otp_code"] { if cfg_str(config,key).chars().count() > 4096 || cfg_str(config,key).chars().any(|c| c.is_control()) { return Err("OpenList 凭据格式无效".into()); } }
        },
        "cloud115" => {
            if cfg_str(config,"access_token").is_empty() { return Err("请填写 115 开放平台访问令牌；Lumen 不读取账号 Cookie".into()); }
            for key in ["api_base","passport_base"] { if !cfg_str(config,key).is_empty() { valid_http_url(cfg_str(config,key))?; } }
            let folder = cfg_str(config,"folder_id"); if !folder.is_empty() && (folder.len() > 20 || !folder.chars().all(|c| c.is_ascii_digit())) { return Err("115 默认目标目录 ID 应为数字（根目录为 0）".into()); }
            for key in ["access_token","refresh_token"] { if cfg_str(config,key).chars().count() > 8192 || cfg_str(config,key).chars().any(|c| c.is_control()) { return Err("115 令牌格式无效".into()); } }
            let chunk = config.get("chunk_mib").and_then(Value::as_u64).unwrap_or(8); if !(1..=64).contains(&chunk) { return Err("115 分片大小应在 1–64 MiB 之间".into()); }
        },
        _ => return Err("存储类型只支持 openlist 或官方 cloud115".into()),
    }
    Ok(())
}
pub fn sanitize_storage(s: &Storage) -> Value {
    let mut config = s.config.clone(); let mut configured = Vec::new();
    if let Some(map) = config.as_object_mut() { for key in STORAGE_SECRETS { if map.remove(key).is_some() && key != "callback" { configured.push(key); } } map.remove("session_token"); }
    json!({"Id":s.id,"Kind":s.kind,"Name":s.name,"Config":config,"ConfiguredSecrets":configured,"Enabled":s.enabled,"CreatedAt":s.created_at,"LastCheckAt":s.last_check_at,"LastError":s.last_error})
}
pub fn storages_view(state: &AppState) -> AppResult<Value> { Ok(Value::Array(list_storages(&state.db)?.iter().map(sanitize_storage).collect())) }
pub async fn list_storages_api(State(state): State<Arc<AppState>>, Extension(ctx): Extension<crate::auth::AuthCtx>) -> AppResult<Json<Value>> { admin_only(&ctx)?; Ok(Json(storages_view(&state)?)) }

fn body_value(body: &Bytes) -> AppResult<Value> { if body.is_empty() { return Ok(json!({})); } serde_json::from_slice(body).map_err(|_| AppError::BadRequest("请求体必须是 JSON".into())) }
fn admin_only(ctx: &crate::auth::AuthCtx) -> AppResult<()> { if ctx.is_admin() { Ok(()) } else { Err(AppError::Forbidden("仅管理员可管理存储".into())) } }
fn field<'a>(v: &'a Value, key: &str) -> Option<&'a str> { v.get(key).and_then(Value::as_str) }
fn clean_config(raw: &Value) -> AppResult<Value> { let Some(o)=raw.as_object() else { return Err(AppError::BadRequest("config 必须是对象".into())); }; Ok(o.iter().filter(|(k,_)| !k.ends_with("_configured")).map(|(k,v)|(k.clone(),v.clone())).collect::<Map<_,_>>().into()) }

pub async fn create_storage(State(state): State<Arc<AppState>>, Extension(ctx): Extension<crate::auth::AuthCtx>, body: Bytes) -> AppResult<Json<Value>> {
    admin_only(&ctx)?; let v=body_value(&body)?;
    let kind = field(&v,"kind").unwrap_or("").trim().to_ascii_lowercase();
    let name = field(&v,"name").unwrap_or("").trim().to_string(); if name.is_empty() || name.chars().count()>80 { return Err(AppError::BadRequest("请填写 1–80 个字符的连接名称".into())); }
    let mut config = clean_config(&v.get("config").cloned().unwrap_or_else(|| json!({})))?;
    if kind=="openlist" { if config.get("auth_mode").is_none() { config["auth_mode"]=json!("token"); } }
    validate_storage(&kind,&config).map_err(AppError::BadRequest)?;
    let s=Storage{id:random_hex(12),kind,name,config,enabled:v.get("enabled").and_then(Value::as_bool).unwrap_or(true),created_at:now_unix(),last_check_at:None,last_error:None}; save_storage(&state.db,&s)?;
    Ok(Json(json!({"Storage":sanitize_storage(&s)})))
}
pub async fn update_storage(State(state): State<Arc<AppState>>, Extension(ctx): Extension<crate::auth::AuthCtx>, AxPath(id): AxPath<String>, body: Bytes) -> AppResult<Json<Value>> {
    admin_only(&ctx)?; let mut s=get_storage(&state.db,&id)?.ok_or_else(||AppError::NotFound("存储连接不存在".into()))?; let v=body_value(&body)?;
    if let Some(name)=field(&v,"name") { let n=name.trim(); if n.is_empty()||n.chars().count()>80 { return Err(AppError::BadRequest("连接名称长度应为 1–80 个字符".into())); } s.name=n.to_string(); }
    if let Some(enabled)=v.get("enabled").and_then(Value::as_bool) { s.enabled=enabled; }
    if let Some(incoming)=v.get("config") { let Some(obj)=incoming.as_object() else { return Err(AppError::BadRequest("config 必须是对象".into())); }; let mut merged=s.config.as_object().cloned().unwrap_or_default();
        for (k,val) in obj { if k.ends_with("_configured") { continue; } if STORAGE_SECRETS.contains(&k.as_str()) && val.as_str().map(|x|x.trim().is_empty()).unwrap_or(false) { continue; } if val.is_null() { merged.remove(k); } else { merged.insert(k.clone(),val.clone()); } }
        let mut newcfg=Value::Object(merged);
        if s.kind=="openlist" && s.config.get("base_url")!=newcfg.get("base_url") { newcfg.as_object_mut().unwrap().remove("session_token"); }
        validate_storage(&s.kind,&newcfg).map_err(AppError::BadRequest)?; if s.config.get("auth_mode")!=newcfg.get("auth_mode") { let password=cfg_str(&newcfg,"auth_mode")=="password"; let map=newcfg.as_object_mut().unwrap(); map.remove("session_token"); if password { map.remove("token"); } else { map.remove("password"); map.remove("otp_code"); } } s.config=newcfg; s.last_error=None;
    } else if v.get("clear_credentials").and_then(Value::as_bool)==Some(true) { return Err(AppError::BadRequest("请通过覆盖对应凭据字段来更新，或删除后重新创建连接".into())); }
    save_storage(&state.db,&s)?; Ok(Json(json!({"Storage":sanitize_storage(&s)})))
}
pub async fn delete_storage(State(state): State<Arc<AppState>>, Extension(ctx): Extension<crate::auth::AuthCtx>, AxPath(id): AxPath<String>) -> AppResult<axum::http::StatusCode> {
    admin_only(&ctx)?; if get_storage(&state.db,&id)?.is_none() { return Err(AppError::NotFound("存储连接不存在".into())); }
    let c=state.db.conn.lock().map_err(|_|dberr("lock poisoned"))?; let used:i64=c.query_row("SELECT COUNT(*) FROM transfer_jobs WHERE storage_id=?1 AND status IN ('queued','fetching','uploading')",params![id],|r|r.get(0)).unwrap_or(0); if used>0 { return Err(AppError::Conflict("仍有进行中的转存任务使用此连接，请等待完成或重试后再删除".into())); }
    if c.query_row("SELECT COUNT(*) FROM lifecycle_owned WHERE kind='remote' AND state='active' AND path LIKE ?1",params![format!("%{}%",id)],|r|r.get::<_,i64>(0)).unwrap_or(0)>0 { return Err(AppError::Conflict("仍持有此连接上的临时远端副本，请先回收或等待回收后再删除连接".into())); }
    c.execute("DELETE FROM cloud_storages WHERE id=?1",params![id]).map_err(dberr)?; Ok(axum::http::StatusCode::NO_CONTENT)
}

fn openlist_base(s: &Storage) -> Result<String,String> { valid_http_url(cfg_str(&s.config,"base_url")) }
fn save_session(db:&crate::db::Db,id:&str,token:&str) -> AppResult<()> { update_config(db,id,&json!({"session_token":token})) }
/// Log in only for password-mode accounts; an existing JWT is reused until OpenList rejects it.
async fn ol_login(state:&AppState,s:&Storage)->Result<String,String> {
    let base=openlist_base(s)?; let username=cfg_str(&s.config,"username"); let password=cfg_str(&s.config,"password");
    let mut hasher=Sha256::new(); hasher.update(password.as_bytes()); hasher.update(b"-"); hasher.update(OL_SALT.as_bytes()); let hash=hex::encode(hasher.finalize());
    let mut body=json!({"username":username,"password":hash}); let otp=cfg_str(&s.config,"otp_code"); if !otp.is_empty() { body["otp_code"]=json!(otp); }
    let client=api_client(25).map_err(|e|e.to_string())?; let resp=client.post(format!("{base}/api/auth/login/hash")).json(&body).send().await.map_err(|e|format!("OpenList 登录请求失败：{}",redact(s,&e.to_string())))?;
    let status=resp.status(); let text=resp.text().await.map_err(|e|redact(s,&e.to_string()))?; let v:Value=serde_json::from_str(&text).map_err(|_|format!("OpenList 登录响应无法解析（HTTP {}）",status.as_u16()))?;
    let code=v.get("code").and_then(Value::as_i64).unwrap_or(status.as_u16() as i64);
    if code!=200 { let msg=v.get("message").and_then(Value::as_str).unwrap_or("登录被拒绝"); let hint=if code==402{"（需要有效的双重验证码）"}else if code==429{"（尝试次数过多，请稍后手动检查）"}else{""}; return Err(format!("OpenList 登录失败 {code}{hint}：{}",redact(s,msg))); }
    let token=v.pointer("/data/token").and_then(Value::as_str).filter(|t|!t.is_empty()).ok_or_else(||"OpenList 登录成功但未返回令牌".to_string())?.to_string();
    save_session(&state.db,&s.id,&token).map_err(|e|redact(s,&e.to_string()))?; Ok(token)
}
async fn ol_token(state:&AppState,s:&Storage)->Result<String,String> {
    let mode={let m=cfg_str(&s.config,"auth_mode");if m.is_empty(){"token"}else{m}};
    if mode=="token" { let t=cfg_str(&s.config,"token").to_string(); if t.is_empty(){return Err("OpenList 连接缺少 API Token".into());} Ok(t) } else { let saved=cfg_str(&s.config,"session_token"); if saved.is_empty(){ol_login(state,s).await}else{Ok(saved.to_string())} }
}
async fn ol_call_once(state:&AppState,s:&Storage,method:reqwest::Method,api:&str,body:Option<&Value>,raw_body:Option<reqwest::Body>,extra_headers:Vec<(&str,String)>) -> Result<Value,String> {
    let base=openlist_base(s)?; let token=ol_token(state,s).await?;
    let client=api_client(45).map_err(|e|e.to_string())?; let mut req=client.request(method,format!("{base}{api}")).header(AUTHORIZATION,reqwest::header::HeaderValue::from_str(&token).map_err(|_|"OpenList 令牌格式无效".to_string())?);
    if let Some(b)=body { req=req.json(b); } else if let Some(b)=raw_body { req=req.body(b); }
    for (k,v) in extra_headers { req=req.header(k,v); }
    let resp=req.send().await.map_err(|e|format!("OpenList 请求失败：{}",redact(s,&e.to_string())))?; let status=resp.status(); let text=resp.text().await.map_err(|e|format!("OpenList 响应读取失败：{}",redact(s,&e.to_string())))?;
    let v:Value=serde_json::from_str(&text).map_err(|_|format!("OpenList 返回了非 JSON 响应（HTTP {}），请检查服务地址或反向代理",status.as_u16()))?;
    let code=v.get("code").and_then(Value::as_i64).unwrap_or(if status.is_success(){200}else{status.as_u16() as i64});
    if code!=200 { let msg=v.get("message").and_then(Value::as_str).unwrap_or("请求被拒绝"); return Err(format!("OpenList 错误 {code}{}：{}",if code==401{"（凭据无效或过期）"}else if code==403{"（权限不足、路径已存在或受保护）"}else if code==405{"（该存储驱动不支持上传）"}else{""},redact(s,msg))); }
    Ok(v.get("data").cloned().unwrap_or(Value::Null))
}
async fn ol_call(state:&AppState,s:&Storage,method:reqwest::Method,api:&str,body:Option<&Value>) -> Result<Value,String> {
    let mode=cfg_str(&s.config,"auth_mode"); let password_mode=mode=="password"||mode.is_empty();
    let first=ol_call_once(state,s,method.clone(),api,body,None,Vec::new()).await; if let Err(e)=&first { if password_mode && e.contains("OpenList 错误 401") { if let Ok(c)=state.db.conn.lock(){let _=c.execute("UPDATE cloud_storages SET config=json_remove(config,'$.session_token') WHERE id=?1",params![s.id]);} } else { return first; } } else { return first; }
    ol_call_once(state,s,method,api,body,None,Vec::new()).await
}
pub(crate) fn clean_vfs_path(raw:&str,allow_root:bool)->Result<String,String> {
    let t=raw.trim(); if t.chars().any(|c|c.is_control()||c=='\\') { return Err("路径不能包含控制字符或反斜杠".into()); } if !t.starts_with('/') { return Err("OpenList 路径必须以 / 开头".into()); } if t.len()>1024 { return Err("路径过长".into()); }
    if t.split('/').any(|part|part==".."||part=="."){return Err("路径不能包含 . 或 .. 段".into());}
    let out=t.trim_end_matches('/').to_string(); if out.is_empty()&&!allow_root{return Err("不能使用根目录作为文件路径".into());} Ok(if out.is_empty(){"/".into()}else{out})
}
pub(crate) async fn list_openlist_entries(state:&AppState,storage_id:&str,path:&str)->Result<Vec<Value>,String>{
    let s=get_storage(&state.db,storage_id).map_err(|e|e.to_string())?.ok_or_else(||"存储连接不存在".to_string())?; if s.kind!="openlist"{return Err("来源必须选择 OpenList 存储连接".into());} if !s.enabled{return Err("OpenList 存储连接已停用".into());}
    let path=clean_vfs_path(path,true)?; let mut entries=Vec::new(); let mut page=1u32; let mut total=i64::MAX;
    while ((page as i64)-1)*500<total && page<=200 { let v=ol_call(state,&s,reqwest::Method::POST,"/api/fs/list",Some(&json!({"path":path,"refresh":false,"page":page,"per_page":500}))).await.map_err(|e|redact(&s,&e))?; total=v.get("total").and_then(Value::as_i64).unwrap_or(0); let Some(content)=v.get("content").and_then(Value::as_array) else {break;}; if content.is_empty(){break;} for e in content { entries.push(json!({"name":e.get("name").and_then(Value::as_str).unwrap_or(""),"size":e.get("size").and_then(Value::as_i64).unwrap_or(0),"is_dir":e.get("is_dir").and_then(Value::as_bool).unwrap_or(false),"modified":e.get("modified").and_then(Value::as_str).unwrap_or("")})); } if (entries.len() as i64)>=total {break;} page+=1; }
    Ok(entries)
}
pub async fn check_storage(state:&AppState,id:&str)->Result<Value,String> {
    let s=get_storage(&state.db,id).map_err(|e|e.to_string())?.ok_or_else(||"存储连接不存在".to_string())?; if !s.enabled{return Err("存储连接已停用".into());}
    let result:Result<Value,String>=async { match s.kind.as_str() {
        "openlist" => { let me=ol_call(state,&s,reqwest::Method::GET,"/api/me",None).await?; let name=me.get("username").or_else(||me.get("name").and_then(|_|None)).and_then(Value::as_str).unwrap_or("已认证"); Ok(json!({"Kind":"openlist","Account":name,"Mode":if cfg_str(&s.config,"auth_mode")=="password"{"password"}else{"token"}})) },
        "cloud115" => { let info=cloud115_request(state,&s,reqwest::Method::GET,"/open/user/info",None).await?; let d=info.get("data").unwrap_or(&Value::Null); Ok(json!({"Kind":"cloud115","Account":d.get("user_name").and_then(Value::as_str).unwrap_or("已认证"),"UserId":d.get("user_id").map(|v|v.to_string()).unwrap_or_default(),"Space":d.get("rt_space_info").cloned().unwrap_or(Value::Null)})) },
        _ => Err("不支持的存储类型".into()),
    }}.await;
    match &result { Ok(_)=>set_check(&state.db,id,None), Err(e)=>set_check(&state.db,id,Some(&redact(&s,e))) }; result
}
pub async fn check_storage_api(State(state):State<Arc<AppState>>,Extension(ctx):Extension<crate::auth::AuthCtx>,AxPath(id):AxPath<String>)->AppResult<Json<Value>> { admin_only(&ctx)?; let check=check_storage(&state,&id).await.map_err(|e|{let safe=if let Ok(Some(s))=get_storage(&state.db,&id){redact(&s,&e)}else{e.clone()};AppError::BadRequest(safe)})?; Ok(Json(json!({"Ok":true,"Check":check}))) }
pub async fn list_storage_api(State(state):State<Arc<AppState>>,Extension(ctx):Extension<crate::auth::AuthCtx>,AxPath(id):AxPath<String>,Query(q):Query<std::collections::HashMap<String,String>>)->AppResult<Json<Value>> { admin_only(&ctx)?; let s=get_storage(&state.db,&id)?.ok_or_else(||AppError::NotFound("存储连接不存在".into()))?; if s.kind!="openlist"{return Err(AppError::BadRequest("只有 OpenList 连接支持目录浏览；115 请填写官方目录 ID".into()));} let path=clean_vfs_path(q.get("path").map(String::as_str).unwrap_or("/"),true).map_err(AppError::BadRequest)?; let mut entries=Vec::new(); let mut page=1u32; let mut total=i64::MAX;
    while ((page as i64)-1)*200 < total && page<=500 { let v=ol_call(&state,&s,reqwest::Method::POST,"/api/fs/list",Some(&json!({"path":path,"refresh":false,"page":page,"per_page":200}))).await.map_err(|e|AppError::BadRequest(redact(&s,&e)))?; total=v.get("total").and_then(Value::as_i64).unwrap_or(0); let Some(content)=v.get("content").and_then(Value::as_array) else {break;}; if content.is_empty(){break;} for e in content { entries.push(json!({"Name":e.get("name").and_then(Value::as_str).unwrap_or(""),"Size":e.get("size").and_then(Value::as_i64).unwrap_or(0),"IsDir":e.get("is_dir").and_then(Value::as_bool).unwrap_or(false),"Modified":e.get("modified").and_then(Value::as_str).unwrap_or(""),"Type":e.get("type").and_then(Value::as_i64).unwrap_or(0)})); } if (entries.len() as i64)>=total {break;} page+=1; }
    Ok(Json(json!({"Path":path,"Total":entries.len(),"Entries":entries})))
}

fn sanitize_remote_name(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c }).collect();
    let trimmed = s.trim().trim_matches('.').trim();
    let out: String = trimmed.chars().take(180).collect();
    if out.is_empty() { "media.bin".into() } else { out }
}
fn encoded_vfs_path(path:&str)->String { path.split('/').map(|p|utf8_percent_encode(p,NON_ALPHANUMERIC).to_string()).collect::<Vec<_>>().join("/") }
fn parent_vfs(path:&str)->(String,String) { let idx=path.rfind('/').unwrap_or(0); let parent=if idx==0{"/".to_string()}else{path[..idx].to_string()}; (parent,path[idx+1..].to_string()) }
/// Resolve a fresh raw URL only at the moment of access; never persist or forward the OpenList token.
pub async fn resolve_openlist(state:&AppState,storage_id:&str,path:&str)->Result<(String,Vec<(String,String)>),String> {
    let s=get_storage(&state.db,storage_id).map_err(|e|e.to_string())?.ok_or_else(||"OpenList 存储连接不存在".to_string())?; if !s.enabled{return Err("OpenList 存储连接已停用".into());}
    let path=clean_vfs_path(path,false)?; let v=ol_call(state,&s,reqwest::Method::POST,"/api/fs/get",Some(&json!({"path":path}))).await.map_err(|e|redact(&s,&e))?;
    if v.get("is_dir").and_then(Value::as_bool)==Some(true){return Err("OpenList 目标指向目录而不是媒体文件".into());}
    let raw=v.get("raw_url").and_then(Value::as_str).filter(|u|!u.is_empty()).ok_or_else(||"OpenList 未返回可访问的文件直链（请检查驱动与文件状态）".to_string())?;
    let u=url::Url::parse(raw).map_err(|_|"OpenList 返回的读取地址不是有效 URL".to_string())?; if !matches!(u.scheme(),"http"|"https"){return Err("OpenList 返回了不受支持的读取地址协议".into());}
    let mut headers=Vec::new(); if let Some(map)=v.get("header").and_then(Value::as_object){for (k,val) in map {if let Some(text)=val.as_str(){if !k.chars().any(|c|c.is_control()||c==':')&&!text.chars().any(|c|c.is_control()||c=='\r'||c=='\n'){headers.push((k.clone(),text.to_string()));}}}}
    Ok((raw.to_string(),headers))
}
async fn ol_upload(state:&AppState,s:&Storage,filename:&str,local:&Path,target_hint:&str)->Result<Uploaded,String> {
    let dir=clean_vfs_path(if target_hint.trim().is_empty(){"/Lumen"}else{target_hint.trim()},true)?; let full=if dir=="/"{format!("/{filename}")}else{format!("{dir}/{filename}")};
    let meta=tokio::fs::metadata(local).await.map_err(|e|format!("读取暂存文件信息失败：{e}"))?; if !meta.is_file(){return Err("待上传暂存路径不是普通文件".into());}
    let size=meta.len(); let base=openlist_base(s)?; let token=ol_token(state,s).await?;
    let client=reqwest::Client::builder().connect_timeout(Duration::from_secs(20)).timeout(Duration::from_secs(state.config.download_timeout_secs.max(120))).build().map_err(|e|redact(s,&e.to_string()))?;
    let file=tokio::fs::File::open(local).await.map_err(|e|format!("无法打开待上传暂存文件：{e}"))?; let stream=tokio_util::io::ReaderStream::new(file);
    let url=format!("{base}/api/fs/put"); let req=client.put(url).header(AUTHORIZATION,reqwest::header::HeaderValue::from_str(&token).map_err(|_|"OpenList 令牌格式无效".to_string())?).header("File-Path",encoded_vfs_path(&full)).header("Overwrite","false").header("Content-Type","application/octet-stream").header("X-File-Size",size.to_string()).header("Content-Length",size.to_string()).body(reqwest::Body::wrap_stream(stream));
    let resp=req.send().await.map_err(|e|format!("OpenList 上传请求失败：{}",redact(s,&e.to_string())))?; let status=resp.status(); let text=resp.text().await.map_err(|e|format!("OpenList 上传响应读取失败：{}",redact(s,&e.to_string())))?;
    let v:Value=serde_json::from_str(&text).map_err(|_|format!("OpenList 上传返回非 JSON（HTTP {}）",status.as_u16()))?; let code=v.get("code").and_then(Value::as_i64).unwrap_or(if status.is_success(){200}else{status.as_u16() as i64});
    if code!=200 { let msg=v.get("message").and_then(Value::as_str).unwrap_or("上传被拒绝"); return Err(format!("OpenList 上传失败 {code}{}：{}",if code==403{"（权限不足、驱动不支持或目标目录不存在/文件已存在）"}else if code==405{"（当前驱动不支持上传）"}else{""},redact(s,msg))); }
    let check=ol_call(state,s,reqwest::Method::POST,"/api/fs/get",Some(&json!({"path":full}))).await.map_err(|e|redact(s,&e))?; let got=check.get("size").and_then(Value::as_u64).unwrap_or(u64::MAX); if check.get("is_dir").and_then(Value::as_bool)==Some(true)||got!=size{return Err(format!("上传后远端校验尺寸不一致（期望 {size} 字节，读取 {got} 字节）"));}
    Ok(Uploaded{remote_path:full.clone(),remote_id:full,remote_size:size,provider:"openlist".into()})
}
fn remote_key(storage_id:&str,provider:&str,locator:&str)->String { json!({"storage_id":storage_id,"provider":provider,"locator":locator}).to_string() }
fn parse_remote_key(key:&str)->Result<(String,String,String),String>{let v:Value=serde_json::from_str(key).map_err(|_|"远端归属记录格式无效".to_string())?;Ok((v.get("storage_id").and_then(Value::as_str).ok_or("缺少存储连接")?.to_string(),v.get("provider").and_then(Value::as_str).ok_or("缺少存储类型")?.to_string(),v.get("locator").and_then(Value::as_str).ok_or("缺少远端定位信息")?.to_string()))}
/// Delete only the exact owned remote object after rechecking size. Returns (freed bytes, existed).
pub async fn delete_remote(state:&AppState,key:&str)->Result<(u64,bool),String>{
    let (sid,provider,locator)=parse_remote_key(key)?; let s=get_storage(&state.db,&sid).map_err(|e|e.to_string())?.ok_or_else(||"远端归属连接已不存在".to_string())?; if !s.enabled{return Err("远端存储连接已停用，无法核验并回收临时文件".into());}
    match provider.as_str() {
        "openlist"=>{let path=clean_vfs_path(&locator,false)?; let got=ol_call(state,&s,reqwest::Method::POST,"/api/fs/get",Some(&json!({"path":path}))).await; let v=match got {Ok(v)=>v,Err(e)=>{let low=e.to_ascii_lowercase();if low.contains("not found")||low.contains("not exist")||low.contains("no such")||e.contains("不存在"){return Ok((0,false));}return Err(redact(&s,&e));}}; if v.get("is_dir").and_then(Value::as_bool)==Some(true){return Err("安全拒绝：远端归属路径变成了目录".into());} let size=v.get("size").and_then(Value::as_u64).ok_or_else(||"无法核验远端副本尺寸，安全拒绝删除".to_string())?; let (dir,name)=parent_vfs(&path); let _=ol_call(state,&s,reqwest::Method::POST,"/api/fs/remove",Some(&json!({"dir":dir,"names":[name]}))).await.map_err(|e|redact(&s,&e))?; Ok((size,true))},
        "cloud115" | "cloud115_upload"=>{let loc:Value=serde_json::from_str(&locator).map_err(|_|"115 归属记录无效".to_string())?; let folder=loc.get("folder_id").and_then(Value::as_str).ok_or("缺少 115 目录")?; let fid=loc.get("file_id").and_then(Value::as_str).ok_or("缺少 115 file_id")?; let name=loc.get("name").and_then(Value::as_str).ok_or("缺少 115 名称")?; let expected=loc.get("size").and_then(Value::as_u64).ok_or("缺少 115 尺寸")?; let listed=cloud115_list_folder(state,&s,folder).await?; let found=listed.iter().find(|f|f.get("file_id").and_then(Value::as_str)==Some(fid)||f.get("fid").and_then(Value::as_str)==Some(fid)); let Some(found)=found else{return Ok((0,false));}; if found.get("name").and_then(Value::as_str)!=Some(name)||found.get("file_size").or_else(||found.get("size")).and_then(Value::as_u64)!=Some(expected){return Err("安全拒绝：115 远端条目的名称或尺寸已变化".into());} let _=cloud115_request(state,&s,reqwest::Method::POST,"/open/ufile/delete",Some(&[("file_ids",fid.to_string()),("parent_id",folder.to_string())])).await.map_err(|e|redact(&s,&e))?; Ok((expected,true))},
        _=>Err("不支持的远端归属类型".into()),
    }
}

fn c115_error(s:&Storage,v:&Value,_status:u16)->String { let code=v.get("code").or_else(||v.get("errno")).map(|x|x.to_string()).unwrap_or_default(); let msg=v.get("message").or_else(||v.get("error")).and_then(Value::as_str).unwrap_or("请求被拒绝"); let hint=match code.trim_matches('"'){"40140125"|"40140126"|"40140123"=>"（访问令牌无效或已过期，请刷新授权）",_=>""}; format!("115 开放平台错误 {}{}：{}",code,hint,redact(s,msg)) }
async fn cloud115_request(_state:&AppState,s:&Storage,method:reqwest::Method,path:&str,args:Option<&[(&str,String)]>)->Result<Value,String> {
    let base={let b=cfg_str(&s.config,"api_base");if b.is_empty(){"https://proapi.115.com".to_string()}else{valid_http_url(b).map_err(|e|redact(s,&e))?}}; let token=cfg_str(&s.config,"access_token"); if token.is_empty(){return Err("115 连接缺少开放平台访问令牌".into());}
    let client=api_client(45).map_err(|e|e.to_string())?; let mut req=client.request(method.clone(),format!("{base}{path}")).bearer_auth(token); if method==reqwest::Method::POST||method==reqwest::Method::PUT { if let Some(a)=args{req=req.form(a);} }
    let resp=req.send().await.map_err(|e|format!("115 开放平台请求失败：{}",redact(s,&e.to_string())))?; let status=resp.status().as_u16(); let text=resp.text().await.map_err(|e|format!("115 响应读取失败：{}",redact(s,&e.to_string())))?;
    let v:Value=serde_json::from_str(&text).map_err(|_|format!("115 返回了非 JSON 响应（HTTP {status}）"))?; if status==401||status>=500||v.get("state").and_then(Value::as_bool)==Some(false)||v.get("code").and_then(Value::as_i64).map(|c|c!=0&&c!=200).unwrap_or(false) { return Err(c115_error(s,&v,status)); } Ok(v)
}
/// The official listing uses compact keys on real accounts (fid/fn/fs/pc); local mocks and older
/// gateways use long names. Normalize into canonical fields without discarding the original keys.
fn normalize_cloud115_entry(mut f:Value)->Value{
    if let Some(o)=f.as_object_mut(){
        if !o.contains_key("file_id"){if let Some(v)=o.get("fid").cloned(){o.insert("file_id".into(),v);}}
        if !o.contains_key("name"){if let Some(v)=o.get("fn").cloned(){o.insert("name".into(),v);}}
        if !o.contains_key("file_name"){let v=o.get("name").cloned();if let Some(v)=v{o.insert("file_name".into(),v);}}
        if !o.contains_key("file_size"){if let Some(v)=o.get("fs").cloned(){o.insert("file_size".into(),v);}}
        if !o.contains_key("size"){let v=o.get("file_size").cloned();if let Some(v)=v{o.insert("size".into(),v);}}
        if !o.contains_key("pick_code"){if let Some(v)=o.get("pc").cloned(){o.insert("pick_code".into(),v);}}
    }
    f
}
async fn cloud115_list_folder(state:&AppState,s:&Storage,folder:&str)->Result<Vec<Value>,String>{
    let mut all=Vec::new(); let mut offset=0i64; for _ in 0..100 { let v=cloud115_request(state,s,reqwest::Method::GET,&format!("/open/ufile/files?cid={}&limit=1150&offset={offset}&show_dir=0",folder),None).await?; let arr=v.get("data").and_then(Value::as_array).cloned().or_else(||v.pointer("/data/list").and_then(Value::as_array).cloned()).unwrap_or_default(); if arr.is_empty(){break;} let n=arr.len(); all.extend(arr.into_iter().map(normalize_cloud115_entry)); if n<1150{break;} offset+=n as i64; } Ok(all)
}
fn file_sha1(path:&Path)->Result<String,String>{use std::io::Read;let mut f=std::fs::File::open(path).map_err(|e|format!("读取暂存文件失败：{e}"))?;let mut h=Sha1::new();let mut buf=vec![0u8;256*1024];loop{let n=f.read(&mut buf).map_err(|e|format!("计算校验值失败：{e}"))?;if n==0{break;}h.update(&buf[..n]);}Ok(hex::encode(h.finalize()))}
fn file_sha1_range(path:&Path,start:u64,end:u64)->Result<String,String>{use std::io::{Read,Seek,SeekFrom};let mut f=std::fs::File::open(path).map_err(|e|format!("读取签名区间失败：{e}"))?;f.seek(SeekFrom::Start(start)).map_err(|e|format!("定位签名区间失败：{e}"))?;let mut left=end.saturating_sub(start).saturating_add(1);let mut h=Sha1::new();let mut buf=vec![0u8;128*1024];while left>0{let want=left.min(buf.len() as u64) as usize;let n=f.read(&mut buf[..want]).map_err(|e|format!("读取签名区间失败：{e}"))?;if n==0{return Err("签名区间超出文件长度".into());}h.update(&buf[..n]);left-=n as u64;}Ok(hex::encode(h.finalize()).to_ascii_uppercase())}
async fn c115_init(token:&str,base:&str,file_name:&str,size:u64,sha1:&str,target:&str,extra:Option<(&str,&str)>)->Result<Value,String>{
    let mut form=Form::new().text("file_name",file_name.to_string()).text("file_size",size.to_string()).text("target",target.to_string()).text("fileid",sha1.to_string());if let Some((k,v))=extra{form=form.text(k.to_string(),v.to_string());}
    let client=reqwest::Client::builder().connect_timeout(Duration::from_secs(20)).timeout(Duration::from_secs(90)).build().map_err(|e|e.to_string())?; let resp=client.post(format!("{base}/open/upload/init")).bearer_auth(token).multipart(form).send().await.map_err(|e|scrub_http(&e.to_string()))?; let status=resp.status().as_u16(); let text=resp.text().await.map_err(|e|scrub_http(&e.to_string()))?; serde_json::from_str::<Value>(&text).map_err(|_|format!("115 上传初始化返回非 JSON（HTTP {status}）"))
}
fn oss_time()->String{let raw=time::OffsetDateTime::now_utc().format(&time::format_description::well_known::Rfc2822).unwrap_or_default();raw.strip_suffix("+0000").map(|s|format!("{s}GMT")).unwrap_or(raw)}
fn oss_signature(secret:&str,method:&str,content_type:&str,date:&str,headers:&[(String,String)],resource:&str)->Result<String,String>{
    let mut hs:Vec<(String,String)>=headers.iter().filter(|(k,_)|k.to_ascii_lowercase().starts_with("x-oss-")).map(|(k,v)|(k.to_ascii_lowercase(),v.clone())).collect();hs.sort_by(|a,b|a.0.cmp(&b.0));
    let mut str=format!("{method}\n\n{content_type}\n{date}\n");for (k,v) in &hs{str.push_str(k);str.push(':');str.push_str(v);str.push('\n');}str.push_str(resource);
    let mut mac=<Hmac<Sha1> as Mac>::new_from_slice(secret.as_bytes()).map_err(|_|"无法初始化 OSS 签名".to_string())?;mac.update(str.as_bytes());Ok(base64::engine::general_purpose::STANDARD.encode(mac.finalize().into_bytes()))
}
async fn oss_multipart_upload(state:&AppState,s:&Storage,local:&Path,meta:&Value,ak:&str,sk:&str,security_token:&str)->Result<String,String>{
    let endpoint=meta.get("endpoint").and_then(Value::as_str).filter(|x|!x.is_empty()).ok_or_else(||"115 初始化未返回上传 endpoint".to_string())?.trim_end_matches('/'); let endpoint=if endpoint.starts_with("http://")||endpoint.starts_with("https://"){endpoint.to_string()}else{format!("https://{endpoint}")}; let bucket=meta.get("bucket").and_then(Value::as_str).unwrap_or(""); let object=meta.get("object").and_then(Value::as_str).filter(|x|!x.is_empty()).ok_or_else(||"115 初始化未返回对象路径".to_string())?; let path=if object.starts_with('/'){object.to_string()}else{format!("/{object}")}; let url=format!("{endpoint}{path}"); let resource=format!("/{bucket}{path}");
    let client=reqwest::Client::builder().connect_timeout(Duration::from_secs(20)).timeout(Duration::from_secs(state.config.download_timeout_secs.max(120))).build().map_err(|e|scrub_http(&e.to_string()))?; let sec=vec![("x-oss-security-token".to_string(),security_token.to_string())];
    let date=oss_time(); let sig=oss_signature(sk,"POST","application/octet-stream",&date,&sec,&format!("{resource}?uploads"))?; let resp=client.post(format!("{url}?uploads")).header("Date",&date).header("Content-Type","application/octet-stream").header("x-oss-security-token",security_token).header("Authorization",format!("OSS {ak}:{sig}")).body(Vec::<u8>::new()).send().await.map_err(|e|format!("115 OSS 创建分片上传失败：{}",scrub_http(&e.to_string())))?; let status=resp.status(); let text=resp.text().await.map_err(|e|scrub_http(&e.to_string()))?; if !status.is_success(){return Err(format!("115 OSS 初始化分片失败（HTTP {}）：{}",status.as_u16(),scrub_http(&text.chars().take(240).collect::<String>())));} let xml=roxmltree::Document::parse(&text).map_err(|_|"115 OSS 初始化响应 XML 无效".to_string())?; let upload_id=xml.descendants().find(|n|n.has_tag_name("UploadId")).and_then(|n|n.text()).map(str::trim).filter(|s|!s.is_empty()).ok_or_else(||"115 OSS 未返回 UploadId".to_string())?.to_string();
    let total=tokio::fs::metadata(local).await.map_err(|e|format!("读取暂存文件失败：{e}"))?.len(); let chunk_mib=meta.get("_chunk_mib").and_then(Value::as_u64).unwrap_or(s.config.get("chunk_mib").and_then(Value::as_u64).unwrap_or(8)).clamp(1,64); let chunk_size=(chunk_mib*1024*1024) as usize;
    let mut parts=String::new(); let mut number=1u32; let mut f=tokio::fs::File::open(local).await.map_err(|e|format!("打开暂存文件失败：{e}"))?; let mut left=total;
    let abort_url=format!("{url}?uploadId={}",utf8_percent_encode(&upload_id,NON_ALPHANUMERIC));
    while left>0 { let n=left.min(chunk_size as u64) as usize;let mut buf=vec![0u8;n];use tokio::io::AsyncReadExt;if let Err(e)=f.read_exact(&mut buf).await{let _=client.delete(abort_url.clone()).send().await;return Err(format!("读取上传分片失败：{e}"));}
        let query=format!("partNumber={number}&uploadId={}",utf8_percent_encode(&upload_id,NON_ALPHANUMERIC));let date=oss_time();let sig=oss_signature(sk,"PUT","application/octet-stream",&date,&sec,&format!("{resource}?{query}"))?;let r=client.put(format!("{url}?{query}")).header("Date",&date).header("Content-Type","application/octet-stream").header("x-oss-security-token",security_token).header("Authorization",format!("OSS {ak}:{sig}")).body(buf).send().await;
        match r { Ok(resp) if resp.status().is_success()=>{let etag=resp.headers().get("etag").and_then(|h|h.to_str().ok()).map(str::to_string).ok_or_else(||"115 OSS 分片响应缺少 ETag".to_string())?;parts.push_str(&format!("<Part><PartNumber>{number}</PartNumber><ETag>{}</ETag></Part>",etag.replace('&',"&amp;").replace('<',"&lt;")));},Ok(resp)=>{let st=resp.status();let body=resp.text().await.unwrap_or_default();let _=client.delete(format!("{url}?uploadId={}",utf8_percent_encode(&upload_id,NON_ALPHANUMERIC))).header("x-oss-security-token",security_token).send().await;return Err(format!("115 OSS 上传分片 {number} 失败（HTTP {}）：{}",st.as_u16(),scrub_http(&body.chars().take(200).collect::<String>())));},Err(e)=>return Err(format!("115 OSS 上传分片 {number} 中断：{}",scrub_http(&e.to_string()))) }
        left-=n as u64; number+=1;
    }
    let mut oss_headers=sec.clone();if let Some(cb)=meta.get("callback").and_then(Value::as_object){for (key,header_name) in [("callback","x-oss-callback"),("callback_var","x-oss-callback-var")]{if let Some(text)=cb.get(key).and_then(Value::as_str).filter(|x|!x.is_empty()){oss_headers.push((header_name.to_string(),base64::engine::general_purpose::STANDARD.encode(text.as_bytes())));}}}
    let complete_xml=format!("<CompleteMultipartUpload>{parts}</CompleteMultipartUpload>");let date=oss_time();let sig=oss_signature(sk,"POST","application/xml",&date,&oss_headers,&format!("{resource}?uploadId={upload_id}"))?;let mut req=client.post(format!("{url}?uploadId={}",utf8_percent_encode(&upload_id,NON_ALPHANUMERIC))).header("Date",&date).header("Content-Type","application/xml").header("Authorization",format!("OSS {ak}:{sig}")).body(complete_xml);for (k,v) in &oss_headers{req=req.header(k,v);}let resp=req.send().await.map_err(|e|format!("115 合并分片请求失败：{}",scrub_http(&e.to_string())))?;let st=resp.status();let text=resp.text().await.map_err(|e|scrub_http(&e.to_string()))?;if !st.is_success()||text.contains("<Error>"){return Err(format!("115 合并分片失败（HTTP {}）：{}",st.as_u16(),scrub_http(&text.chars().take(240).collect::<String>())));}Ok(path)
}
fn token_field(d:&Value,names:&[&str])->Option<String>{d.as_object().and_then(|o|o.iter().find(|(k,_)|names.iter().any(|n|k.eq_ignore_ascii_case(n))).and_then(|(_,v)|v.as_str()).map(str::to_string))}
async fn cloud115_upload(state:&AppState,s:&Storage,filename:&str,local:&Path,target_hint:&str)->Result<Uploaded,String>{
    let folder=if target_hint.trim().is_empty(){let f=cfg_str(&s.config,"folder_id");if f.is_empty(){"0"}else{f}}else{target_hint.trim()};let digits=folder.strip_prefix("U_1_").unwrap_or(folder);if digits.len()>20||digits.is_empty()||!digits.chars().all(|c|c.is_ascii_digit()){return Err("115 目标目录请填写纯数字目录 ID（根目录 0）或 U_1_<数字>".into());}let target=format!("U_1_{digits}");let size=tokio::fs::metadata(local).await.map_err(|e|format!("读取暂存文件失败：{e}"))?.len();if size==0{return Err("不向云端上传空文件".into());}
    let base={let b=cfg_str(&s.config,"api_base");if b.is_empty(){"https://proapi.115.com".to_string()}else{valid_http_url(b).map_err(|e|redact(s,&e))?}};let token=cfg_str(&s.config,"access_token");let sha1=file_sha1(local).map_err(|e|redact(s,&e))?;
    let mut body=c115_init(token,&base,filename,size,&sha1,&target,None).await.map_err(|e|redact(s,&e))?;if body.get("state").and_then(Value::as_bool)==Some(false){return Err(redact(s,&c115_error(s,&body,200)));}
    let mut data=body.get("data").cloned().unwrap_or(Value::Null);let status=data.get("status").and_then(Value::as_i64).unwrap_or(-1);
    if status!=1&&status!=2 { if let (Some(key),Some(check))=(data.get("sign_key").and_then(Value::as_str),data.get("sign_check").and_then(Value::as_str)){if let Some((a,b))=check.split_once('-'){if let (Ok(start),Ok(end))=(a.parse::<u64>(),b.parse::<u64>()){let val=file_sha1_range(local,start,end).map_err(|e|redact(s,&e))?;body=c115_init(token,&base,filename,size,&sha1,&target,Some((key,&val))).await.map_err(|e|redact(s,&e))?;data=body.get("data").cloned().unwrap_or(Value::Null);}}}}
    let status=data.get("status").and_then(Value::as_i64).unwrap_or(-1);
    if status==2 { let fid=data.get("file_id").or_else(||data.get("fid")).and_then(Value::as_str).map(str::to_string); if fid.is_none(){return Err("115 报告上传优化完成但未返回 file_id；未重复上传，请稍后重试核验".into());} return finalize_verified_115(state,s,filename,digits,size,fid).await; }
    if status!=1{return Err(redact(s,&format!("115 上传初始化未就绪（status={status}，code={}，message={}）",data.get("code").map(|v|v.to_string()).unwrap_or_default(),data.get("message").and_then(Value::as_str).unwrap_or(""))));}
    let object=data.get("object").and_then(Value::as_str).ok_or_else(||"115 上传初始化缺少 object".to_string())?; if !object.ends_with(filename)&&!object.contains(filename){return Err(redact(s,"115 返回的对象路径与待上传文件名不一致，已中止"));}
    let gettok=cloud115_request(state,s,reqwest::Method::GET,"/open/upload/get_token?upload_v2=1",None).await.map_err(|e|redact(s,&e))?;let td=gettok.get("data").unwrap_or(&Value::Null);let ak=token_field(td,&["AccessKeyId"]).ok_or_else(||"115 临时上传凭据缺少 AccessKeyId".to_string())?;let sk=token_field(td,&["AccessKeySecret"]).ok_or_else(||"115 临时上传凭据缺少 AccessKeySecret".to_string())?;let stoken=token_field(td,&["SecurityToken"]).ok_or_else(||"115 临时上传凭据缺少 SecurityToken".to_string())?;
    let mut meta=data.clone();meta["_chunk_mib"]=json!(s.config.get("chunk_mib").and_then(Value::as_u64).unwrap_or(8)); let _path=oss_multipart_upload(state,s,local,&meta,&ak,&sk,&stoken).await.map_err(|e|redact(s,&e))?; finalize_verified_115(state,s,filename,digits,size,None).await
}
fn cloud115_text<'a>(f:&'a Value,keys:&[&str])->Option<&'a str>{keys.iter().find_map(|k|f.get(*k).and_then(Value::as_str).map(str::trim).filter(|s|!s.is_empty()))}
fn cloud115_file_id(f:&Value)->Option<&str>{cloud115_text(f,&["file_id","fid"])}
fn cloud115_size(f:&Value)->Option<u64>{f.get("file_size").or_else(||f.get("size")).and_then(Value::as_u64)}

/// A completed upload is playable only with the list's pick_code, which is distinct from file_id.
/// Persist it only inside the private remote locator; never expose it in transfer/job views.
fn verified_upload_locator_115(f:&Value,folder:&str,filename:&str,size:u64,expected_fid:Option<&str>)->Result<String,String>{
    if cloud115_text(f,&["name"])!=Some(filename)||cloud115_size(f)!=Some(size){return Err("115 上传条目名称或尺寸与待核验文件不一致".into());}
    let pick=cloud115_text(f,&["pick_code"]).ok_or_else(||"115 已上传，但列表尚未返回该条目的播放标识".to_string())?;
    let fid=cloud115_file_id(f).or(expected_fid).ok_or_else(||"115 列表条目缺少 file_id".to_string())?;
    Ok(json!({"folder_id":folder,"file_id":fid,"pick_code":pick,"name":filename,"size":size}).to_string())
}

async fn finalize_verified_115(state:&AppState,s:&Storage,filename:&str,folder:&str,size:u64,expected_fid:Option<String>)->Result<Uploaded,String>{
    let mut problem=None;
    for attempt in 0..6 {
        let list=cloud115_list_folder(state,s,folder).await.map_err(|e|redact(s,&e))?;
        let found=list.iter().find(|f|{
            let id_matches=match &expected_fid{Some(id)=>cloud115_file_id(f)==Some(id.as_str())||cloud115_text(f,&["pick_code"])==Some(id.as_str()),None=>true};
            id_matches&&cloud115_text(f,&["name"])==Some(filename)&&cloud115_size(f)==Some(size)
        });
        if let Some(f)=found{
            match verified_upload_locator_115(f,folder,filename,size,expected_fid.as_deref()){
                Ok(rc)=>return Ok(Uploaded{remote_path:format!("U_1_{folder}/{filename}"),remote_id:rc,remote_size:size,provider:"cloud115_upload".into()}),
                Err(e)=>problem=Some(e),
            }
        }
        if attempt<5{tokio::time::sleep(Duration::from_millis(600)).await;}
    }
    Err(problem.unwrap_or_else(||"115 上传后尚未在目标目录核对到同尺寸文件；暂存保留，重试前请先检查云端，避免重复上传".into()))
}

/// Upload a staged file to the configured user-owned backend; never reports provider credentials.
pub async fn upload(state:&AppState,storage_id:&str,filename:&str,local:&Path,target_hint:&str)->Result<Uploaded,String>{
    let s=get_storage(&state.db,storage_id).map_err(|e|e.to_string())?.ok_or_else(||"目标存储连接不存在".to_string())?;if !s.enabled{return Err("目标存储连接已停用".into());}
    let filename=sanitize_remote_name(filename);
    match s.kind.as_str(){"openlist"=>ol_upload(state,&s,&filename,local,target_hint).await.map_err(|e|redact(&s,&e)),"cloud115"=>cloud115_upload(state,&s,&filename,local,target_hint).await.map_err(|e|redact(&s,&e)),_=>Err("不支持的存储类型".into())}
}
/// Resolve a playable official download URL. New locators already carry pick_code; legacy
/// v0.5.0 locators are upgraded by a read-only, name/size-checked lookup in their original folder.
fn legacy_locator_pick_115(list:&[Value],loc:&Value)->Result<String,String>{
    let fid=cloud115_file_id(loc).ok_or_else(||"115 上传条目缺少文件标识，无法刷新播放地址".to_string())?;
    let name=cloud115_text(loc,&["name"]).ok_or_else(||"115 上传条目缺少名称，无法刷新播放地址".to_string())?;
    let size=cloud115_size(loc).ok_or_else(||"115 上传条目缺少尺寸，无法刷新播放地址".to_string())?;
    let found=list.iter().find(|f|cloud115_file_id(f)==Some(fid)).ok_or_else(||"115 原上传条目已不在目标目录，无法刷新播放地址".to_string())?;
    if cloud115_text(found,&["name"])!=Some(name)||cloud115_size(found)!=Some(size){return Err("115 原上传条目的名称或尺寸已变化，无法刷新播放地址".into());}
    cloud115_text(found,&["pick_code"]).map(str::to_string).ok_or_else(||"115 列表未返回原上传条目的播放标识，无法刷新播放地址".to_string())
}
async fn cloud115_pick_for_resolve(state:&AppState,s:&Storage,loc:&Value)->Result<String,String>{
    if let Some(pick)=cloud115_text(loc,&["pick_code"]){return Ok(pick.to_string());}
    let folder=cloud115_text(loc,&["folder_id"]).ok_or_else(||"115 上传条目缺少目录信息，无法刷新播放地址".to_string())?;
    let list=cloud115_list_folder(state,s,folder).await?;
    legacy_locator_pick_115(&list,loc)
}
async fn resolve_cloud115_upload(state:&AppState,storage_id:&str,locator:&str)->Result<(String,Vec<(String,String)>),String>{
    let loc:Value=serde_json::from_str(locator).map_err(|_|"115 上传条目定位信息无效".to_string())?;
    let s=get_storage(&state.db,storage_id).map_err(|e|e.to_string())?.ok_or_else(||"115 存储连接不存在".to_string())?;
    if !s.enabled{return Err("115 存储连接已停用".into());}
    let pick=cloud115_pick_for_resolve(state,&s,&loc).await.map_err(|e|redact(&s,&e))?;
    let args=[("pick_code",pick)];
    let v=cloud115_request(state,&s,reqwest::Method::POST,"/open/ufile/downurl",Some(&args)).await.map_err(|e|redact(&s,&e))?;
    let url=find_download_url(&v).ok_or_else(||"115 未返回可播放下载地址".to_string())?;
    Ok((url,Vec::new()))
}
pub async fn resolve_remote(state:&AppState,storage_id:&str,provider:&str,locator:&str)->Result<(String,Vec<(String,String)>),String>{
    match provider {"openlist"=>resolve_openlist(state,storage_id,locator).await,"cloud115_upload"=>resolve_cloud115_upload(state,storage_id,locator).await,_=>Err("不支持的远端文件类型".into())}
}
fn find_download_url(v:&Value)->Option<String>{fn walk(v:&Value,out:&mut Option<String>){match v{Value::Object(m)=>{for (k,val) in m{if matches!(k.as_str(),"url"|"download_url"|"download_url_v2"){if let Some(s)=val.as_str(){if s.starts_with("http://")||s.starts_with("https://"){*out=Some(s.to_string());return;}}}walk(val,out);if out.is_some(){return;}}},Value::Array(a)=>for x in a{walk(x,out);if out.is_some(){return;}},_=>{}}}let mut out=None;walk(v,&mut out);out}
pub fn remote_locator(storage_id:&str,provider:&str,locator:&str)->String{remote_key(storage_id,provider,locator)}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verified_upload_locator_persists_distinct_pick_code_and_checks_identity() {
        let entry=json!({"file_id":"fid-1","pick_code":"pick-1","name":"Lumen.wav","file_size":3244});
        let rc=verified_upload_locator_115(&entry,"3590277448358430535","Lumen.wav",3244,Some("fid-1")).unwrap();
        let loc:Value=serde_json::from_str(&rc).unwrap();
        assert_eq!(loc["pick_code"],"pick-1");
        assert_eq!(loc["file_id"],"fid-1");
        assert_ne!(loc["file_id"],loc["pick_code"]);
        assert_eq!(loc["folder_id"],"3590277448358430535");
        assert_eq!(loc["size"],3244);
        let renamed=json!({"file_id":"fid-1","pick_code":"pick-1","name":"Other.wav","file_size":3244});
        assert!(verified_upload_locator_115(&renamed,"1","Lumen.wav",3244,Some("fid-1")).is_err());
        let resized=json!({"file_id":"fid-1","pick_code":"pick-1","name":"Lumen.wav","file_size":3245});
        assert!(verified_upload_locator_115(&resized,"1","Lumen.wav",3244,Some("fid-1")).is_err());
        let no_pick=json!({"file_id":"fid-1","name":"Lumen.wav","file_size":3244});
        assert!(verified_upload_locator_115(&no_pick,"1","Lumen.wav",3244,Some("fid-1")).is_err());
        let without_fid=json!({"pick_code":"pick-1","name":"Lumen.wav","file_size":3244});
        let recovered:Value=serde_json::from_str(&verified_upload_locator_115(&without_fid,"1","Lumen.wav",3244,Some("fid-1")).unwrap()).unwrap();
        assert_eq!(recovered["file_id"],"fid-1");
    }

    #[test]
    fn compact_official_listing_fields_are_normalized_without_hiding_pick_code() {
        let real=json!({"fid":"3590-real-fid","fn":"Lumen.wav","fs":3244,"pc":"3590-real-pick","sha1":"ABC","is_dir":0});
        let n=normalize_cloud115_entry(real);
        assert_eq!(n["file_id"],"3590-real-fid");
        assert_eq!(n["name"],"Lumen.wav");
        assert_eq!(n["file_name"],"Lumen.wav");
        assert_eq!(n["file_size"],3244);
        assert_eq!(n["size"],3244);
        assert_eq!(n["pick_code"],"3590-real-pick");
        assert_eq!(n["fn"],"Lumen.wav");
        let rc=verified_upload_locator_115(&n,"3590277448358430535","Lumen.wav",3244,Some("3590-real-fid")).unwrap();
        let loc:Value=serde_json::from_str(&rc).unwrap();
        assert_eq!(loc["pick_code"],"3590-real-pick");
        assert_eq!(loc["file_id"],"3590-real-fid");
        let old=json!({"folder_id":"3590277448358430535","file_id":"3590-real-fid","name":"Lumen.wav","size":3244});
        let listed=vec![normalize_cloud115_entry(json!({"fid":"3590-real-fid","fn":"Lumen.wav","fs":3244,"pc":"3590-real-pick"}))];
        assert_eq!(legacy_locator_pick_115(&listed,&old).unwrap(),"3590-real-pick");
        let no_pick=normalize_cloud115_entry(json!({"fid":"3590-real-fid","fn":"Lumen.wav","fs":3244}));
        assert!(verified_upload_locator_115(&no_pick,"1","Lumen.wav",3244,Some("3590-real-fid")).is_err());
        let renamed=normalize_cloud115_entry(json!({"fid":"3590-real-fid","fn":"Other.wav","fs":3244,"pc":"3590-real-pick"}));
        assert!(verified_upload_locator_115(&renamed,"1","Lumen.wav",3244,Some("3590-real-fid")).is_err());
    }

    #[test]
    fn legacy_locator_lookup_uses_listed_pick_code_only_after_exact_verification() {
        let loc=json!({"folder_id":"3590277448358430535","file_id":"fid-real","name":"Lumen.wav","size":3244});
        let list=vec![json!({"file_id":"fid-other","pick_code":"pick-wrong","name":"Lumen.wav","file_size":3244}),json!({"file_id":"fid-real","pick_code":"pick-real","name":"Lumen.wav","file_size":3244})];
        assert_eq!(legacy_locator_pick_115(&list,&loc).unwrap(),"pick-real");
        let mut renamed=list.clone(); renamed[1]["name"]=json!("Other.wav");
        assert!(legacy_locator_pick_115(&renamed,&loc).is_err());
        let mut resized=list.clone(); resized[1]["file_size"]=json!(3245);
        assert!(legacy_locator_pick_115(&resized,&loc).is_err());
        let mut no_pick=list.clone(); no_pick[1].as_object_mut().unwrap().remove("pick_code");
        assert!(legacy_locator_pick_115(&no_pick,&loc).is_err());
        let mut absent=list; absent.remove(1);
        assert!(legacy_locator_pick_115(&absent,&loc).is_err());
    }
}

