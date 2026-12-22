use crate::config::Config;
use crate::db::Db;
use crate::error::AppResult;
use crate::timeutil::now_unix;
use crate::transcode::TranscodeManager;
use crate::util::random_hex;
use std::sync::Arc;
use tokio::sync::Mutex;

/// Shared, cheaply cloneable application state.
pub struct AppState {
    pub db: Arc<Db>,
    pub config: Arc<Config>,
    pub transcodes: Arc<TranscodeManager>,
    pub scan_lock: Mutex<()>,
    pub server_id: String,
    pub started_at: i64,
}

impl AppState {
    pub fn new(db: Db, config: Config) -> AppResult<Arc<Self>> {
        let db = Arc::new(db);
        let server_id = match db.get_setting("server_id")? {
            Some(v) if !v.is_empty() => v,
            _ => {
                let id = random_hex(16);
                db.set_setting("server_id", &id)?;
                id
            }
        };
        let transcodes = Arc::new(TranscodeManager::new(&config));
        Ok(Arc::new(Self {
            db,
            config: Arc::new(config),
            transcodes,
            scan_lock: Mutex::new(()),
            server_id,
            started_at: now_unix(),
        }))
    }
}