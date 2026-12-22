use crate::error::{AppError, AppResult};
use crate::models::*;
use crate::timeutil::now_unix;
use crate::util::{escape_like, hash_password, random_hex};
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Mutex;
use subtle::ConstantTimeEq;

pub struct Db {
    pub(crate) conn: Mutex<Connection>,
}

fn poison() -> AppError {
    AppError::Internal("database mutex poisoned".to_string())
}

fn row_to_user(row: &Row<'_>) -> rusqlite::Result<User> {
    Ok(User {
        id: row.get(0)?,
        name: row.get(1)?,
        password_hash: row.get(2)?,
        is_admin: row.get::<_, i64>(3)? != 0,
        enabled: row.get::<_, i64>(4)? != 0,
        created_at: row.get(5)?,
        last_login_at: row.get(6)?,
    })
}

const USER_COLS: &str = "id, name, password_hash, is_admin, enabled, created_at, last_login_at";

fn encode_password(password: &str) -> String {
    let salt = crate::util::random_bytes(16);
    let hash = hash_password(password, &salt);
    let mut out = String::from("pbkdf2-sha256$600000$");
    out.push_str(&hex::encode(salt));
    out.push('$');
    out.push_str(&hex::encode(hash));
    out
}

pub fn verify_password(stored: &str, password: &str) -> bool {
    let parts: Vec<&str> = stored.split('$').collect();
    if parts.len() != 4 || parts[0] != "pbkdf2-sha256" {
        return false;
    }
    let Ok(iterations) = parts[1].parse::<u32>() else { return false; };
    let (Ok(salt), Ok(expected)) = (hex::decode(parts[2]), hex::decode(parts[3])) else { return false; };
    if iterations == 0 || iterations > 5_000_000 || expected.is_empty() {
        return false;
    }
    let mut actual = vec![0u8; expected.len()];
    pbkdf2::pbkdf2_hmac::<sha2::Sha256>(password.as_bytes(), &salt, iterations, &mut actual);
    actual.ct_eq(&expected).into()
}

