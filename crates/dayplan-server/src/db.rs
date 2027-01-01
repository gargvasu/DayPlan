//! SQLite-first persistence for DayPlan built on `foundry_auth::SharedDb`.
//!
//! Domain invariants, validation, read-time carry-forward, and `sort_key` ordering are delegated
//! to `dayplan-core` inside serialized SQLite transactions (`BEGIN IMMEDIATE`).

use std::str::FromStr;

use dayplan_core::{
    Command, CoreError, Date, Document, HistoryPage, Outcome, Plan, SCHEMA_VERSION, Settings, Task,
    TimeZone, Timestamp, history as core_history, parse_timezone, plan as core_plan,
};
use foundry_auth::{ActorKind, AuthError, Migration, NewAuditEvent, SharedDb, audit, now_unix_ms};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};

/// Checksummed domain migrations registered under namespace `"dayplan"`.
pub const DOMAIN_MIGRATIONS: &[Migration] = &[Migration {
    version: 1,
    name: "dayplan_planner_init",
    sql: r#"
CREATE TABLE IF NOT EXISTS tasks (
    id TEXT PRIMARY KEY CHECK (length(id) BETWEEN 1 AND 64),
    title TEXT NOT NULL CHECK (length(trim(title)) BETWEEN 1 AND 200),
    notes TEXT CHECK (notes IS NULL OR length(notes) <= 4000),
    original_scheduled_date TEXT NOT NULL CHECK (length(original_scheduled_date) = 10),
    scheduled_date TEXT NOT NULL CHECK (length(scheduled_date) = 10),
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    completed_at_ms INTEGER,
    sort_key INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_tasks_pending
    ON tasks(completed_at_ms, scheduled_date, sort_key);

CREATE INDEX IF NOT EXISTS idx_tasks_completed
    ON tasks(completed_at_ms DESC)
    WHERE completed_at_ms IS NOT NULL;

CREATE TABLE IF NOT EXISTS planner_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    timezone TEXT NOT NULL DEFAULT 'UTC',
    default_horizon_days INTEGER NOT NULL DEFAULT 7 CHECK (default_horizon_days BETWEEN 1 AND 366),
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision >= 0),
    updated_at_ms INTEGER NOT NULL
);
"#,
}];

