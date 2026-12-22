use std::path::{Path, PathBuf};

use chrono::{Local, Utc};
use rusqlite::{params, Connection, ErrorCode, OptionalExtension};

use crate::error::{LittleTickError, Result};
use crate::models::{AppSettings, Category, RestState};

pub const CURRENT_SCHEMA_VERSION: i64 = 2;
const MAX_AUTO_BACKUPS: usize = 7;

pub fn default_data_dir() -> Result<PathBuf> {
    let base = dirs::data_local_dir().ok_or_else(|| {
        LittleTickError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "无法定位本地应用数据目录",
        ))
    })?;
    Ok(base.join("LittleTick"))
}

pub fn default_db_path() -> Result<PathBuf> {
    Ok(default_data_dir()?.join("littletick.db"))
}

pub fn default_backup_dir(db_path: &Path) -> PathBuf {
    db_path
        .parent()
        .map(|p| p.join("backups"))
        .unwrap_or_else(|| PathBuf::from("backups"))
}

pub struct Database {
    pub(crate) conn: Connection,
    pub path: Option<PathBuf>,
    pub recovery_notice: Option<String>,
}

impl Database {
    /// Opens or creates the SQLite database with integrity check, WAL, migrations, and defaults.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }

        let mut recovery_notice = None;
        let conn = match Self::try_open_and_check(path) {
            Ok(c) => c,
            Err(reason) => {
                let ts = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
                let quarantined = quarantine_db_files(path, &ts)?;
                let backup_hint = list_backup_files(&default_backup_dir(path))
                    .first()
                    .map(|p| format!("；检测到最近备份: {}", p.display()))
                    .unwrap_or_default();
                recovery_notice = Some(format!(
                    "检测到本地数据库异常（{reason}），已将原文件隔离至 {}{backup_hint}。可在设置中手动从备份恢复。",
                    quarantined.display()
                ));
                Self::try_open_and_check(path).map_err(|e| LittleTickError::CorruptDatabase {
                    quarantined_path: quarantined.display().to_string(),
                    reason: e,
                })?
            }
        };