impl Db {
    pub fn open(path: &Path) -> AppResult<Self> {
        let conn = Connection::open(path)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA temp_store = MEMORY;",
        )?;
        let db = Self { conn: Mutex::new(conn) };
        db.migrate()?;
        Ok(db)
    }

    fn migrate(&self) -> AppResult<()> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS users (
                id TEXT PRIMARY KEY, name TEXT NOT NULL UNIQUE COLLATE NOCASE, password_hash TEXT NOT NULL,
                is_admin INTEGER NOT NULL DEFAULT 0, enabled INTEGER NOT NULL DEFAULT 1,
                created_at INTEGER NOT NULL, last_login_at INTEGER
             );
             CREATE TABLE IF NOT EXISTS tokens (
                token_hash TEXT PRIMARY KEY, user_id TEXT NOT NULL, session_id TEXT NOT NULL,
                device_id TEXT NOT NULL DEFAULT '', client TEXT NOT NULL DEFAULT '', device_name TEXT NOT NULL DEFAULT '',
                version TEXT NOT NULL DEFAULT '', remote_address TEXT, created_at INTEGER NOT NULL,
                expires_at INTEGER NOT NULL, last_seen_at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_tokens_user ON tokens(user_id);
             CREATE INDEX IF NOT EXISTS idx_tokens_session ON tokens(session_id);
             CREATE TABLE IF NOT EXISTS libraries (
                id TEXT PRIMARY KEY, name TEXT NOT NULL, collection_type TEXT NOT NULL,
                created_at INTEGER NOT NULL, last_scan_at INTEGER, paths TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS items (
                id TEXT PRIMARY KEY, library_id TEXT NOT NULL, parent_id TEXT, item_type TEXT NOT NULL,
                name TEXT NOT NULL, sort_name TEXT NOT NULL, production_year INTEGER, series_id TEXT,
                season_id TEXT, album_id TEXT, index_number INTEGER, is_folder INTEGER NOT NULL DEFAULT 0,
                path TEXT, date_created INTEGER NOT NULL, date_modified INTEGER NOT NULL, payload TEXT NOT NULL,
                origin TEXT NOT NULL DEFAULT 'scan'
             );
             CREATE INDEX IF NOT EXISTS idx_items_library ON items(library_id);
             CREATE INDEX IF NOT EXISTS idx_items_parent ON items(parent_id);
             CREATE INDEX IF NOT EXISTS idx_items_type ON items(item_type);
             CREATE INDEX IF NOT EXISTS idx_items_series ON items(series_id);
             CREATE INDEX IF NOT EXISTS idx_items_season ON items(season_id);
             CREATE INDEX IF NOT EXISTS idx_items_album ON items(album_id);
             CREATE INDEX IF NOT EXISTS idx_items_name ON items(name COLLATE NOCASE);
             CREATE INDEX IF NOT EXISTS idx_items_sort ON items(sort_name);
             CREATE INDEX IF NOT EXISTS idx_items_year ON items(production_year);
             CREATE TABLE IF NOT EXISTS user_item_data (
                user_id TEXT NOT NULL, item_id TEXT NOT NULL, is_favorite INTEGER NOT NULL DEFAULT 0,
                play_count INTEGER NOT NULL DEFAULT 0, playback_position_ticks INTEGER NOT NULL DEFAULT 0,
                last_played_at INTEGER, played INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (user_id, item_id)
             );
             CREATE INDEX IF NOT EXISTS idx_user_data_item ON user_item_data(item_id);
             CREATE TABLE IF NOT EXISTS sessions (
                id TEXT PRIMARY KEY, user_id TEXT NOT NULL, device_id TEXT NOT NULL DEFAULT '',
                client TEXT NOT NULL DEFAULT '', device_name TEXT NOT NULL DEFAULT '', version TEXT NOT NULL DEFAULT '',
                remote_address TEXT, created_at INTEGER NOT NULL, last_activity_at INTEGER NOT NULL,
                now_playing_item_id TEXT, payload TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_sessions_user ON sessions(user_id);
             CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             PRAGMA user_version = 1;",
        )?;
        // Non-destructive v0.3 upgrade for existing indexes: scanner rows are "scan", linked rows "link".
        let has_origin: i64 = conn.query_row("SELECT COUNT(*) FROM pragma_table_info('items') WHERE name = 'origin'", [], |r| r.get(0))?;
        if has_origin == 0 { conn.execute("ALTER TABLE items ADD COLUMN origin TEXT NOT NULL DEFAULT 'scan'", [])?; }
        // Self-heal indexes left behind by an interrupted scan or an older build whose
        // library deletion could race a background scan. Media files are never touched.
        conn.execute("DELETE FROM user_item_data WHERE item_id NOT IN (SELECT id FROM items)", [])?;
        conn.execute("DELETE FROM items WHERE library_id NOT IN (SELECT id FROM libraries)", [])?;
        Ok(())
    }

    // ---------- settings ----------
    pub fn get_setting(&self, key: &str) -> AppResult<Option<String>> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        Ok(conn.query_row("SELECT value FROM settings WHERE key = ?1", params![key], |r| r.get(0)).optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> AppResult<()> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        conn.execute(
            "INSERT INTO settings(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    // ---------- users ----------
    pub fn find_user_by_name(&self, name: &str) -> AppResult<Option<User>> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        let sql = format!("SELECT {USER_COLS} FROM users WHERE name = ?1 COLLATE NOCASE");
        Ok(conn.query_row(&sql, params![name], row_to_user).optional()?)
    }

    pub fn find_user_by_id(&self, id: &str) -> AppResult<Option<User>> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        let sql = format!("SELECT {USER_COLS} FROM users WHERE id = ?1");
        Ok(conn.query_row(&sql, params![id], row_to_user).optional()?)
    }

    pub fn list_users(&self) -> AppResult<Vec<User>> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        let sql = format!("SELECT {USER_COLS} FROM users ORDER BY name COLLATE NOCASE");
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], row_to_user)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn create_user(&self, name: &str, password: &str, is_admin: bool, enabled: bool) -> AppResult<User> {
        let id = random_hex(16);
        let hash = encode_password(password);
        let now = now_unix();
        let conn = self.conn.lock().map_err(|_| poison())?;
        conn.execute(
            "INSERT INTO users(id, name, password_hash, is_admin, enabled, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![id, name, hash, is_admin as i64, enabled as i64, now],
        )?;
        Ok(User { id, name: name.to_string(), password_hash: hash, is_admin, enabled, created_at: now, last_login_at: None })
    }

    /// Creates the first administrator when the database is empty. Returns (user, generated_password).
    /// If an explicit password is absent a random one is generated and must be shown once by the caller.
    pub fn ensure_admin(&self, username: &str, password: Option<&str>) -> AppResult<(User, Option<String>)> {
        {
            let conn = self.conn.lock().map_err(|_| poison())?;
            let sql = format!("SELECT {USER_COLS} FROM users WHERE is_admin = 1 ORDER BY created_at LIMIT 1");
            if let Some(admin) = conn.query_row(&sql, [], row_to_user).optional()? {
                return Ok((admin, None));
            }
        }
        if let Some(existing) = self.find_user_by_name(username)? {
            if let Some(pw) = password {
                self.update_user_password(&existing.id, pw)?;
            }
            self.set_user_admin(&existing.id, true)?;
            self.set_user_enabled(&existing.id, true)?;
            let user = self.find_user_by_id(&existing.id)?.ok_or_else(|| AppError::Internal("promoted admin missing".into()))?;
            return Ok((user, None));
        }
        let generated = if password.is_none() { Some(random_hex(10)) } else { None };
        let effective = password.map(str::to_string).or_else(|| generated.clone()).unwrap_or_default();
        let user = self.create_user(username, &effective, true, true)?;
        Ok((user, generated))
    }

    pub fn update_user_password(&self, id: &str, password: &str) -> AppResult<bool> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        let changed = conn.execute("UPDATE users SET password_hash = ?1 WHERE id = ?2", params![encode_password(password), id])?;
        Ok(changed > 0)
    }

    pub fn set_user_admin(&self, id: &str, is_admin: bool) -> AppResult<bool> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        Ok(conn.execute("UPDATE users SET is_admin = ?1 WHERE id = ?2", params![is_admin as i64, id])? > 0)
    }

    pub fn set_user_enabled(&self, id: &str, enabled: bool) -> AppResult<bool> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        let changed = conn.execute("UPDATE users SET enabled = ?1 WHERE id = ?2", params![enabled as i64, id])?;
        if !enabled && changed > 0 {
            conn.execute("DELETE FROM tokens WHERE user_id = ?1", params![id])?;
            conn.execute("DELETE FROM sessions WHERE user_id = ?1", params![id])?;
        }
        Ok(changed > 0)
    }

    pub fn delete_user(&self, id: &str) -> AppResult<bool> {
        let mut conn = self.conn.lock().map_err(|_| poison())?;
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM tokens WHERE user_id = ?1", params![id])?;
        tx.execute("DELETE FROM sessions WHERE user_id = ?1", params![id])?;
        tx.execute("DELETE FROM user_item_data WHERE user_id = ?1", params![id])?;
        let changed = tx.execute("DELETE FROM users WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(changed > 0)
    }

    pub fn count_admins(&self) -> AppResult<i64> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        Ok(conn.query_row("SELECT COUNT(*) FROM users WHERE is_admin = 1 AND enabled = 1", [], |r| r.get(0))?)
    }

    pub fn touch_login(&self, id: &str) -> AppResult<()> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        conn.execute("UPDATE users SET last_login_at = ?1 WHERE id = ?2", params![now_unix(), id])?;
        Ok(())
    }

    // ---------- tokens ----------
    pub fn create_token(&self, s: &AuthSession) -> AppResult<()> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        conn.execute(
            "INSERT INTO tokens(token_hash, user_id, session_id, device_id, client, device_name, version, remote_address, created_at, expires_at, last_seen_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![s.token_hash, s.user_id, s.session_id, s.device_id, s.client, s.device_name, s.version, s.remote_address, s.created_at, s.expires_at, s.last_seen_at],
        )?;
        Ok(())
    }

    pub fn get_token(&self, token_hash: &str) -> AppResult<Option<AuthSession>> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        let row = conn
            .query_row(
                "SELECT t.token_hash, t.user_id, u.name, u.is_admin, t.session_id, t.device_id, t.client, t.device_name, t.version, t.remote_address, t.created_at, t.expires_at, t.last_seen_at
                 FROM tokens t JOIN users u ON u.id = t.user_id WHERE t.token_hash = ?1 AND u.enabled = 1",
                params![token_hash],
                |r| {
                    Ok(AuthSession {
                        token_hash: r.get(0)?,
                        token: String::new(),
                        user_id: r.get(1)?,
                        user_name: r.get(2)?,
                        is_admin: r.get::<_, i64>(3)? != 0,
                        session_id: r.get(4)?,
                        device_id: r.get(5)?,
                        client: r.get(6)?,
                        device_name: r.get(7)?,
                        version: r.get(8)?,
                        remote_address: r.get(9)?,
                        created_at: r.get(10)?,
                        expires_at: r.get(11)?,
                        last_seen_at: r.get(12)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn touch_token(&self, token_hash: &str, now: i64) -> AppResult<()> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        conn.execute("UPDATE tokens SET last_seen_at = ?1 WHERE token_hash = ?2", params![now, token_hash])?;
        Ok(())
    }

    pub fn delete_token(&self, token_hash: &str) -> AppResult<()> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        conn.execute("DELETE FROM tokens WHERE token_hash = ?1", params![token_hash])?;
        Ok(())
    }

    pub fn delete_tokens_for_session(&self, session_id: &str) -> AppResult<()> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        conn.execute("DELETE FROM tokens WHERE session_id = ?1", params![session_id])?;
        Ok(())
    }

    pub fn prune_tokens(&self, now: i64) -> AppResult<usize> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        Ok(conn.execute("DELETE FROM tokens WHERE expires_at <= ?1", params![now])?)
    }

    // ---------- libraries ----------
    fn row_to_library(row: &Row<'_>) -> rusqlite::Result<Library> {
        let paths: String = row.get(5)?;
        Ok(Library {
            id: row.get(0)?,
            name: row.get(1)?,
            collection_type: row.get(2)?,
            created_at: row.get(3)?,
            last_scan_at: row.get(4)?,
            paths: serde_json::from_str(&paths).unwrap_or_default(),
        })
    }

    pub fn list_libraries(&self) -> AppResult<Vec<Library>> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        let mut stmt = conn.prepare("SELECT id, name, collection_type, created_at, last_scan_at, paths FROM libraries ORDER BY name COLLATE NOCASE")?;
        let rows = stmt.query_map([], Self::row_to_library)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn get_library(&self, id: &str) -> AppResult<Option<Library>> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        Ok(conn.query_row("SELECT id, name, collection_type, created_at, last_scan_at, paths FROM libraries WHERE id = ?1", params![id], Self::row_to_library).optional()?)
    }

    pub fn add_library(&self, name: &str, collection_type: &str, paths: &[String]) -> AppResult<Library> {
        let lib = Library {
            id: random_hex(16),
            name: name.to_string(),
            collection_type: collection_type.to_string(),
            created_at: now_unix(),
            last_scan_at: None,
            paths: paths.to_vec(),
        };
        let conn = self.conn.lock().map_err(|_| poison())?;
        conn.execute(
            "INSERT INTO libraries(id, name, collection_type, created_at, paths) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![lib.id, lib.name, lib.collection_type, lib.created_at, serde_json::to_string(&lib.paths)?],
        )?;
        Ok(lib)
    }

    pub fn update_library(&self, id: &str, name: &str, paths: &[String]) -> AppResult<bool> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        Ok(conn.execute("UPDATE libraries SET name = ?1, paths = ?2 WHERE id = ?3", params![name, serde_json::to_string(paths)?, id])? > 0)
    }

    pub fn delete_library(&self, id: &str) -> AppResult<bool> {
        let mut conn = self.conn.lock().map_err(|_| poison())?;
        let tx = conn.transaction()?;
        // Remove link references before items so credentials/targets do not outlive a deleted library.
        tx.execute("DELETE FROM link_targets WHERE id IN (SELECT json_extract(payload,'$.media.link_id') FROM items WHERE library_id = ?1 AND origin='link')", params![id]).ok();
        tx.execute("DELETE FROM user_item_data WHERE item_id IN (SELECT id FROM items WHERE library_id = ?1)", params![id])?;
        tx.execute("DELETE FROM items WHERE library_id = ?1", params![id])?;
        let changed = tx.execute("DELETE FROM libraries WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(changed > 0)
    }

    // ---------- items ----------
    fn item_from_payload(payload: &str) -> AppResult<StoredItem> {
        Ok(serde_json::from_str(payload)?)
    }

    pub fn get_item(&self, id: &str) -> AppResult<Option<StoredItem>> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        let payload: Option<String> = conn.query_row("SELECT payload FROM items WHERE id = ?1", params![id], |r| r.get(0)).optional()?;
        payload.map(|p| Self::item_from_payload(&p)).transpose()
    }

    pub fn item_exists(&self, id: &str) -> AppResult<bool> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM items WHERE id = ?1", params![id], |r| r.get(0))?;
        Ok(n > 0)
    }

    fn upsert_item_tx(tx: &rusqlite::Transaction<'_>, item: &StoredItem) -> AppResult<()> {
        let payload = serde_json::to_string(item)?;
        let origin = if item.origin.is_empty() { "scan" } else { item.origin.as_str() };
        tx.execute(
            "INSERT INTO items(id, library_id, parent_id, item_type, name, sort_name, production_year, series_id, season_id, album_id, index_number, is_folder, path, date_created, date_modified, payload, origin)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)
             ON CONFLICT(id) DO UPDATE SET library_id=excluded.library_id, parent_id=excluded.parent_id, item_type=excluded.item_type,
                name=excluded.name, sort_name=excluded.sort_name, production_year=excluded.production_year, series_id=excluded.series_id,
                season_id=excluded.season_id, album_id=excluded.album_id, index_number=excluded.index_number, is_folder=excluded.is_folder,
                path=excluded.path, date_created=excluded.date_created, date_modified=excluded.date_modified, payload=excluded.payload,
                origin=excluded.origin",
            params![
                item.id, item.library_id, item.parent_id, item.item_type, item.name, item.sort_name, item.production_year,
                item.series_id, item.season_id, item.album_id, item.index_number, item.is_folder as i64, item.path,
                item.date_created, item.date_modified, payload, origin
            ],
        )?;
        Ok(())
    }

    /// Every persisted record of one library, used by the scanner for incremental probing.
    pub fn list_items_by_library(&self, library_id: &str) -> AppResult<Vec<StoredItem>> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        let mut st = conn.prepare("SELECT payload FROM items WHERE library_id = ?1")?;
        let rows = st.query_map(params![library_id], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        rows.into_iter().map(|p| Self::item_from_payload(&p)).collect()
    }

    pub fn upsert_item(&self, item: &StoredItem) -> AppResult<()> {
        let mut conn = self.conn.lock().map_err(|_| poison())?;
        let tx = conn.transaction()?;
        Self::upsert_item_tx(&tx, item)?;
        tx.commit()?;
        Ok(())
    }

    /// Atomically replaces the scanned item set for a library. Items not seen in this scan are removed
    /// together with their user data. This is what keeps rescans idempotent and avoids stale ghosts.
    pub fn replace_library_items(&self, library_id: &str, items: &[StoredItem], scan_time: i64) -> AppResult<usize> {
        let mut conn = self.conn.lock().map_err(|_| poison())?;
        let tx = conn.transaction()?;
        // A scan may have collected its snapshot just before the library was deleted.
        // Refuse to publish items for a library that no longer exists.
        let still_exists: i64 = tx.query_row("SELECT EXISTS(SELECT 1 FROM libraries WHERE id = ?1)", params![library_id], |r| r.get(0))?;
        if still_exists == 0 { return Ok(0); }
        tx.execute("CREATE TEMP TABLE IF NOT EXISTS scan_seen (id TEXT PRIMARY KEY)", [])?;
        tx.execute("DELETE FROM scan_seen", [])?;
        for item in items {
            // Unchanged records are not rewritten: an idle rescan leaves both the JSON payload and WAL quiet.
            let same: Option<(String, String)> = tx.query_row("SELECT payload, origin FROM items WHERE id = ?1", params![item.id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
            let desired = serde_json::to_string(item)?;
            let origin = if item.origin.is_empty() { "scan" } else { item.origin.as_str() };
            if !matches!(&same, Some((old, old_origin)) if old == &desired && old_origin == origin) {
                Self::upsert_item_tx(&tx, item)?;
            }
            tx.execute("INSERT OR IGNORE INTO scan_seen(id) VALUES (?1)", params![item.id])?;
        }
        // Only scanner-owned rows participate in reconciliation. Linked items in a local library survive background scans.
        tx.execute(
            "DELETE FROM user_item_data WHERE item_id IN (SELECT id FROM items WHERE library_id = ?1 AND origin = 'scan' AND id NOT IN (SELECT id FROM scan_seen))",
            params![library_id],
        )?;
        let removed = tx.execute("DELETE FROM items WHERE library_id = ?1 AND origin = 'scan' AND id NOT IN (SELECT id FROM scan_seen)", params![library_id])?;
        tx.execute("DELETE FROM scan_seen", [])?;
        tx.execute("UPDATE libraries SET last_scan_at = ?1 WHERE id = ?2", params![scan_time, library_id])?;
        tx.commit()?;
        Ok(removed)
    }

    pub fn delete_item(&self, id: &str) -> AppResult<bool> {
        let mut conn = self.conn.lock().map_err(|_| poison())?;
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM user_item_data WHERE item_id = ?1", params![id])?;
        let changed = tx.execute("DELETE FROM items WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(changed > 0)
    }

    pub fn get_items_by_ids(&self, ids: &[String]) -> AppResult<HashMap<String, StoredItem>> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        let mut out = HashMap::new();
        for chunk in ids.chunks(400) {
            if chunk.is_empty() {
                continue;
            }
            let placeholders = vec!["?"; chunk.len()].join(",");
            let sql = format!("SELECT payload FROM items WHERE id IN ({placeholders})");
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(params_from_iter(chunk.iter()), |r| r.get::<_, String>(0))?;
            for payload in rows {
                let item = Self::item_from_payload(&payload?)?;
                out.insert(item.id.clone(), item);
            }
        }
        Ok(out)
    }

    /// SQL-backed item browser used by /Items, /Movies, /Shows, /Artists, search and the admin UI.
    pub fn query_items(&self, q: &ItemQuery) -> AppResult<(Vec<StoredItem>, usize)> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        let mut where_parts: Vec<String> = Vec::new();
        let mut values: Vec<rusqlite::types::Value> = Vec::new();
        use rusqlite::types::Value;

        if let Some(parent) = &q.parent_id {
            if let Some(lib) = conn.query_row("SELECT id FROM libraries WHERE id = ?1", params![parent], |r| r.get::<_, String>(0)).optional()? {
                where_parts.push("i.library_id = ?".into());
                values.push(Value::Text(lib));
            } else {
                let parent_item: Option<StoredItem> = conn
                    .query_row("SELECT payload FROM items WHERE id = ?1", params![parent], |r| r.get::<_, String>(0))
                    .optional()?
                    .map(|p| Self::item_from_payload(&p))
                    .transpose()?;
                let Some(parent_item) = parent_item else {
                    return Ok((Vec::new(), 0));
                };
                if q.recursive {
                    match parent_item.item_type.as_str() {
                        "Series" => {
                            where_parts.push("(i.series_id = ? OR i.parent_id = ? OR i.id = ?)".into());
                            values.push(Value::Text(parent_item.id.clone()));
                            values.push(Value::Text(parent_item.id.clone()));
                            values.push(Value::Text(parent_item.id));
                        }
                        _ => {
                            where_parts.push("i.parent_id = ?".into());
                            values.push(Value::Text(parent_item.id));
                        }
                    }
                } else {
                    where_parts.push("i.parent_id = ?".into());
                    values.push(Value::Text(parent_item.id));
                }
            }
        }
        if let Some(lib) = &q.library_id {
            where_parts.push("i.library_id = ?".into());
            values.push(Value::Text(lib.clone()));
        }
        if !q.include_types.is_empty() {
            where_parts.push(format!("i.item_type IN ({})", vec!["?"; q.include_types.len()].join(",")));
            for t in &q.include_types {
                values.push(Value::Text(t.clone()));
            }
        }
        if !q.exclude_types.is_empty() {
            where_parts.push(format!("i.item_type NOT IN ({})", vec!["?"; q.exclude_types.len()].join(",")));
            for t in &q.exclude_types {
                values.push(Value::Text(t.clone()));
            }
        }
        if !q.include_item_ids.is_empty() {
            where_parts.push(format!("i.id IN ({})", vec!["?"; q.include_item_ids.len()].join(",")));
            for id in &q.include_item_ids {
                values.push(Value::Text(id.clone()));
            }
        }
        if !q.exclude_item_ids.is_empty() {
            where_parts.push(format!("i.id NOT IN ({})", vec!["?"; q.exclude_item_ids.len()].join(",")));
            for id in &q.exclude_item_ids {
                values.push(Value::Text(id.clone()));
            }
        }
        if let Some(term) = q.search_term.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
            let pattern = format!("%{}%", escape_like(&term.to_lowercase()));
            where_parts.push("(LOWER(i.name) LIKE ? ESCAPE '\\' OR LOWER(i.sort_name) LIKE ? ESCAPE '\\' OR LOWER(COALESCE(json_extract(i.payload, '$.original_title'), '')) LIKE ? ESCAPE '\\')".into());
            values.push(Value::Text(pattern.clone()));
            values.push(Value::Text(pattern.clone()));
            values.push(Value::Text(pattern));
        }
        for g in &q.genres {
            where_parts.push("EXISTS (SELECT 1 FROM json_each(i.payload, '$.genres') WHERE LOWER(value) = LOWER(?))".into());
            values.push(Value::Text(g.clone()));
        }
        if let Some(person) = &q.person {
            where_parts.push("EXISTS (SELECT 1 FROM json_each(i.payload, '$.people') WHERE LOWER(COALESCE(json_extract(value, '$.name'), '')) = LOWER(?))".into());
            values.push(Value::Text(person.clone()));
        }
        if let Some(studio) = &q.studio {
            where_parts.push("EXISTS (SELECT 1 FROM json_each(i.payload, '$.studios') WHERE LOWER(value) = LOWER(?))".into());
            values.push(Value::Text(studio.clone()));
        }
        if !q.years.is_empty() {
            where_parts.push(format!("i.production_year IN ({})", vec!["?"; q.years.len()].join(",")));
            for y in &q.years {
                values.push(Value::Integer(*y));
            }
        }
        if let Some(y) = q.min_year {
            where_parts.push("i.production_year >= ?".into());
            values.push(Value::Integer(y));
        }
        if let Some(y) = q.max_year {
            where_parts.push("i.production_year <= ?".into());
            values.push(Value::Integer(y));
        }
        if let Some(r) = q.min_rating {
            where_parts.push("CAST(json_extract(i.payload, '$.community_rating') AS REAL) >= ?".into());
            values.push(Value::Real(r));
        }
        if let Some(uid) = &q.user_id {
            for f in &q.filters {
                match f.to_ascii_lowercase().as_str() {
                    "isfavorite" => {
                        where_parts.push("EXISTS (SELECT 1 FROM user_item_data d WHERE d.item_id = i.id AND d.user_id = ? AND d.is_favorite = 1)".into());
                        values.push(Value::Text(uid.clone()));
                    }
                    "isplayed" => {
                        where_parts.push("EXISTS (SELECT 1 FROM user_item_data d WHERE d.item_id = i.id AND d.user_id = ? AND d.played = 1)".into());
                        values.push(Value::Text(uid.clone()));
                    }
                    "isunplayed" => {
                        where_parts.push("NOT EXISTS (SELECT 1 FROM user_item_data d WHERE d.item_id = i.id AND d.user_id = ? AND d.played = 1)".into());
                        values.push(Value::Text(uid.clone()));
                    }
                    "isresumable" => {
                        where_parts.push("EXISTS (SELECT 1 FROM user_item_data d WHERE d.item_id = i.id AND d.user_id = ? AND d.playback_position_ticks > 0 AND d.played = 0)".into());
                        values.push(Value::Text(uid.clone()));
                    }
                    _ => {}
                }
            }
            if let Some(fav) = q.is_favorite {
                where_parts.push(format!("{}EXISTS (SELECT 1 FROM user_item_data d WHERE d.item_id = i.id AND d.user_id = ? AND d.is_favorite = 1)", if fav { "" } else { "NOT " }));
                values.push(Value::Text(uid.clone()));
            }
            if let Some(played) = q.is_played {
                where_parts.push(format!("{}EXISTS (SELECT 1 FROM user_item_data d WHERE d.item_id = i.id AND d.user_id = ? AND d.played = 1)", if played { "" } else { "NOT " }));
                values.push(Value::Text(uid.clone()));
            }
        }
        let where_sql = if where_parts.is_empty() { String::new() } else { format!(" WHERE {}", where_parts.join(" AND ")) };
        let total: i64 = conn.query_row(&format!("SELECT COUNT(*) FROM items i{where_sql}"), params_from_iter(values.iter()), |r| r.get(0))?;

        let mut order_parts: Vec<String> = Vec::new();
        for sort in &q.sort_by {
            let expr = match sort.as_str() {
                "SortName" => "i.sort_name",
                "ProductionYear" => "i.production_year",
                "CommunityRating" => "CAST(json_extract(i.payload, '$.community_rating') AS REAL)",
                "CriticRating" => "CAST(json_extract(i.payload, '$.critic_rating') AS REAL)",
                "OfficialRating" => "json_extract(i.payload, '$.official_rating')",
                "DateCreated" => "i.date_created",
                "DateModified" => "i.date_modified",
                "DatePlayed" => "COALESCE((SELECT d.last_played_at FROM user_item_data d WHERE d.item_id = i.id AND d.user_id = ?), 0)",
                "Runtime" => "COALESCE(CAST(json_extract(i.payload, '$.runtime_ticks') AS INTEGER), 0)",
                "IndexNumber" => "COALESCE(i.index_number, 0)",
                "PremiereDate" => "COALESCE(json_extract(i.payload, '$.premiere_date'), '')",
                "Random" => "RANDOM()",
                "PlayCount" => "COALESCE((SELECT d.play_count FROM user_item_data d WHERE d.item_id = i.id AND d.user_id = ?), 0)",
                "Album" => "COALESCE(i.album_id, '')",
                "Artist" => "COALESCE(json_extract(i.payload, '$.series_name'), '')",
                _ => "i.sort_name",
            };
            let dir = if q.sort_descending { "DESC" } else { "ASC" };
            // The expression appears twice below: once for NULL ordering and once for the
            // actual sort direction. Each textual occurrence needs its own bound parameter.
            if expr.contains("d.user_id = ?") {
                let uid = Value::Text(q.user_id.clone().unwrap_or_default());
                values.push(uid.clone());
                values.push(uid);
            }
            if expr == "RANDOM()" {
                order_parts.push("RANDOM()".to_string());
            } else {
                order_parts.push(format!("({expr} IS NULL), {expr} {dir}"));
            }
        }
        if order_parts.is_empty() {
            order_parts.push("i.sort_name ASC".to_string());
        }
        order_parts.push("i.id ASC".to_string());
        let limit = if q.limit == 0 { 2000 } else { q.limit.min(5000) };
        let sql = format!("SELECT i.payload FROM items i{where_sql} ORDER BY {} LIMIT ? OFFSET ?", order_parts.join(", "));
        values.push(Value::Integer(limit as i64));
        values.push(Value::Integer(q.start_index as i64));
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(values.iter()), |r| r.get::<_, String>(0))?;
        let mut items = Vec::with_capacity(limit.min(total as usize));
        for payload in rows {
            items.push(Self::item_from_payload(&payload?)?);
        }
        Ok((items, total as usize))
    }

    /// Distinct genres / studios / tags across a library or the whole database (for filter chips).
    pub fn distinct_json_values(&self, library_id: Option<&str>, field: &str) -> AppResult<Vec<String>> {
        if !matches!(field, "genres" | "studios" | "tags") {
            return Ok(Vec::new());
        }
        let conn = self.conn.lock().map_err(|_| poison())?;
        let sql = format!(
            "SELECT DISTINCT value FROM items i, json_each(i.payload, '$.{field}') WHERE value IS NOT NULL AND value != '' {} ORDER BY value COLLATE NOCASE",
            if library_id.is_some() { "AND i.library_id = ?1" } else { "" }
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = if let Some(lib) = library_id {
            stmt.query_map(params![lib], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?
        } else {
            stmt.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?
        };
        Ok(rows)
    }

    pub fn library_counts(&self) -> AppResult<HashMap<String, i64>> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        let mut stmt = conn.prepare("SELECT library_id, COUNT(*) FROM items WHERE item_type NOT IN ('Season','Episode') GROUP BY library_id")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?.collect::<rusqlite::Result<HashMap<_, _>>>()?;
        Ok(rows)
    }

    pub fn item_counts_by_type(&self) -> AppResult<HashMap<String, i64>> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        let mut stmt = conn.prepare("SELECT item_type, COUNT(*) FROM items GROUP BY item_type")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?.collect::<rusqlite::Result<HashMap<_, _>>>()?;
        Ok(rows)
    }

    pub fn total_items(&self) -> AppResult<i64> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        Ok(conn.query_row("SELECT COUNT(*) FROM items", [], |r| r.get(0))?)
    }

    // ---------- user item data ----------
    fn row_to_user_data(row: &Row<'_>) -> rusqlite::Result<UserItemData> {
        Ok(UserItemData {
            is_favorite: row.get::<_, i64>(0)? != 0,
            play_count: row.get(1)?,
            playback_position_ticks: row.get(2)?,
            last_played_at: row.get(3)?,
            played: row.get::<_, i64>(4)? != 0,
        })
    }

    pub fn get_user_item_data(&self, user_id: &str, item_id: &str) -> AppResult<UserItemData> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        Ok(conn
            .query_row(
                "SELECT is_favorite, play_count, playback_position_ticks, last_played_at, played FROM user_item_data WHERE user_id = ?1 AND item_id = ?2",
                params![user_id, item_id],
                Self::row_to_user_data,
            )
            .optional()?
            .unwrap_or_default())
    }

    pub fn user_data_map(&self, user_id: &str) -> AppResult<HashMap<String, UserItemData>> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        // row_to_user_data reads the five state columns starting at index 0; keep the
        // item id last so the shared decoder can be used for both single and bulk reads.
        let mut stmt = conn.prepare("SELECT is_favorite, play_count, playback_position_ticks, last_played_at, played, item_id FROM user_item_data WHERE user_id = ?1")?;
        let rows = stmt
            .query_map(params![user_id], |r| Ok((r.get::<_, String>(5)?, Self::row_to_user_data(r)?)))?
            .collect::<rusqlite::Result<HashMap<_, _>>>()?;
        Ok(rows)
    }

    fn ensure_data_row(conn: &Connection, user_id: &str, item_id: &str) -> AppResult<()> {
        conn.execute("INSERT OR IGNORE INTO user_item_data(user_id, item_id) VALUES (?1, ?2)", params![user_id, item_id])?;
        Ok(())
    }

    pub fn set_favorite(&self, user_id: &str, item_id: &str, favorite: bool) -> AppResult<UserItemData> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        Self::ensure_data_row(&conn, user_id, item_id)?;
        conn.execute("UPDATE user_item_data SET is_favorite = ?1 WHERE user_id = ?2 AND item_id = ?3", params![favorite as i64, user_id, item_id])?;
        drop(conn);
        self.get_user_item_data(user_id, item_id)
    }

    pub fn set_played(&self, user_id: &str, item_id: &str, played: bool, runtime_ticks: Option<i64>) -> AppResult<UserItemData> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        Self::ensure_data_row(&conn, user_id, item_id)?;
        if played {
            let current: UserItemData = conn.query_row(
                "SELECT is_favorite, play_count, playback_position_ticks, last_played_at, played FROM user_item_data WHERE user_id = ?1 AND item_id = ?2",
                params![user_id, item_id],
                Self::row_to_user_data,
            )?;
            let increment = if current.played { 0 } else { 1 };
            conn.execute(
                "UPDATE user_item_data SET played = 1, play_count = play_count + ?1, playback_position_ticks = ?2, last_played_at = ?3 WHERE user_id = ?4 AND item_id = ?5",
                params![increment, runtime_ticks.unwrap_or(0).max(0), now_unix(), user_id, item_id],
            )?;
        } else {
            conn.execute(
                "UPDATE user_item_data SET played = 0, play_count = 0, playback_position_ticks = 0 WHERE user_id = ?1 AND item_id = ?2",
                params![user_id, item_id],
            )?;
        }
        drop(conn);
        self.get_user_item_data(user_id, item_id)
    }

    /// Saves playback progress. Near the end (>=90% of runtime) the item is auto-marked played.
    pub fn update_playback_position(&self, user_id: &str, item_id: &str, position_ticks: i64, runtime_ticks: Option<i64>) -> AppResult<UserItemData> {
        let position_ticks = position_ticks.max(0);
        let conn = self.conn.lock().map_err(|_| poison())?;
        Self::ensure_data_row(&conn, user_id, item_id)?;
        let current: UserItemData = conn.query_row(
            "SELECT is_favorite, play_count, playback_position_ticks, last_played_at, played FROM user_item_data WHERE user_id = ?1 AND item_id = ?2",
            params![user_id, item_id],
            Self::row_to_user_data,
        )?;
        let near_end = runtime_ticks.map(|r| r > 0 && position_ticks * 10 >= r * 9).unwrap_or(false);
        if near_end {
            let increment = if current.played { 0 } else { 1 };
            conn.execute(
                "UPDATE user_item_data SET played = 1, play_count = play_count + ?1, playback_position_ticks = ?2, last_played_at = ?3 WHERE user_id = ?4 AND item_id = ?5",
                params![increment, position_ticks, now_unix(), user_id, item_id],
            )?;
        } else {
            conn.execute(
                "UPDATE user_item_data SET played = 0, playback_position_ticks = ?1, last_played_at = ?2 WHERE user_id = ?3 AND item_id = ?4",
                params![position_ticks, now_unix(), user_id, item_id],
            )?;
        }
        drop(conn);
        self.get_user_item_data(user_id, item_id)
    }

    /// Set a raw resume position without re-evaluating the played flag or play count.
    /// Used when a client supplies both Played and PlaybackPositionTicks explicitly.
    pub fn set_playback_position_exact(&self, user_id: &str, item_id: &str, position_ticks: i64) -> AppResult<UserItemData> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        Self::ensure_data_row(&conn, user_id, item_id)?;
        conn.execute(
            "UPDATE user_item_data SET playback_position_ticks = ?1, last_played_at = ?2 WHERE user_id = ?3 AND item_id = ?4",
            params![position_ticks.max(0), now_unix(), user_id, item_id],
        )?;
        drop(conn);
        self.get_user_item_data(user_id, item_id)
    }

    // ---------- play sessions ----------
    pub fn upsert_session(&self, s: &PlaySession) -> AppResult<()> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        let payload = serde_json::to_string(s)?;
        conn.execute(
            "INSERT INTO sessions(id, user_id, device_id, client, device_name, version, remote_address, created_at, last_activity_at, now_playing_item_id, payload)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
             ON CONFLICT(id) DO UPDATE SET device_id=excluded.device_id, client=excluded.client, device_name=excluded.device_name,
                version=excluded.version, remote_address=excluded.remote_address, last_activity_at=excluded.last_activity_at,
                now_playing_item_id=excluded.now_playing_item_id, payload=excluded.payload",
            params![s.id, s.user_id, s.device_id, s.client, s.device_name, s.version, s.remote_address, s.created_at, s.last_activity_at, s.now_playing_item_id, payload],
        )?;
        Ok(())
    }

    pub fn get_session(&self, id: &str) -> AppResult<Option<PlaySession>> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        let payload: Option<String> = conn.query_row("SELECT payload FROM sessions WHERE id = ?1", params![id], |r| r.get(0)).optional()?;
        payload.map(|p| Ok(serde_json::from_str::<PlaySession>(&p)?)).transpose()
    }

    pub fn list_sessions(&self, user_id: Option<&str>) -> AppResult<Vec<PlaySession>> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        let mut out = Vec::new();
        if let Some(uid) = user_id {
            let mut stmt = conn.prepare("SELECT payload FROM sessions WHERE user_id = ?1 ORDER BY last_activity_at DESC")?;
            let rows = stmt.query_map(params![uid], |r| r.get::<_, String>(0))?;
            for p in rows {
                out.push(serde_json::from_str::<PlaySession>(&p?)?);
            }
        } else {
            let mut stmt = conn.prepare("SELECT payload FROM sessions ORDER BY last_activity_at DESC")?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            for p in rows {
                out.push(serde_json::from_str::<PlaySession>(&p?)?);
            }
        }
        Ok(out)
    }

    pub fn delete_session(&self, id: &str) -> AppResult<bool> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        conn.execute("DELETE FROM tokens WHERE session_id = ?1", params![id])?;
        Ok(conn.execute("DELETE FROM sessions WHERE id = ?1", params![id])? > 0)
    }

    pub fn prune_sessions(&self, before: i64) -> AppResult<usize> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        conn.execute("DELETE FROM tokens WHERE session_id IN (SELECT id FROM sessions WHERE last_activity_at < ?1)", params![before])?;
        Ok(conn.execute("DELETE FROM sessions WHERE last_activity_at < ?1", params![before])?)
    }

    pub fn session_ids_for_user(&self, user_id: &str) -> AppResult<HashSet<String>> {
        let conn = self.conn.lock().map_err(|_| poison())?;
        let mut stmt = conn.prepare("SELECT id FROM sessions WHERE user_id = ?1")?;
        let rows = stmt.query_map(params![user_id], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<HashSet<_>>>()?;
        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mem() -> Db {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        let db = Db { conn: Mutex::new(conn) };
        db.migrate().unwrap();
        db
    }

    fn sample_item(id: &str, lib: &str, typ: &str, name: &str) -> StoredItem {
        let mut it = StoredItem::new(id.into(), lib.into(), typ, name);
        it.genres = vec!["Drama".into()];
        it
    }

    #[test]
    fn password_round_trip() {
        let enc = encode_password("s3cret!");
        assert!(verify_password(&enc, "s3cret!"));
        assert!(!verify_password(&enc, "wrong"));
        assert!(!verify_password("garbage", "s3cret!"));
    }

    #[test]
    fn admin_bootstrap_is_idempotent() {
        let db = mem();
        let (u, gen) = db.ensure_admin("admin", None).unwrap();
        assert!(u.is_admin && u.enabled);
        assert!(gen.is_some());
        let (u2, gen2) = db.ensure_admin("admin", Some("ignored-after-first-run")).unwrap();
        assert_eq!(u.id, u2.id);
        assert!(gen2.is_none());
        assert!(verify_password(&u.password_hash, gen.as_deref().unwrap()));
    }

    #[test]
    fn tokens_sessions_and_disable() {
        let db = mem();
        let (u, _) = db.ensure_admin("admin", Some("pw123456")).unwrap();
        let now = now_unix();
        let s = AuthSession { token_hash: "hash".into(), token: "raw".into(), user_id: u.id.clone(), user_name: u.name.clone(), is_admin: true, session_id: "sess".into(), device_id: "dev".into(), client: "test".into(), device_name: "PC".into(), version: "1".into(), remote_address: None, created_at: now, expires_at: now + 60, last_seen_at: now };
        db.create_token(&s).unwrap();
        let got = db.get_token("hash").unwrap().unwrap();
        assert_eq!(got.user_id, u.id);
        db.set_user_enabled(&u.id, false).unwrap();
        assert!(db.get_token("hash").unwrap().is_none());
    }

    #[test]
    fn rescan_replaces_and_cascades() {
        let db = mem();
        let lib = db.add_library("Movies", "movies", &["/media/movies".into()]).unwrap();
        let a = sample_item("a", &lib.id, "Movie", "Alpha");
        let b = sample_item("b", &lib.id, "Movie", "Beta");
        db.replace_library_items(&lib.id, &[a.clone(), b.clone()], 100).unwrap();
        let (u, _) = db.ensure_admin("admin", Some("pw123456")).unwrap();
        db.set_favorite(&u.id, "b", true).unwrap();
        let c = sample_item("c", &lib.id, "Movie", "Gamma");
        let removed = db.replace_library_items(&lib.id, &[a, c], 200).unwrap();
        assert_eq!(removed, 1);
        assert!(db.get_item("b").unwrap().is_none());
        assert!(!db.get_user_item_data(&u.id, "b").unwrap().is_favorite);
        assert_eq!(db.list_libraries().unwrap()[0].last_scan_at, Some(200));
    }

    #[test]
    fn query_filters_sorts_and_pages() {
        let db = mem();
        let lib = db.add_library("Movies", "movies", &[]).unwrap();
        let mut a = sample_item("a", &lib.id, "Movie", "The Alpha");
        a.production_year = Some(2001);
        a.community_rating = Some(8.5);
        let mut b = sample_item("b", &lib.id, "Movie", "Beta");
        b.production_year = Some(2010);
        b.community_rating = Some(7.0);
        db.upsert_item(&a).unwrap();
        db.upsert_item(&b).unwrap();
        let (u, _) = db.ensure_admin("admin", Some("pw123456")).unwrap();
        db.set_favorite(&u.id, "b", true).unwrap();
        let mut q = ItemQuery { parent_id: Some(lib.id.clone()), recursive: true, include_types: vec!["Movie".into()], sort_by: vec!["SortName".into()], limit: 1, user_id: Some(u.id.clone()), ..Default::default() };
        let (items, total) = db.query_items(&q).unwrap();
        assert_eq!(total, 2);
        assert_eq!(items[0].name, "The Alpha");
        q.start_index = 1;
        assert_eq!(db.query_items(&q).unwrap().0[0].name, "Beta");
        q.filters = vec!["IsFavorite".into()];
        q.start_index = 0;
        let (fav, total) = db.query_items(&q).unwrap();
        assert_eq!(total, 1);
        assert_eq!(fav[0].id, "b");
        q.filters.clear();
        q.genres = vec!["Drama".into()];
        q.years = vec![2001];
        assert_eq!(db.query_items(&q).unwrap().1, 1);
        q.search_term = Some("alp".into());
        assert_eq!(db.query_items(&q).unwrap().0[0].id, "a");
        let mut rq = q.clone();
        rq.search_term = None; rq.genres.clear(); rq.years.clear();
        rq.sort_by = vec!["CommunityRating".into()]; rq.sort_descending = true; rq.limit = 10;
        assert_eq!(db.query_items(&rq).unwrap().0[0].id, "a");
        rq.sort_by = vec!["Random".into()];
        assert_eq!(db.query_items(&rq).unwrap().1, 2);
    }

    #[test]
    fn playback_progress_and_auto_played() {
        let db = mem();
        let (u, _) = db.ensure_admin("admin", Some("pw123456")).unwrap();
        let d = db.update_playback_position(&u.id, "x", 50, Some(100)).unwrap();
        assert_eq!(d.playback_position_ticks, 50);
        assert!(!d.played);
        let d = db.update_playback_position(&u.id, "x", 95, Some(100)).unwrap();
        assert!(d.played);
        assert_eq!(d.play_count, 1);
        let d = db.set_played(&u.id, "x", false, Some(100)).unwrap();
        assert!(!d.played && d.play_count == 0 && d.playback_position_ticks == 0);
    }
}