/// Error returned by [`PlannerStore`].
#[derive(Debug)]
pub enum StoreError {
    Core(CoreError),
    Db(String),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Core(e) => write!(f, "{e}"),
            Self::Db(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<CoreError> for StoreError {
    fn from(value: CoreError) -> Self {
        Self::Core(value)
    }
}

impl From<AuthError> for StoreError {
    fn from(value: AuthError) -> Self {
        Self::Db(value.to_string())
    }
}

/// Authoritative SQLite-backed planner store.
#[derive(Clone)]
pub struct PlannerStore {
    db: SharedDb,
    default_timezone: String,
}

impl PlannerStore {
    /// Creates a store over an already-opened [`SharedDb`] and runs domain migrations.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] if migration or initial settings creation fails.
    pub fn init(db: SharedDb, default_timezone: impl Into<String>) -> Result<Self, StoreError> {
        let tz = default_timezone.into();
        if parse_timezone(&tz).is_err() {
            return Err(StoreError::Core(CoreError::Validation("unknown time zone")));
        }
        db.migrate("dayplan", DOMAIN_MIGRATIONS)?;
        let now_ms = i64_ms(now_unix_ms());
        let tz_clone = tz.clone();
        db.with_conn(move |conn| {
            conn.execute(
                "INSERT OR IGNORE INTO planner_settings (id, timezone, default_horizon_days, revision, updated_at_ms)
                 VALUES (1, ?1, 7, 0, ?2)",
                params![tz_clone, now_ms],
            )
            .map_err(|e| AuthError::Store(format!("init planner_settings: {e}")))?;
            Ok(())
        })?;
        Ok(Self {
            db,
            default_timezone: tz,
        })
    }

    #[must_use]
    pub fn db(&self) -> &SharedDb {
        &self.db
    }

    #[must_use]
    pub fn default_timezone(&self) -> &str {
        &self.default_timezone
    }

    /// Reads current planner settings.
    pub async fn settings(&self) -> Result<(Settings, u64), StoreError> {
        self.db
            .run_async(|conn| load_settings(conn))
            .await
            .map_err(StoreError::from)
    }

    /// Updates planner settings atomically with an audit event.
    pub async fn update_settings(
        &self,
        timezone: String,
        default_horizon_days: u32,
        actor_kind: ActorKind,
        actor_id: String,
    ) -> Result<Settings, StoreError> {
        let candidate = Settings {
            schema_version: SCHEMA_VERSION,
            timezone,
            default_horizon_days,
        };
        candidate.validate()?;
        let now = now_unix_ms();
        self.db
            .run_async(move |conn| {
                let tx = conn
                    .transaction_with_behavior(TransactionBehavior::Immediate)
                    .map_err(|e| AuthError::Store(format!("begin tx: {e}")))?;
                tx.execute(
                    "UPDATE planner_settings
                     SET timezone = ?1, default_horizon_days = ?2, updated_at_ms = ?3
                     WHERE id = 1",
                    params![
                        candidate.timezone,
                        i64::from(candidate.default_horizon_days),
                        i64_ms(now)
                    ],
                )
                .map_err(|e| AuthError::Store(format!("update settings: {e}")))?;
                audit::record(
                    &tx,
                    &NewAuditEvent {
                        ts_ms: now,
                        actor_kind,
                        actor_id: Some(&actor_id),
                        action: "settings.update",
                        target: Some("planner_settings"),
                        outcome: "ok",
                        request_id: None,
                        detail_json: None,
                    },
                )?;
                tx.commit()
                    .map_err(|e| AuthError::Store(format!("commit settings: {e}")))?;
                Ok(candidate)
            })
            .await
            .map_err(StoreError::from)
    }

    /// Returns the computed plan window with read-time carry-forward applied.
    pub async fn plan(
        &self,
        start: Option<Date>,
        days: Option<u32>,
        now: Timestamp,
    ) -> Result<(u64, String, Plan), StoreError> {
        let res = self
            .db
            .run_async(move |conn| {
                let (settings, revision) = load_settings(conn)?;
                let doc = load_document(conn, revision)?;
                Ok((settings, revision, doc))
            })
            .await?;
        let (settings, revision, doc) = res;
        let tz = parse_timezone(&settings.timezone)?;
        let window_days = days.unwrap_or(settings.default_horizon_days);
        let plan = core_plan(&doc, &tz, now, start, window_days)?;
        Ok((revision, settings.timezone, plan))
    }

    /// Lists raw tasks ordered by `sort_key` ascending (useful for CLI/API).
    pub async fn list_tasks(&self) -> Result<(u64, Vec<Task>), StoreError> {
        self.db
            .run_async(|conn| {
                let (_, revision) = load_settings(conn)?;
                let doc = load_document(conn, revision)?;
                Ok((revision, doc.tasks))
            })
            .await
            .map_err(StoreError::from)
    }

    /// Returns a page of completed tasks, newest first.
    pub async fn history(&self, limit: usize, offset: usize) -> Result<HistoryPage, StoreError> {
        let res = self
            .db
            .run_async(move |conn| {
                let (settings, revision) = load_settings(conn)?;
                let doc = load_document(conn, revision)?;
                Ok((settings, doc))
            })
            .await?;
        let (settings, doc) = res;
        let tz = parse_timezone(&settings.timezone)?;
        core_history(&doc, &tz, Timestamp::now(), limit, offset).map_err(StoreError::from)
    }

    /// Applies a domain [`Command`] inside an immediate SQLite transaction.
    pub async fn apply(
        &self,
        cmd: Command,
        now: Timestamp,
        actor_kind: ActorKind,
        actor_id: String,
    ) -> Result<(u64, Outcome, Option<Task>), StoreError> {
        let now_ms = now_unix_ms();
        let action = command_action(&cmd);
        let outcome = self
            .db
            .run_async(move |conn| {
                let tx = conn
                    .transaction_with_behavior(TransactionBehavior::Immediate)
                    .map_err(|e| AuthError::Store(format!("begin tx: {e}")))?;
                let (_, revision) = load_settings(&tx)?;
                let mut doc = load_document(&tx, revision)?;
                let result = doc.apply(cmd.clone(), now);
                let out = match result {
                    Ok(o) => o,
                    Err(e) => return Ok(Err(e)),
                };
                if out.changed {
                    match &cmd {
                        Command::Create { id, .. } => {
                            if let Some(t) = doc.tasks.iter().find(|t| t.id == *id) {
                                upsert_task(&tx, t)?;
                            }
                        }
                        Command::Edit { id, .. }
                        | Command::Complete { id }
                        | Command::Reopen { id }
                        | Command::Reschedule { id, .. } => {
                            if let Some(t) = doc.tasks.iter().find(|t| t.id == *id) {
                                upsert_task(&tx, t)?;
                            }
                        }
                        Command::Delete { id } => {
                            tx.execute("DELETE FROM tasks WHERE id = ?1", params![id])
                                .map_err(|e| AuthError::Store(format!("delete task: {e}")))?;
                        }
                        Command::Reorder { ids } => {
                            for id in ids {
                                if let Some(t) = doc.tasks.iter().find(|t| t.id == *id) {
                                    tx.execute(
                                        "UPDATE tasks SET sort_key = ?1, updated_at_ms = ?2 WHERE id = ?3",
                                        params![t.sort_key, ts_to_ms(t.updated_at), t.id],
                                    )
                                    .map_err(|e| AuthError::Store(format!("reorder task: {e}")))?;
                                }
                            }
                        }
                    }
                    tx.execute(
                        "UPDATE planner_settings SET revision = ?1, updated_at_ms = ?2 WHERE id = 1",
                        params![i64::try_from(doc.revision).unwrap_or(i64::MAX), i64_ms(now_ms)],
                    )
                    .map_err(|e| AuthError::Store(format!("bump revision: {e}")))?;
                    audit::record(
                        &tx,
                        &NewAuditEvent {
                            ts_ms: now_ms,
                            actor_kind,
                            actor_id: Some(&actor_id),
                            action,
                            target: out.task_id.as_deref(),
                            outcome: "ok",
                            request_id: None,
                            detail_json: None,
                        },
                    )?;
                }
                let updated_task = out
                    .task_id
                    .as_deref()
                    .and_then(|id| doc.tasks.iter().find(|t| t.id == id).cloned());
                tx.commit()
                    .map_err(|e| AuthError::Store(format!("commit task tx: {e}")))?;
                Ok(Ok((doc.revision, out, updated_task)))
            })
            .await?;
        outcome.map_err(StoreError::Core)
    }
}

fn command_action(cmd: &Command) -> &'static str {
    match cmd {
        Command::Create { .. } => "task.create",
        Command::Edit { .. } => "task.edit",
        Command::Delete { .. } => "task.delete",
        Command::Complete { .. } => "task.complete",
        Command::Reopen { .. } => "task.reopen",
        Command::Reschedule { .. } => "task.reschedule",
        Command::Reorder { .. } => "task.reorder",
    }
}

fn load_settings(conn: &Connection) -> Result<(Settings, u64), AuthError> {
    let row: Option<(String, i64, i64)> = conn
        .query_row(
            "SELECT timezone, default_horizon_days, revision FROM planner_settings WHERE id = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|e| AuthError::Store(format!("load settings: {e}")))?;
    match row {
        Some((timezone, horizon, rev)) => Ok((
            Settings {
                schema_version: SCHEMA_VERSION,
                timezone,
                default_horizon_days: u32::try_from(horizon).unwrap_or(7),
            },
            u64::try_from(rev).unwrap_or(0),
        )),
        None => Ok((Settings::new("UTC"), 0)),
    }
}

fn load_document(conn: &Connection, revision: u64) -> Result<Document, AuthError> {
    let mut stmt = conn
        .prepare(
            "SELECT id, title, notes, original_scheduled_date, scheduled_date,
                    created_at_ms, updated_at_ms, completed_at_ms, sort_key
             FROM tasks
             ORDER BY sort_key ASC, id ASC",
        )
        .map_err(|e| AuthError::Store(format!("prepare load tasks: {e}")))?;
    let rows = stmt
        .query_map([], |r| {
            let id: String = r.get(0)?;
            let title: String = r.get(1)?;
            let notes: Option<String> = r.get(2)?;
            let orig_s: String = r.get(3)?;
            let sched_s: String = r.get(4)?;
            let created_ms: i64 = r.get(5)?;
            let updated_ms: i64 = r.get(6)?;
            let completed_ms: Option<i64> = r.get(7)?;
            let sort_key: i64 = r.get(8)?;
            Ok((
                id,
                title,
                notes,
                orig_s,
                sched_s,
                created_ms,
                updated_ms,
                completed_ms,
                sort_key,
            ))
        })
        .map_err(|e| AuthError::Store(format!("query tasks: {e}")))?;

    let mut tasks = Vec::new();
    for row in rows {
        let (id, title, notes, orig_s, sched_s, created_ms, updated_ms, completed_ms, sort_key) =
            row.map_err(|e| AuthError::Store(format!("read task row: {e}")))?;
        let original_scheduled_date = Date::from_str(&orig_s)
            .map_err(|_| AuthError::Store("invalid original_scheduled_date in DB".into()))?;
        let scheduled_date = Date::from_str(&sched_s)
            .map_err(|_| AuthError::Store("invalid scheduled_date in DB".into()))?;
        let created_at = ms_to_ts(created_ms)?;
        let updated_at = ms_to_ts(updated_ms)?;
        let completed_at = completed_ms.map(ms_to_ts).transpose()?;
        tasks.push(Task {
            id,
            title,
            notes,
            original_scheduled_date,
            scheduled_date,
            created_at,
            updated_at,
            completed_at,
            sort_key,
        });
    }
    Ok(Document {
        schema_version: SCHEMA_VERSION,
        revision,
        tasks,
    })
}

fn upsert_task(conn: &Connection, t: &Task) -> Result<(), AuthError> {
    conn.execute(
        "INSERT INTO tasks (
            id, title, notes, original_scheduled_date, scheduled_date,
            created_at_ms, updated_at_ms, completed_at_ms, sort_key
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(id) DO UPDATE SET
            title = excluded.title,
            notes = excluded.notes,
            scheduled_date = excluded.scheduled_date,
            updated_at_ms = excluded.updated_at_ms,
            completed_at_ms = excluded.completed_at_ms,
            sort_key = excluded.sort_key",
        params![
            t.id,
            t.title,
            t.notes,
            t.original_scheduled_date.to_string(),
            t.scheduled_date.to_string(),
            ts_to_ms(t.created_at),
            ts_to_ms(t.updated_at),
            t.completed_at.map(ts_to_ms),
            t.sort_key,
        ],
    )
    .map_err(|e| AuthError::Store(format!("upsert task: {e}")))?;
    Ok(())
}

fn ts_to_ms(ts: Timestamp) -> i64 {
    ts.as_millisecond()
}

fn ms_to_ts(ms: i64) -> Result<Timestamp, AuthError> {
    Timestamp::from_millisecond(ms).map_err(|_| AuthError::Store("timestamp out of range".into()))
}

fn i64_ms(ms: u64) -> i64 {
    i64::try_from(ms).unwrap_or(i64::MAX)
}

/// Resolves a timezone name with fallback to UTC only when unconfigured.
#[must_use]
pub fn resolve_tz(name: &str) -> TimeZone {
    parse_timezone(name).unwrap_or(TimeZone::UTC)
}