        let mut db = Self {
            conn,
            path: Some(path.to_path_buf()),
            recovery_notice,
        };
        db.configure_connection(false)?;
        db.migrate()?;
        db.seed_defaults()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let mut db = Self {
            conn,
            path: None,
            recovery_notice: None,
        };
        db.configure_connection(true)?;
        db.migrate()?;
        db.seed_defaults()?;
        Ok(db)
    }

    pub fn schema_version(&self) -> Result<i64> {
        let v: i64 = self.conn.query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |r| r.get(0),
        )?;
        Ok(v)
    }

    fn try_open_and_check(path: &Path) -> std::result::Result<Connection, String> {
        let existed = path.exists();
        let conn = Connection::open(path).map_err(|e| e.to_string())?;
        conn.busy_timeout(std::time::Duration::from_millis(5000))
            .map_err(|e| e.to_string())?;
        if existed {
            let check: std::result::Result<String, rusqlite::Error> =
                conn.query_row("PRAGMA quick_check(1)", [], |row| row.get(0));
            match check {
                Ok(status) if status.eq_ignore_ascii_case("ok") => {}
                Ok(status) => return Err(format!("quick_check 返回: {status}")),
                Err(err) => {
                    if matches!(
                        err.sqlite_error_code(),
                        Some(ErrorCode::DatabaseCorrupt) | Some(ErrorCode::NotADatabase)
                    ) {
                        return Err(err.to_string());
                    }
                    return Err(err.to_string());
                }
            }
        }
        Ok(conn)
    }

    fn configure_connection(&self, in_memory: bool) -> Result<()> {
        self.conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        self.conn
            .busy_timeout(std::time::Duration::from_millis(5000))?;
        if !in_memory {
            let _mode: String =
                self.conn
                    .query_row("PRAGMA journal_mode = WAL;", [], |row| row.get(0))?;
            self.conn.execute_batch("PRAGMA synchronous = NORMAL;")?;
        }
        Ok(())
    }

    fn migrate(&mut self) -> Result<()> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS schema_migrations (
                version INTEGER PRIMARY KEY,
                applied_at TEXT NOT NULL
            );",
        )?;

        let applied_version = self.schema_version()?;

        if applied_version < 1 {
            let tx = self.conn.transaction()?;
            tx.execute_batch(
                "
                CREATE TABLE IF NOT EXISTS app_meta (
                    key TEXT PRIMARY KEY,
                    value TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS categories (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL UNIQUE,
                    color TEXT NOT NULL,
                    is_default INTEGER NOT NULL DEFAULT 0,
                    sort_order INTEGER NOT NULL DEFAULT 0
                );

                CREATE TABLE IF NOT EXISTS tasks (
                    id TEXT PRIMARY KEY,
                    title TEXT NOT NULL,
                    description TEXT NOT NULL DEFAULT '',
                    category_id TEXT NOT NULL,
                    priority TEXT NOT NULL DEFAULT 'medium'
                        CHECK (priority IN ('low', 'medium', 'high')),
                    status TEXT NOT NULL DEFAULT 'todo'
                        CHECK (status IN ('unscheduled', 'todo', 'in_progress', 'paused', 'waiting', 'completed', 'archived')),
                    plan_source TEXT NOT NULL DEFAULT 'planned'
                        CHECK (plan_source IN ('planned', 'ad_hoc')),
                    execution_type TEXT NOT NULL DEFAULT 'human'
                        CHECK (execution_type IN ('human', 'ai')),
                    planned_date TEXT,
                    due_at TEXT,
                    estimated_minutes INTEGER,
                    actual_seconds INTEGER NOT NULL DEFAULT 0 CHECK (actual_seconds >= 0),
                    reminder_muted INTEGER NOT NULL DEFAULT 0,
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL,
                    completed_at TEXT,
                    deleted_at TEXT,
                    sort_order INTEGER NOT NULL DEFAULT 0,
                    FOREIGN KEY (category_id) REFERENCES categories(id) ON UPDATE CASCADE
                );

                CREATE INDEX IF NOT EXISTS idx_tasks_planned_date ON tasks(planned_date) WHERE deleted_at IS NULL;
                CREATE INDEX IF NOT EXISTS idx_tasks_status ON tasks(status) WHERE deleted_at IS NULL;

                CREATE TABLE IF NOT EXISTS time_entries (
                    id TEXT PRIMARY KEY,
                    task_id TEXT NOT NULL,
                    task_title TEXT NOT NULL,
                    category_id TEXT NOT NULL,
                    plan_source TEXT NOT NULL DEFAULT 'planned'
                        CHECK (plan_source IN ('planned', 'ad_hoc')),
                    started_at TEXT NOT NULL,
                    ended_at TEXT,
                    last_heartbeat_at TEXT NOT NULL,
                    duration_seconds INTEGER NOT NULL DEFAULT 0 CHECK (duration_seconds >= 0),
                    is_manual INTEGER NOT NULL DEFAULT 0,
                    note TEXT NOT NULL DEFAULT '',
                    FOREIGN KEY (task_id) REFERENCES tasks(id) ON DELETE CASCADE
                );

                CREATE UNIQUE INDEX IF NOT EXISTS idx_single_active_human_timer
                    ON time_entries((1)) WHERE ended_at IS NULL;
                CREATE INDEX IF NOT EXISTS idx_time_entries_task ON time_entries(task_id);
                CREATE INDEX IF NOT EXISTS idx_time_entries_started ON time_entries(started_at);

                CREATE TABLE IF NOT EXISTS ai_tasks (
                    id TEXT PRIMARY KEY,
                    task_id TEXT,
                    title TEXT NOT NULL,
                    agent_name TEXT NOT NULL,
                    project_name TEXT NOT NULL DEFAULT '',
                    status TEXT NOT NULL DEFAULT 'queued'
                        CHECK (status IN ('queued', 'running', 'waiting_confirm', 'completed', 'failed')),
                    started_at TEXT,
                    completed_at TEXT,
                    updated_at TEXT NOT NULL,
                    project_path TEXT,
                    result_note TEXT,
                    result_url TEXT,
                    created_at TEXT NOT NULL,
                    FOREIGN KEY (task_id) REFERENCES tasks(id) ON DELETE SET NULL
                );

                CREATE INDEX IF NOT EXISTS idx_ai_tasks_status ON ai_tasks(status);

                CREATE TABLE IF NOT EXISTS plan_changes (
                    id TEXT PRIMARY KEY,
                    entity_type TEXT NOT NULL,
                    entity_id TEXT NOT NULL,
                    change_type TEXT NOT NULL,
                    summary TEXT NOT NULL,
                    created_at TEXT NOT NULL
                );

                CREATE INDEX IF NOT EXISTS idx_plan_changes_created ON plan_changes(created_at DESC);

                CREATE TABLE IF NOT EXISTS app_usage (
                    id TEXT PRIMARY KEY,
                    app_name TEXT NOT NULL,
                    started_at TEXT NOT NULL,
                    ended_at TEXT NOT NULL,
                    duration_seconds INTEGER NOT NULL CHECK (duration_seconds >= 0)
                );

                CREATE INDEX IF NOT EXISTS idx_app_usage_started ON app_usage(started_at);
                ",
            )?;
            tx.execute(
                "INSERT INTO schema_migrations(version, applied_at) VALUES (?1, ?2)",
                params![1_i64, Utc::now().to_rfc3339()],
            )?;
            tx.commit()?;
        }

        // Migration v2: Lifecycle & time-awareness fields, parent/child hierarchy,
        // today focus, inbox, task switches, and idempotent seed keys.
        if applied_version < 2 {
            // Backup existing file DB before schema migration when rows exist.
            if let Some(db_path) = &self.path {
                let count: i64 = self
                    .conn
                    .query_row("SELECT COUNT(*) FROM tasks", [], |r| r.get(0))
                    .unwrap_or(0);
                if count > 0 {
                    let dir = default_backup_dir(db_path);
                    let ts = Local::now().format("%Y%m%d-%H%M%S").to_string();
                    let _ = self.create_sqlite_backup(&dir.join(format!("pre-v2-{ts}.db")));
                }
            }

            let tx = self.conn.transaction()?;
            let alter_stmts = [
                "ALTER TABLE tasks ADD COLUMN estimated_minutes_max INTEGER",
                "ALTER TABLE tasks ADD COLUMN task_type TEXT NOT NULL DEFAULT 'task'",
                "ALTER TABLE tasks ADD COLUMN scheduled_start TEXT",
                "ALTER TABLE tasks ADD COLUMN scheduled_end TEXT",
                "ALTER TABLE tasks ADD COLUMN deadline TEXT",
                "ALTER TABLE tasks ADD COLUMN expires_at TEXT",
                "ALTER TABLE tasks ADD COLUMN review_at TEXT",
                "ALTER TABLE tasks ADD COLUMN recurrence_rule TEXT",
                "ALTER TABLE tasks ADD COLUMN parent_task_id TEXT REFERENCES tasks(id) ON DELETE SET NULL",
                "ALTER TABLE tasks ADD COLUMN deferred_until TEXT",
                "ALTER TABLE tasks ADD COLUMN is_deferred INTEGER NOT NULL DEFAULT 0",
                "ALTER TABLE tasks ADD COLUMN completion_policy TEXT NOT NULL DEFAULT 'manual'",
                "ALTER TABLE tasks ADD COLUMN is_today_focus INTEGER NOT NULL DEFAULT 0",
                "ALTER TABLE tasks ADD COLUMN focus_date TEXT",
                "ALTER TABLE tasks ADD COLUMN seed_key TEXT",
                "ALTER TABLE tasks ADD COLUMN related_task_ids TEXT NOT NULL DEFAULT '[]'",
                "ALTER TABLE tasks ADD COLUMN recurrence_source_id TEXT REFERENCES tasks(id) ON DELETE SET NULL",
                "ALTER TABLE tasks ADD COLUMN recurrence_instance_date TEXT",
            ];
            for sql in alter_stmts {
                tx.execute_batch(sql)?;
            }

            tx.execute_batch(
                "
                CREATE INDEX IF NOT EXISTS idx_tasks_parent ON tasks(parent_task_id) WHERE deleted_at IS NULL;
                CREATE UNIQUE INDEX IF NOT EXISTS idx_tasks_seed_key ON tasks(seed_key) WHERE seed_key IS NOT NULL;
                CREATE UNIQUE INDEX IF NOT EXISTS idx_tasks_recurrence_instance
                    ON tasks(recurrence_source_id, recurrence_instance_date)
                    WHERE recurrence_source_id IS NOT NULL;

                CREATE TABLE IF NOT EXISTS inbox_items (
                    id TEXT PRIMARY KEY,
                    content TEXT NOT NULL,
                    notes TEXT NOT NULL DEFAULT '',
                    status TEXT NOT NULL DEFAULT 'open'
                        CHECK (status IN ('open', 'converted', 'archived')),
                    converted_task_id TEXT,
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL,
                    FOREIGN KEY (converted_task_id) REFERENCES tasks(id) ON DELETE SET NULL
                );

                CREATE INDEX IF NOT EXISTS idx_inbox_status ON inbox_items(status);

                CREATE TABLE IF NOT EXISTS task_switches (
                    id TEXT PRIMARY KEY,
                    from_task_id TEXT,
                    from_task_title TEXT,
                    to_task_id TEXT,
                    to_task_title TEXT,
                    switched_at TEXT NOT NULL
                );

                CREATE INDEX IF NOT EXISTS idx_task_switches_at ON task_switches(switched_at DESC);
                ",
            )?;

            tx.execute(
                "INSERT INTO schema_migrations(version, applied_at) VALUES (?1, ?2)",
                params![2_i64, Utc::now().to_rfc3339()],
            )?;
            tx.commit()?;
        }

        Ok(())
    }

    fn seed_defaults(&mut self) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let cat_count: i64 =
            self.conn
                .query_row("SELECT COUNT(*) FROM categories", [], |r| r.get(0))?;
        if cat_count == 0 {
            let defaults = [
                ("cat_study", "学习", "#A78BFA", 10),
                ("cat_dev", "开发", "#6EE7B7", 20),
                ("cat_create", "创作", "#F9A8D4", 30),
                ("cat_daily", "日常", "#93C5FD", 40),
                ("cat_social", "社交", "#FCD34D", 50),
                ("cat_fun", "娱乐", "#C4B5FD", 60),
                ("cat_rest", "休息", "#5EEAD4", 70),
            ];
            let tx = self.conn.transaction()?;
            for (id, name, color, sort) in defaults {
                tx.execute(
                    "INSERT INTO categories(id, name, color, is_default, sort_order) VALUES (?1, ?2, ?3, 1, ?4)",
                    params![id, name, color, sort],
                )?;
            }
            tx.commit()?;
        }

        let has_settings: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM app_meta WHERE key = 'settings'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        if has_settings.is_none() {
            let json = serde_json::to_string(&AppSettings::default())?;
            self.conn.execute(
                "INSERT INTO app_meta(key, value, updated_at) VALUES ('settings', ?1, ?2)",
                params![json, now],
            )?;
        }

        let has_rest: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM app_meta WHERE key = 'rest_state'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        if has_rest.is_none() {
            let rest = RestState {
                active: false,
                date: None,
                activated_at: None,
                paused_task_id: None,
                previous_reminder_paused_until: None,
            };
            let json = serde_json::to_string(&rest)?;
            self.conn.execute(
                "INSERT INTO app_meta(key, value, updated_at) VALUES ('rest_state', ?1, ?2)",
                params![json, now],
            )?;
        }

        Ok(())
    }

    pub fn data_version(&self) -> Result<i64> {
        let v: i64 = self
            .conn
            .query_row("PRAGMA data_version", [], |row| row.get(0))?;
        Ok(v)
    }

    pub fn create_sqlite_backup(&self, backup_path: &Path) -> Result<()> {
        if let Some(parent) = backup_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if backup_path.exists() {
            std::fs::remove_file(backup_path)?;
        }
        let escaped = backup_path.to_string_lossy().replace('\'', "''");
        self.conn
            .execute_batch(&format!("VACUUM INTO '{escaped}';"))?;
        Ok(())
    }

    pub fn ensure_daily_backup(&self) -> Result<Option<PathBuf>> {
        let Some(db_path) = &self.path else {
            return Ok(None);
        };
        let dir = default_backup_dir(db_path);
        std::fs::create_dir_all(&dir)?;
        let today = Local::now().format("%Y-%m-%d").to_string();
        let target = dir.join(format!("littletick-{today}.db"));
        if target.exists() {
            return Ok(None);
        }
        self.create_sqlite_backup(&target)?;
        let mut existing = list_backup_files(&dir);
        while existing.len() > MAX_AUTO_BACKUPS {
            if let Some(oldest) = existing.pop() {
                let _ = std::fs::remove_file(oldest);
            }
        }
        Ok(Some(target))
    }

    pub fn get_meta_json<T: serde::de::DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let raw: Option<String> = self
            .conn
            .query_row("SELECT value FROM app_meta WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()?;
        match raw {
            Some(s) => Ok(Some(serde_json::from_str(&s)?)),
            None => Ok(None),
        }
    }

    pub fn set_meta_json<T: serde::Serialize>(&self, key: &str, value: &T) -> Result<()> {
        let json = serde_json::to_string(value)?;
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO app_meta(key, value, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![key, json, now],
        )?;
        Ok(())
    }

    pub fn categories(&self) -> Result<Vec<Category>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, color, is_default, sort_order FROM categories ORDER BY sort_order ASC, name ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Category {
                id: r.get(0)?,
                name: r.get(1)?,
                color: r.get(2)?,
                is_default: r.get::<_, i64>(3)? != 0,
                sort_order: r.get(4)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }
}

fn quarantine_db_files(path: &Path, stamp: &str) -> Result<PathBuf> {
    let base_name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "littletick.db".to_string());
    let dest = path.with_file_name(format!("{base_name}.corrupt-{stamp}"));
    if path.exists() {
        std::fs::rename(path, &dest)?;
    }
    for suffix in ["-wal", "-shm"] {
        let side = PathBuf::from(format!("{}{suffix}", path.display()));
        if side.exists() {
            let side_dest = PathBuf::from(format!("{}{suffix}", dest.display()));
            let _ = std::fs::rename(side, side_dest);
        }
    }
    Ok(dest)
}

pub fn list_backup_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| {
            let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("");
            ext.eq_ignore_ascii_case("db") || ext.eq_ignore_ascii_case("json")
        })
        .collect();
    files.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
    files
}
