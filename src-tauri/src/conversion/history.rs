use crate::conversion::task::{ConversionTask, TaskStatus};
use crate::errors::AppError;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// SQLite-backed history for terminal conversion tasks.
///
/// TaskManager remains the live runtime source. This store is only a durable
/// projection of terminal task snapshots and is intentionally independent of
/// queue scheduling and progress delivery.
pub struct TaskHistoryStore {
    connection: Arc<Mutex<Connection>>,
}

impl TaskHistoryStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, AppError> {
        let connection = Connection::open(path).map_err(|e| AppError::io(e.to_string()))?;
        let store = Self {
            connection: Arc::new(Mutex::new(connection)),
        };
        store.initialize()?;
        Ok(store)
    }

    pub fn in_memory() -> Result<Self, AppError> {
        let connection = Connection::open_in_memory()
            .map_err(|e| AppError::io(e.to_string()))?;
        let store = Self {
            connection: Arc::new(Mutex::new(connection)),
        };
        store.initialize()?;
        Ok(store)
    }

    fn initialize(&self) -> Result<(), AppError> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| AppError::internal("task history database mutex poisoned"))?;

        let version: i64 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(|e| AppError::io(e.to_string()))?;

        match version {
            0 => {
                connection
                    .execute_batch(
                        "CREATE TABLE IF NOT EXISTS conversion_task_history (
                            task_id TEXT PRIMARY KEY NOT NULL,
                            input_path TEXT NOT NULL,
                            output_path TEXT,
                            output_paths TEXT NOT NULL,
                            status TEXT NOT NULL,
                            error TEXT,
                            created_at INTEGER NOT NULL,
                            started_at INTEGER,
                            finished_at INTEGER,
                            duration_ms INTEGER,
                            output_size_bytes INTEGER
                        );",
                    )
                    .map_err(|e| AppError::io(e.to_string()))?;

                // Compatibility migration: databases created before `started_at`
                // existed won't have the column. `ALTER TABLE ... ADD COLUMN` is
                // idempotent when guarded by a schema check.
                let has_started_at: bool = connection
                    .prepare("PRAGMA table_info(conversion_task_history)")
                    .and_then(|mut stmt| {
                        stmt.query_map([], |row| row.get::<_, String>(1))
                            .map(|names| {
                                names
                                    .filter_map(|n| n.ok())
                                    .any(|name| name == "started_at")
                            })
                    })
                    .map_err(|e| AppError::io(e.to_string()))?;

                if !has_started_at {
                    connection
                        .execute(
                            "ALTER TABLE conversion_task_history ADD COLUMN started_at INTEGER",
                            [],
                        )
                        .map_err(|e| AppError::io(e.to_string()))?;
                }

                connection
                    .pragma_update(None, "user_version", 1)
                    .map_err(|e| AppError::io(e.to_string()))?;
            }
            1 => {
                // Current schema version. Nothing to do.
            }
            _ => {
                return Err(AppError::internal(format!(
                    "unsupported task history schema version: {version}"
                )));
            }
        }
        Ok(())
    }

    /// Insert or update one terminal task snapshot.
    ///
    /// This is the raw writer; it does no dedup. The observer loop in
    /// `lib.rs` is responsible for skipping tasks it has already persisted.
    pub fn save(&self, task: &ConversionTask) -> Result<(), AppError> {
        if !matches!(
            task.status,
            TaskStatus::Success | TaskStatus::Failed | TaskStatus::Cancelled
        ) {
            return Ok(());
        }
        let output_paths = serde_json::to_string(&task.output_paths)
            .map_err(|e| AppError::internal(e.to_string()))?;
        let connection = self
            .connection
            .lock()
            .map_err(|_| AppError::internal("task history database mutex poisoned"))?;
        connection
            .execute(
                "INSERT INTO conversion_task_history
                 (task_id, input_path, output_path, output_paths, status, error,
                  created_at, started_at, finished_at, duration_ms, output_size_bytes)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT(task_id) DO UPDATE SET
                   input_path = excluded.input_path,
                   output_path = excluded.output_path,
                   output_paths = excluded.output_paths,
                   status = excluded.status,
                   error = excluded.error,
                   created_at = excluded.created_at,
                   started_at = excluded.started_at,
                   finished_at = excluded.finished_at,
                   duration_ms = excluded.duration_ms,
                   output_size_bytes = excluded.output_size_bytes",
                params![
                    task.id,
                    task.input_path,
                    task.output_path,
                    output_paths,
                    status_name(task.status),
                    task.error,
                    task.created_at as i64,
                    task.started_at.map(|v| v as i64),
                    task.finished_at.map(|v| v as i64),
                    task.duration_ms.map(|v| v as i64),
                    task.output_size_bytes.map(|v| v as i64),
                ],
            )
            .map_err(|e| AppError::io(e.to_string()))?;
        Ok(())
    }

    /// Persist a terminal snapshot. This is the raw writer used by the
    /// observer loop; it performs the upsert unconditionally so the caller
    /// can decide whether deduplication is needed.
    pub fn persist_terminal(&self, task: &ConversionTask) -> Result<(), AppError> {
        self.save(task)
    }

    /// Delete the oldest history rows so the table never grows past
    /// `max_entries`. Called after each upsert by the observer loop.
    pub fn prune(&self, max_entries: usize) -> Result<(), AppError> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| AppError::internal("task history database mutex poisoned"))?;
        connection
            .execute(
                "DELETE FROM conversion_task_history
                 WHERE rowid NOT IN (
                     SELECT rowid FROM conversion_task_history
                     ORDER BY rowid DESC LIMIT ?1
                 )",
                [max_entries as i64],
            )
            .map_err(|e| AppError::io(e.to_string()))?;
        Ok(())
    }

    /// Load the most recent `limit` terminal tasks, skipping `offset` rows.
    /// Used by the UI for paginated history. `limit` defaults to 100 in the
    /// command layer if omitted.
    pub fn load_recent(&self, limit: u32, offset: u32) -> Result<Vec<ConversionTask>, AppError> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| AppError::internal("task history database mutex poisoned"))?;
        let mut statement = connection
            .prepare(
                "SELECT task_id, input_path, output_path, output_paths, status,
                        error, created_at, started_at, finished_at, duration_ms, output_size_bytes
                 FROM conversion_task_history
                 ORDER BY rowid DESC
                 LIMIT ?1 OFFSET ?2",
            )
            .map_err(|e| AppError::io(e.to_string()))?;
        let rows = statement
            .query_map([limit as i64, offset as i64], row_to_task)
            .map_err(|e| AppError::io(e.to_string()))?;
        rows.map(|row| row.map_err(|e| AppError::io(e.to_string())))
            .collect()
    }

    /// Load the most recent `limit` terminal tasks. This is the production
    /// read path: it is parameterized, ordered by rowid DESC, and capped so
    /// a long-lived app never pulls an unbounded history into memory.
    pub fn load_recent_limit(&self, limit: usize) -> Result<Vec<ConversionTask>, AppError> {
        self.load_recent(limit as u32, 0)
    }

    /// Load terminal history in newest-first order, capped at `limit`.
    ///
    /// A `limit` of `None` loads everything. Callers wanting the most
    /// recent entries should pass `Some(n)`; the command layer defaults
    /// to a small limit so the UI doesn't pull thousands of rows on
    /// startup.
    ///
    /// Kept for tests and special-case full exports. Production UI code
    /// should use [`load_recent_limit`](Self::load_recent_limit).
    pub fn load_all(&self, limit: Option<u32>) -> Result<Vec<ConversionTask>, AppError> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| AppError::internal("task history database mutex poisoned"))?;
        let sql = match limit {
            Some(_) => {
                "SELECT task_id, input_path, output_path, output_paths, status,
                        error, created_at, started_at, finished_at, duration_ms, output_size_bytes
                 FROM conversion_task_history ORDER BY rowid DESC LIMIT ?1"
            }
            None => {
                "SELECT task_id, input_path, output_path, output_paths, status,
                        error, created_at, started_at, finished_at, duration_ms, output_size_bytes
                 FROM conversion_task_history ORDER BY rowid DESC"
            }
        };
        let mut statement = connection
            .prepare(sql)
            .map_err(|e| AppError::io(e.to_string()))?;
        let rows = match limit {
            Some(lim) => statement
                .query_map([lim as i64], row_to_task)
                .map_err(|e| AppError::io(e.to_string()))?,
            None => statement
                .query_map([], row_to_task)
                .map_err(|e| AppError::io(e.to_string()))?,
        };
        rows.map(|row| row.map_err(|e| AppError::io(e.to_string())))
            .collect()
    }

    pub fn load(&self, task_id: &str) -> Result<Option<ConversionTask>, AppError> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| AppError::internal("task history database mutex poisoned"))?;
        connection
            .query_row(
                "SELECT task_id, input_path, output_path, output_paths, status,
                        error, created_at, started_at, finished_at, duration_ms, output_size_bytes
                 FROM conversion_task_history WHERE task_id = ?1",
                [task_id],
                row_to_task,
            )
            .optional()
            .map_err(|e| AppError::io(e.to_string()))
    }

    /// Count of rows currently in the table. Used by tests and by any
    /// future "clear history" UI that wants to show a size.
    pub fn count(&self) -> Result<u64, AppError> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| AppError::internal("task history database mutex poisoned"))?;
        let count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM conversion_task_history",
                [],
                |row| row.get(0),
            )
            .map_err(|e| AppError::io(e.to_string()))?;
        Ok(count.max(0) as u64)
    }

    /// Delete all history rows. Used by the Settings "clear history" action.
    pub fn clear(&self) -> Result<(), AppError> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| AppError::internal("task history database mutex poisoned"))?;
        connection
            .execute("DELETE FROM conversion_task_history", [])
            .map_err(|e| AppError::io(e.to_string()))?;
        Ok(())
    }
}

