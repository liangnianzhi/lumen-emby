use crate::config::Config;
use crate::db::Db;
use crate::error::AppResult;
use crate::models::User;
use crate::timeutil::now_unix;
use crate::util::random_hex;
use std::sync::Arc;
use tokio::sync::Mutex;

/// Shared, cheaply cloneable application state. Open by default on the local network.
pub struct AppState {
    pub db: Arc<Db>,
    pub config: Arc<Config>,
    pub scan_lock: Mutex<()>,
    pub server_id: String,
    pub started_at: i64,
    pub local_user: User,
    pub lifecycle: crate::lifecycle::Lifecycle,
}

impl AppState {
    pub fn new(db: Db, config: Config) -> AppResult<Arc<Self>> {
        db.init_automation_schema()?;
        db.init_link_schema()?;
        crate::catalog::init_schema(&db)?;
        crate::cloud::init_schema(&db)?;
        crate::transfer::init_schema(&db)?;
        crate::lifecycle::init_schema(&db)?;
        let lifecycle = crate::lifecycle::Lifecycle::new(&db)?;
        let db = Arc::new(db);
        let server_id = match db.get_setting("server_id")? {
            Some(v) if !v.is_empty() => v,
            _ => { let id = random_hex(16); db.set_setting("server_id", &id)?; id }
        };
        let local_user = db.ensure_local_user(&config.local_user_name)?;
        Ok(Arc::new(Self { db, config: Arc::new(config), scan_lock: Mutex::new(()), server_id, started_at: now_unix(), local_user, lifecycle }))
    }
}