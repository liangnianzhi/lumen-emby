//! v0.5 resource transfer: fetch an authorized source to a private staging file, upload to the
//! user's storage, then expose the uploaded object as a lazy Emby link (never a third-party URL).
use crate::auth::AuthCtx;
use crate::automation::{Discovered, Source};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::timeutil::now_unix;
use crate::util::{is_audio_extension, is_video_extension, random_hex, stable_id};
use axum::body::Bytes;
use axum::extract::{Path as AxPath, State};
use axum::{Extension, Json};
use futures_util::StreamExt;
use reqwest::header::{HeaderName, HeaderValue};
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;

fn db_err(e: impl std::fmt::Display) -> AppError { AppError::Internal(format!("transfer database: {e}")) }
#[derive(Debug, Clone)]
pub struct TransferJob {
    pub id:String,pub source_id:Option<String>,pub storage_id:String,pub kind:String,pub title:String,pub source_url:String,pub headers:Value,pub file_name:String,pub target_path:Option<String>,pub library_id:String,pub retention:String,pub status:String,pub bytes_total:i64,pub bytes_done:i64,pub remote_path:Option<String>,pub remote_id:Option<String>,pub remote_size:Option<i64>,pub item_id:Option<String>,pub remote_owned:bool,pub attempts:i64,pub error:Option<String>,pub staging_path:Option<String>,pub created_at:i64,pub updated_at:i64,pub finished_at:Option<i64>,
}
fn row_job(row:&rusqlite::Row<'_>)->rusqlite::Result<TransferJob>{
    let h:String=row.get(6)?;let owned:Option<i64>=row.get(21)?;
    Ok(TransferJob{id:row.get(0)?,source_id:row.get(1)?,storage_id:row.get(2)?,kind:row.get(3)?,title:row.get(4)?,source_url:row.get(5)?,headers:serde_json::from_str(&h).unwrap_or_else(|_|json!({})),file_name:row.get(7)?,target_path:row.get(8)?,library_id:row.get(9)?,retention:row.get(10)?,status:row.get(11)?,bytes_total:row.get(12)?,bytes_done:row.get(13)?,remote_path:row.get(14)?,remote_id:row.get(15)?,remote_size:row.get(16)?,item_id:row.get(17)?,remote_owned:owned.unwrap_or(0)!=0,attempts:row.get(18)?,error:row.get(19)?,staging_path:row.get(20)?,created_at:row.get(22)?,updated_at:row.get(23)?,finished_at:row.get(24)?})
}
const COLS:&str="id,source_id,storage_id,kind,title,source_url,headers,file_name,target_path,library_id,retention,status,bytes_total,bytes_done,remote_path,remote_id,remote_size,item_id,attempts,error,staging_path,remote_owned,created_at,updated_at,finished_at";
pub fn init_schema(db:&crate::db::Db)->AppResult<()>{
    let c=db.conn.lock().map_err(|_|db_err("lock poisoned"))?;
    c.execute_batch("CREATE TABLE IF NOT EXISTS transfer_jobs (
      id TEXT PRIMARY KEY, source_id TEXT, storage_id TEXT NOT NULL, kind TEXT NOT NULL, title TEXT NOT NULL,
      source_url TEXT NOT NULL, headers TEXT NOT NULL DEFAULT '{}', file_name TEXT NOT NULL, target_path TEXT,
      library_id TEXT NOT NULL, retention TEXT NOT NULL DEFAULT 'keep', status TEXT NOT NULL DEFAULT 'queued',
      bytes_total INTEGER NOT NULL DEFAULT 0, bytes_done INTEGER NOT NULL DEFAULT 0,
      remote_path TEXT, remote_id TEXT, remote_size INTEGER, item_id TEXT, remote_owned INTEGER NOT NULL DEFAULT 0,
      attempts INTEGER NOT NULL DEFAULT 0, error TEXT, staging_path TEXT, dedupe_key TEXT UNIQUE NOT NULL,
      created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL, finished_at INTEGER
    );
    CREATE INDEX IF NOT EXISTS idx_transfer_status ON transfer_jobs(status,created_at);
    CREATE INDEX IF NOT EXISTS idx_transfer_item ON transfer_jobs(item_id);").map_err(db_err)?;Ok(())
}
fn list_jobs_raw(db:&crate::db::Db)->AppResult<Vec<TransferJob>>{let c=db.conn.lock().map_err(|_|db_err("lock poisoned"))?;let mut st=c.prepare(&format!("SELECT {COLS} FROM transfer_jobs ORDER BY created_at DESC LIMIT 500")).map_err(db_err)?;let rows=st.query_map([],row_job).map_err(db_err)?.collect::<rusqlite::Result<Vec<_>>>().map_err(db_err);rows}
fn get_job(db:&crate::db::Db,id:&str)->AppResult<Option<TransferJob>>{let c=db.conn.lock().map_err(|_|db_err("lock poisoned"))?;c.query_row(&format!("SELECT {COLS} FROM transfer_jobs WHERE id=?1"),params![id],row_job).optional().map_err(db_err)}
fn update_fields(state:&AppState,id:&str,fields:&[(&str,String)]){if fields.is_empty(){return;}let sets=fields.iter().enumerate().map(|(i,(k,_))|format!("{k}=?{}",i+2)).collect::<Vec<_>>().join(",");let sql=format!("UPDATE transfer_jobs SET {sets} WHERE id=?1");let Ok(c)=state.db.conn.lock()else{return;};let mut vals:Vec<rusqlite::types::Value>=vec![id.to_string().into()];for (_,v) in fields{vals.push(v.clone().into());}let _=c.execute(&sql,rusqlite::params_from_iter(vals));}
fn safe_err(message:&str)->String{let mut rest=message;let mut out=String::new();loop{let idx=match(rest.find("http://"),rest.find("https://")){(Some(a),Some(b))=>Some(a.min(b)),(Some(a),None)|(None,Some(a))=>Some(a),_=>None};let Some(i)=idx else{out.push_str(rest);break;};out.push_str(&rest[..i]);out.push_str("[地址已隐藏]");let tail=&rest[i..];rest=match tail.find(char::is_whitespace){Some(n)=>&tail[n..],None=>""};}out.chars().take(700).collect()}
fn sanitize_name(raw:&str)->String{let base=raw.rsplit(['/','\\']).next().unwrap_or("");let s:String=base.chars().map(|c|if c.is_control()||matches!(c,'/'|'\\'|':'|'*'|'?'|'"'|'<'|'>'|'|'){'_'}else{c}).collect();let out=s.trim().trim_matches('.').chars().take(180).collect::<String>();if out.is_empty(){"media.bin".into()}else{out}}
pub fn enqueue(state:&AppState,source_id:Option<&str>,storage_id:&str,kind:&str,dedupe:&str,title:&str,url:&str,headers:&Value,file_name:&str,target_path:Option<&str>,library_id:&str,retention:&str,size:i64)->AppResult<bool>{
    let storage=crate::cloud::get_storage(&state.db,storage_id)?.ok_or_else(||AppError::BadRequest("目标存储连接不存在".into()))?;if !storage.enabled{return Err(AppError::BadRequest("目标存储连接已停用".into()));}
    if !matches!(retention,"keep"|"ephemeral"){return Err(AppError::BadRequest("保留策略只支持 keep（保留）或 ephemeral（看完回收）".into()));}
    let library=state.db.get_library(library_id)?.ok_or_else(||AppError::BadRequest("目标媒体库不存在".into()))?;let ext=Path::new(file_name).extension().and_then(|s|s.to_str()).unwrap_or("").to_ascii_lowercase();let video=is_video_extension(&ext);let audio=is_audio_extension(&ext);let ok=match(library.collection_type.as_str(),video,audio){("movies"|"mixed",true,_)|("music"|"mixed",_,true)=>true,_=>false};if !ok{return Err(AppError::BadRequest(format!("文件扩展名 .{ext} 不能进入所选媒体库，请选择电影/音乐库或正确的文件名")));}
    let id=random_hex(12);let now=now_unix();let key=format!("transfer:{}:{dedupe}",source_id.unwrap_or("manual"));let c=state.db.conn.lock().map_err(|_|db_err("lock poisoned"))?;let tx=c.unchecked_transaction().map_err(db_err)?;
    let fresh=tx.execute("INSERT OR IGNORE INTO auto_seen(dedupe_key,created_at) VALUES (?1,?2)",params![key,now]).map_err(db_err)?;if fresh==0{tx.rollback().ok();return Ok(false);}
    tx.execute("INSERT INTO transfer_jobs(id,source_id,storage_id,kind,title,source_url,headers,file_name,target_path,library_id,retention,bytes_total,dedupe_key,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?14)",params![id,source_id,storage_id,kind,title.chars().take(240).collect::<String>(),url,headers.to_string(),file_name,target_path,library_id,retention,size.max(0),key,now]).map_err(db_err)?;tx.commit().map_err(db_err)?;Ok(true)
}
fn redact_failure(state:&AppState,job:&TransferJob,message:&str)->String{let mut msg=safe_err(message);if let Ok(Some(s))=crate::cloud::get_storage(&state.db,&job.storage_id){if let Some(m)=s.config.as_object(){for key in ["token","password","access_token","refresh_token","session_token"]{if let Some(v)=m.get(key).and_then(Value::as_str){if v.len()>=4{msg=msg.replace(v,"***");}}}}}if job.kind=="telegram"{if let Some(token)=job.source_url.split("/bot").nth(1).and_then(|s|s.split('/').next()){if token.len()>6{msg=msg.replace(token,"***");}}}msg}
fn trim_url_path(url:&str)->String{url::Url::parse(url).ok().and_then(|u|u.path().rsplit('/').next().map(str::to_string)).filter(|s|!s.is_empty()).unwrap_or_else(||"media.mp4".into())}
async fn fetch_source(state:&Arc<AppState>,job:&TransferJob)->Result<(String,Vec<(String,String)>),String>{
    let mut extra=Vec::new();let url=match job.kind.as_str(){
        "cloud115"=>{let sid=job.source_id.as_deref().ok_or("115 来源任务缺少 source_id")?;crate::automation::sources::resolve_115_source_pick(state,sid,&job.headers.get("_lumen_pick_code").and_then(Value::as_str).map(str::to_string).ok_or("115 pick_code 缺失")?).await?},
        "openlist"=>{let sid=job.headers.get("_lumen_storage_id").and_then(Value::as_str).ok_or("OpenList 来源任务缺少 storage_id")?;let path=job.headers.get("_lumen_remote_path").and_then(Value::as_str).ok_or("OpenList 来源任务缺少路径")?;let (u,h)=crate::cloud::resolve_remote(state,sid,"openlist",path).await?;extra=h;u},
        _=>job.source_url.clone(),
    };let u=url::Url::parse(&url).map_err(|_|"来源地址不是有效 URL".to_string())?;if !matches!(u.scheme(),"http"|"https")||u.host_str().is_none(){return Err("只支持从 http/https 获取授权资源".into());}Ok((url,extra))
}
async fn stage_download(state:&Arc<AppState>,job:&TransferJob,stage_dir:&Path)->Result<(PathBuf,u64),String>{
    tokio::fs::create_dir_all(stage_dir).await.map_err(|e|format!("无法创建暂存目录：{e}"))?;let dest=stage_dir.join(format!("{}.stage",job.id));let part=stage_dir.join(format!("{}.part",job.id));
    if let Ok(m)=tokio::fs::metadata(&dest).await{if m.is_file()&&m.len()>0{return Ok((dest,m.len()));}}
    let (url,extra_headers)=fetch_source(state,job).await?;let mut req=crate::automation::api_client(30).map_err(|e|e.to_string())?.get(&url);let mut names=Vec::new();if let Some(o)=job.headers.as_object(){for (k,v) in o{if k.starts_with("_lumen_"){continue;}if let Some(s)=v.as_str(){names.push((k.clone(),s.to_string()));}}}names.extend(extra_headers);
    for (k,v) in names{req=req.header(HeaderName::from_bytes(k.as_bytes()).map_err(|_|"来源请求头名称无效")?,HeaderValue::from_str(&v).map_err(|_|"来源请求头值无效")?);}
    let resp=req.send().await.map_err(|e|format!("获取来源失败：{e}"))?;let status=resp.status();if !status.is_success(){return Err(format!("来源返回 HTTP {}",status.as_u16()));}if let Some(ct)=resp.headers().get(reqwest::header::CONTENT_TYPE).and_then(|h|h.to_str().ok()){let low=ct.to_ascii_lowercase();if low.contains("text/html")||low.contains("application/json"){return Err(format!("来源返回的是 {ct} 页面而非媒体字节（可能需要登录、授权过期或链接已失效）"));}}
    let limit=state.config.max_download_bytes;if let Some(len)=resp.content_length(){if len>limit{return Err(format!("来源文件 {len} 字节超过单文件暂存上限 {limit} 字节"));}update_fields(state,&job.id,&[("bytes_total".into(),len.to_string())]);}
    let mut file=tokio::fs::File::create(&part).await.map_err(|e|format!("无法写暂存文件：{e}"))?;let mut stream=resp.bytes_stream();let started=Instant::now();let idle=Duration::from_secs(state.config.download_idle_secs);let total=Duration::from_secs(state.config.download_timeout_secs);let mut written=0u64;let mut reported=0u64;
    loop{let next=tokio::time::timeout(idle,stream.next()).await;let chunk=match next{Err(_)=>return Err("读取来源超时：在空闲等待窗口内没有收到字节".into()),Ok(None)=>break,Ok(Some(Err(e)))=>return Err(format!("读取来源中断：{e}")),Ok(Some(Ok(b)))=>b};if started.elapsed()>total{return Err("暂存下载超过任务总时限".into());}written+=chunk.len() as u64;if written>limit{return Err(format!("来源字节数超过暂存上限 {limit} 字节"));}file.write_all(&chunk).await.map_err(|e|format!("写暂存文件失败：{e}"))?;if written-reported>=512*1024{update_fields(state,&job.id,&[("bytes_done".into(),written.to_string())]);reported=written;}}
    file.flush().await.map_err(|e|format!("暂存文件写入未完成：{e}"))?;drop(file);if written==0{return Err("来源返回空文件".into());}tokio::fs::rename(&part,&dest).await.map_err(|e|format!("暂存文件提交失败：{e}"))?;Ok((dest,written))
}
async fn execute(state:&Arc<AppState>,job:TransferJob)->Result<(),String>{
    let stage_dir=state.config.data_dir.join("staging");let now=now_unix();update_fields(state,&job.id,&[("status".into(),"fetching".into()),("error".into(),String::new()),("updated_at".into(),now.to_string())]);
    let (stage,size)=stage_download(state,job_ref(&job),&stage_dir).await?;update_fields(state,&job.id,&[("status".into(),"uploading".into()),("staging_path".into(),stage.to_string_lossy().to_string()),("bytes_done".into(),size.to_string()),("bytes_total".into(),size.to_string()),("updated_at".into(),now_unix().to_string())]);
    let clean=sanitize_name(&job.file_name);let remote_name=format!("lumen-{}-{clean}",job.id.chars().take(8).collect::<String>());let target=job.target_path.as_deref().unwrap_or("");
    let uploaded=crate::cloud::upload(state,&job.storage_id,&remote_name,&stage,target).await?;if uploaded.remote_size!=size{return Err("上传完成但字节数核验不一致，未发布到媒体库".into());}
    let item_id=stable_id(&["link",&job.id,&job.id]);let source=Source{id:job.id.clone(),kind:uploaded.provider.clone(),name:"资源转存".into(),config:json!({}),enabled:true,target_library_id:Some(job.library_id.clone()),cursor:None,created_at:job.created_at,last_poll_at:None,last_error:None};
    let mut headers=json!({"_lumen_storage_id":job.storage_id});if uploaded.provider=="openlist"{headers["_lumen_remote_path"]=json!(uploaded.remote_path);}else{headers["_lumen_remote_locator"]=json!(uploaded.remote_id);}
    let d=Discovered{dedupe:job.id.clone(),title:job.title.clone(),url:String::new(),headers,file_name:Some(remote_name),size:Some(size as i64)};
    if !state.db.item_exists(&item_id).map_err(|e|e.to_string())?{let inserted=crate::links::ingest(state,&source,&d).map_err(|e|e.to_string())?;if !inserted{return Err("上传成功，但目标库不接受该文件类型或条目已被占用；未标记为可播放".into());}}
    // Ownership may only be registered after the corresponding media item exists. Reclaim is explicit opt-in.
    let mut remote_owned=false;if job.retention=="ephemeral"{remote_owned=crate::lifecycle::register_remote(state,&item_id,&job.storage_id,&uploaded.provider,&uploaded.remote_id,size).map_err(|e|e.to_string())?;}
    let finished=now_unix();update_fields(state,&job.id,&[("status".into(),"completed".into()),("remote_path".into(),uploaded.remote_path),("remote_id".into(),uploaded.remote_id),("remote_size".into(),size.to_string()),("item_id".into(),item_id.clone()),("remote_owned".into(),if remote_owned{"1".into()}else{"0".into()}),("finished_at".into(),finished.to_string()),("updated_at".into(),finished.to_string()),("error".into(),String::new())]);
    let _=tokio::fs::remove_file(&stage).await;crate::automation::subtitles::auto_queue_after_link(state,&item_id,&job.library_id);Ok(())
}
fn job_ref(j:&TransferJob)->&TransferJob{j}
pub async fn process_next(state:&Arc<AppState>)->AppResult<bool>{
    let job={let c=state.db.conn.lock().map_err(|_|db_err("lock poisoned"))?;let id:Option<String>=c.query_row("SELECT id FROM transfer_jobs WHERE status='queued' ORDER BY created_at ASC LIMIT 1",[],|r|r.get(0)).optional().map_err(db_err)?;let Some(id)=id else{return Ok(false)};let now=now_unix();let changed=c.execute("UPDATE transfer_jobs SET status='fetching',attempts=attempts+1,error=NULL,updated_at=?1 WHERE id=?2 AND status='queued'",params![now,id]).map_err(db_err)?;if changed==0{return Ok(false)};c.query_row(&format!("SELECT {COLS} FROM transfer_jobs WHERE id=?1"),params![id],row_job).map_err(db_err)?};
    if let Err(e)=execute(state,job.clone()).await{let msg=redact_failure(state,&job,&e);log::warn!("transfer {} failed: {}",job.id,msg);update_fields(state,&job.id,&[("status".into(),"failed".into()),("error".into(),msg),("updated_at".into(),now_unix().to_string())]);}Ok(true)
}
fn jobs_view(state:&AppState)->AppResult<Vec<Value>>{
    let jobs=list_jobs_raw(&state.db)?;let stores=crate::cloud::list_storages(&state.db)?;let mut out=Vec::new();for j in jobs{let s=stores.iter().find(|s|s.id==j.storage_id);let rstate=if j.status!="completed"{"none".to_string()}else if j.retention=="keep"{"retained".to_string()}else if j.remote_owned{let c=state.db.conn.lock().map_err(|_|db_err("lock poisoned"))?;c.query_row("SELECT state FROM lifecycle_owned WHERE kind='remote' AND item_id=?1 ORDER BY rowid DESC LIMIT 1",params![j.item_id],|r|r.get::<_,String>(0)).optional().map_err(db_err)?.unwrap_or_else(||"active".into())}else{"not-guaranteed".into()};out.push(json!({"Id":j.id,"SourceId":j.source_id,"StorageId":j.storage_id,"StorageKind":s.map(|s|s.kind.clone()).unwrap_or_default(),"StorageName":s.map(|s|s.name.clone()).unwrap_or_else(||"（连接已删除）".into()),"Kind":j.kind,"Title":j.title,"FileName":j.file_name,"TargetPath":j.target_path,"LibraryId":j.library_id,"Retention":j.retention,"Status":j.status,"BytesTotal":j.bytes_total,"BytesDone":j.bytes_done,"RemotePath":j.remote_path,"HasRemoteId":j.remote_id.is_some(),"ItemId":j.item_id,"RemoteOwned":j.remote_owned,"RemoteState":rstate,"Attempts":j.attempts,"Error":j.error,"CreatedAt":j.created_at,"UpdatedAt":j.updated_at,"FinishedAt":j.finished_at}));}Ok(out)
}
pub fn transfer_overview(state:&AppState)->AppResult<Value>{let jobs=jobs_view(state)?;let mut counts=serde_json::Map::new();for j in &jobs{let k=j.get("Status").and_then(Value::as_str).unwrap_or("unknown").to_string();let n=counts.entry(k).or_insert(json!(0)).as_i64().unwrap_or(0)+1;counts.insert(j.get("Status").and_then(Value::as_str).unwrap_or("unknown").to_string(),json!(n));}Ok(json!({"Jobs":jobs,"Counts":counts,"StagingDir":state.config.data_dir.join("staging").to_string_lossy()}))}
fn admin(ctx:&AuthCtx)->AppResult<()>{if ctx.is_admin(){Ok(())}else{Err(AppError::Forbidden("仅管理员可管理资源转存".into()))}}
fn parse_body(body:&Bytes)->AppResult<Value>{if body.is_empty(){return Ok(json!({}))}serde_json::from_slice(body).map_err(|_|AppError::BadRequest("请求体必须是 JSON".into()))}
pub async fn transfers_snapshot(State(state):State<Arc<AppState>>,Extension(ctx):Extension<AuthCtx>)->AppResult<Json<Value>>{admin(&ctx)?;Ok(Json(transfer_overview(&state)?))}
pub async fn create_transfer(State(state):State<Arc<AppState>>,Extension(ctx):Extension<AuthCtx>,body:Bytes)->AppResult<Json<Value>>{
    admin(&ctx)?;let v=parse_body(&body)?;let get=|k:&str|v.get(k).and_then(Value::as_str).unwrap_or("").trim();let raw_url=get("url");let parsed=url::Url::parse(raw_url).map_err(|_|AppError::BadRequest("请输入带 http/https 的资源地址".into()))?;if !matches!(parsed.scheme(),"http"|"https")||parsed.host_str().is_none(){return Err(AppError::BadRequest("只支持 http/https 资源地址".into()));}if !parsed.username().is_empty()||parsed.password().is_some(){return Err(AppError::BadRequest("资源地址不能内嵌用户名密码，请先取得一份合法授权下载链接".into()));}
    let file_name=if get("file_name").is_empty(){let n=trim_url_path(raw_url);percent_encoding::percent_decode_str(&n).decode_utf8_lossy().to_string()}else{get("file_name").to_string()};let title=if get("title").is_empty(){file_name.clone()}else{get("title").to_string()};let storage_id=get("storage_id");let lib=get("library_id");if storage_id.is_empty()||lib.is_empty(){return Err(AppError::BadRequest("请选择目标存储连接和媒体库".into()));}
    let retention=if get("retention").is_empty(){"keep"}else{get("retention")};let target=if get("target_path").is_empty(){None}else{Some(get("target_path"))};let size=v.get("size").and_then(Value::as_i64).unwrap_or(0);let headers=match v.get("headers"){None=>json!({}),Some(Value::Object(m))=>{let mut h=serde_json::Map::new();for(k,val)in m{if let Some(s)=val.as_str(){if !k.chars().any(|c|c.is_control())&&!s.chars().any(|c|c=='\r'||c=='\n'){h.insert(k.clone(),json!(s));}}}Value::Object(h)},_=>return Err(AppError::BadRequest("headers 必须是字符串对象".into()))};
    let dedupe=format!("manual:{}",random_hex(8));let clean_file=sanitize_name(&file_name);enqueue(&state,None,storage_id,"http",&dedupe,&title,raw_url,&headers,&clean_file,target,lib,retention,size)?;Ok(Json(json!({"Ok":true,"Job":jobs_view(&state)?.into_iter().next()})))
}
pub async fn retry_transfer(State(state):State<Arc<AppState>>,Extension(ctx):Extension<AuthCtx>,AxPath(id):AxPath<String>)->AppResult<Json<Value>>{admin(&ctx)?;let j=get_job(&state.db,&id)?.ok_or_else(||AppError::NotFound("转存任务不存在".into()))?;if j.status!="failed"{return Err(AppError::Conflict("仅失败任务可重试".into()));}let c=state.db.conn.lock().map_err(|_|db_err("lock poisoned"))?;c.execute("UPDATE transfer_jobs SET status='queued',error=NULL,updated_at=?1 WHERE id=?2 AND status='failed'",params![now_unix(),id]).map_err(db_err)?;Ok(Json(json!({"Ok":true})))}
pub async fn delete_transfer(State(state):State<Arc<AppState>>,Extension(ctx):Extension<AuthCtx>,AxPath(id):AxPath<String>)->AppResult<Json<Value>>{admin(&ctx)?;let j=get_job(&state.db,&id)?.ok_or_else(||AppError::NotFound("转存任务不存在".into()))?;if !matches!(j.status.as_str(),"completed"|"failed"){return Err(AppError::Conflict("任务尚未结束，不能删除记录".into()));}if let Some(p)=j.staging_path.as_deref(){let p=Path::new(p);let base=state.config.data_dir.join("staging");if p.starts_with(&base)&&p.extension().and_then(|s|s.to_str())==Some("stage"){let _=tokio::fs::remove_file(p).await;}}let c=state.db.conn.lock().map_err(|_|db_err("lock poisoned"))?;c.execute("DELETE FROM transfer_jobs WHERE id=?1",params![id]).map_err(db_err)?;Ok(Json(json!({"Ok":true,"Note":"仅移除任务历史和暂存文件；已上传到云端的对象仍需回收策略或手动清理"}))) }
pub async fn reclaim_transfer(State(state):State<Arc<AppState>>,Extension(ctx):Extension<AuthCtx>,AxPath(id):AxPath<String>)->AppResult<Json<Value>>{admin(&ctx)?;let j=get_job(&state.db,&id)?.ok_or_else(||AppError::NotFound("转存任务不存在".into()))?;if j.status!="completed"||!j.remote_owned{return Err(AppError::Conflict("只有在看完回收策略生效后登记的本任务临时远端副本才可一键回收".into()));}let item=j.item_id.as_deref().ok_or_else(||AppError::Conflict("任务没有关联媒体条目".into()))?;let saved=crate::lifecycle::reclaim_remote_now(&state,item).await.map_err(AppError::BadRequest)?;Ok(Json(json!({"Ok":true,"BytesSaved":saved}))) }