fn status_name(status: TaskStatus) -> &'static str {
    match status {
        TaskStatus::Success => "success",
        TaskStatus::Failed => "failed",
        TaskStatus::Cancelled => "cancelled",
        _ => "unknown",
    }
}

fn parse_status(value: String) -> Result<TaskStatus, rusqlite::Error> {
    match value.as_str() {
        "success" => Ok(TaskStatus::Success),
        "failed" => Ok(TaskStatus::Failed),
        "cancelled" => Ok(TaskStatus::Cancelled),
        _ => Err(rusqlite::Error::InvalidParameterName(format!(
            "unknown task status: {value}"
        ))),
    }
}

fn row_to_task(row: &rusqlite::Row<'_>) -> rusqlite::Result<ConversionTask> {
    let task_id: String = row.get(0)?;
    let input_path: String = row.get(1)?;
    let output_path: Option<String> = row.get(2)?;
    let output_paths_json: String = row.get(3)?;
    let status: TaskStatus = parse_status(row.get(4)?)?;
    let error: Option<String> = row.get(5)?;
    let created_at: i64 = row.get(6)?;
    let started_at: Option<i64> = row.get(7)?;
    let finished_at: Option<i64> = row.get(8)?;
    let duration_ms: Option<i64> = row.get(9)?;
    let output_size_bytes: Option<i64> = row.get(10)?;
    let output_paths: Vec<String> = serde_json::from_str(&output_paths_json)
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(
            3,
            rusqlite::types::Type::Text,
            Box::new(e),
        ))?;

    let input_name = PathBuf::from(&input_path)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| input_path.clone());
    let output_format = output_path
        .as_deref()
        .and_then(|path| Path::new(path).extension())
        .and_then(|ext| ext.to_str())
        .and_then(crate::conversion::formats::FileFormat::from_ext)
        .unwrap_or(crate::conversion::formats::FileFormat::Png);

    Ok(ConversionTask {
        id: task_id,
        input_path: input_path.clone(),
        input_name,
        input_format: crate::conversion::formats::FileFormat::from_ext(
            Path::new(&input_path)
                .extension()
                .and_then(|ext| ext.to_str())
                .unwrap_or("png"),
        )
        .unwrap_or(crate::conversion::formats::FileFormat::Png),
        output_format,
        output_path,
        output_paths,
        status,
        progress: if status == TaskStatus::Success { 1.0 } else { 0.0 },
        error,
        created_at: created_at.max(0) as u64,
        started_at: started_at.map(|v| v.max(0) as u64),
        finished_at: finished_at.map(|v| v.max(0) as u64),
        page_range: None,
        quality: None,
        output_directory: None,
        output_size_bytes: output_size_bytes.map(|v| v.max(0) as u64),
        duration_ms: duration_ms.map(|v| v.max(0) as u64),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conversion::formats::FileFormat;

    fn task(status: TaskStatus) -> ConversionTask {
        let mut task = ConversionTask::new(
            "/tmp/input.png".to_string(),
            FileFormat::Png,
            FileFormat::Jpg,
        );
        task.output_path = Some("/tmp/output.jpg".to_string());
        task.output_paths = vec!["/tmp/output.jpg".to_string()];
        task.output_size_bytes = Some(1234);
        task.duration_ms = Some(56);
        task.error = (status == TaskStatus::Failed).then(|| "failed".to_string());
        task.set_status(status);
        task
    }

    #[test]
    fn saves_and_loads_terminal_task_metadata() {
        let store = TaskHistoryStore::in_memory().unwrap();
        let original = task(TaskStatus::Success);
        store.save(&original).unwrap();
        let loaded = store.load(&original.id).unwrap().unwrap();
        assert_eq!(loaded.id, original.id);
        assert_eq!(loaded.status, TaskStatus::Success);
        assert_eq!(loaded.output_path, original.output_path);
        assert_eq!(loaded.output_paths, original.output_paths);
        assert_eq!(loaded.output_size_bytes, Some(1234));
        assert_eq!(loaded.duration_ms, Some(56));
    }

    #[test]
    fn saves_failed_and_cancelled_tasks() {
        let store = TaskHistoryStore::in_memory().unwrap();
        let failed = task(TaskStatus::Failed);
        let cancelled = task(TaskStatus::Cancelled);
        store.save(&failed).unwrap();
        store.save(&cancelled).unwrap();
        let all = store.load_all(None).unwrap();
        assert_eq!(all.len(), 2);
        assert!(all.iter().any(|t| t.status == TaskStatus::Failed));
        assert!(all.iter().any(|t| t.status == TaskStatus::Cancelled));
    }

    #[test]
    fn ignores_non_terminal_tasks() {
        let store = TaskHistoryStore::in_memory().unwrap();
        let pending = task(TaskStatus::Pending);
        store.save(&pending).unwrap();
        assert!(store.load_all(None).unwrap().is_empty());
    }

    #[test]
    fn load_all_respects_limit() {
        let store = TaskHistoryStore::in_memory().unwrap();
        for _ in 0..5 {
            let t = task(TaskStatus::Success);
            store.save(&t).unwrap();
        }
        let limited = store.load_all(Some(3)).unwrap();
        assert_eq!(limited.len(), 3);
        let all = store.load_all(None).unwrap();
        assert_eq!(all.len(), 5);
    }

    #[test]
    fn load_recent_limit_returns_newest_first() {
        let store = TaskHistoryStore::in_memory().unwrap();
        let mut ids = Vec::new();
        for _ in 0..20 {
            let t = task(TaskStatus::Success);
            ids.push(t.id.clone());
            store.save(&t).unwrap();
        }

        let recent = store.load_recent_limit(5).unwrap();
        assert_eq!(recent.len(), 5);
        assert_eq!(recent[0].id, ids[19]);
        assert_eq!(recent[1].id, ids[18]);
        assert_eq!(recent[2].id, ids[17]);
        assert_eq!(recent[3].id, ids[16]);
        assert_eq!(recent[4].id, ids[15]);
    }

    #[test]
    fn schema_version_is_initialized() {
        let store = TaskHistoryStore::in_memory().unwrap();
        let connection = store
            .connection
            .lock()
            .unwrap();
        let version: i64 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 1);
    }

    #[test]
    fn persist_terminal_upserts_terminal_tasks() {
        let store = TaskHistoryStore::in_memory().unwrap();
        let t = task(TaskStatus::Success);

        store.persist_terminal(&t).unwrap();
        assert_eq!(store.count().unwrap(), 1);

        // Second call overwrites the same row (no dedup at this layer).
        store.persist_terminal(&t).unwrap();
        assert_eq!(store.count().unwrap(), 1);
    }

    #[test]
    fn load_recent_paginates_results() {
        let store = TaskHistoryStore::in_memory().unwrap();
        let mut ids = Vec::new();
        for _ in 0..10 {
            let t = task(TaskStatus::Success);
            ids.push(t.id.clone());
            store.save(&t).unwrap();
        }

        // First page: 3 most recent.
        let page1 = store.load_recent(3, 0).unwrap();
        assert_eq!(page1.len(), 3);
        assert_eq!(page1[0].id, ids[9]);
        assert_eq!(page1[1].id, ids[8]);
        assert_eq!(page1[2].id, ids[7]);

        // Second page: next 3.
        let page2 = store.load_recent(3, 3).unwrap();
        assert_eq!(page2.len(), 3);
        assert_eq!(page2[0].id, ids[6]);

        // Offset beyond the end returns empty.
        let page_out = store.load_recent(3, 20).unwrap();
        assert!(page_out.is_empty());
    }

    #[test]
    fn started_at_is_persisted_and_loaded() {
        let store = TaskHistoryStore::in_memory().unwrap();
        let mut t = task(TaskStatus::Success);
        t.set_status(TaskStatus::Running);
        // Now started_at is Some; transition to terminal.
        t.set_status(TaskStatus::Success);
        store.save(&t).unwrap();
        let loaded = store.load(&t.id).unwrap().unwrap();
        assert!(loaded.started_at.is_some());
        assert_eq!(loaded.started_at, t.started_at);
    }

    #[test]
    fn prune_removes_oldest_entries() {
        let store = TaskHistoryStore::in_memory().unwrap();
        let mut ids = Vec::new();
        for _ in 0..10 {
            let t = task(TaskStatus::Success);
            ids.push(t.id.clone());
            store.save(&t).unwrap();
        }
        assert_eq!(store.count().unwrap(), 10);

        store.prune(5).unwrap();
        assert_eq!(store.count().unwrap(), 5);

        // The 5 most recent (highest rowid) must survive.
        let recent = store.load_recent_limit(10).unwrap();
        let recent_ids: Vec<String> = recent.iter().map(|t| t.id.clone()).collect();
        for id in &ids[5..] {
            assert!(recent_ids.contains(id), "expected {} to survive prune", id);
        }
        for id in &ids[..5] {
            assert!(!recent_ids.contains(id), "expected {} to be pruned", id);
        }
    }

    #[test]
    fn prune_with_max_larger_than_table_is_noop() {
        let store = TaskHistoryStore::in_memory().unwrap();
        for _ in 0..3 {
            store.save(&task(TaskStatus::Success)).unwrap();
        }
        store.prune(100).unwrap();
        assert_eq!(store.count().unwrap(), 3);
    }
}
