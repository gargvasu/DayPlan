//! Task service: bounded snapshot, single serialized writer, supporting both mutable conditional
//! documents (`local-fs`) and provider-independent immutable revision objects (`webdav`/Nextcloud).
//!
//! Every mutation commits authoritatively before acknowledgement; no unconditional fallback for
//! authoritative state exists anywhere.

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::http::StatusCode;
use byos_storage::{
    AnyStorage, Bytes, ConsistencyMode, ETag, Error as StorageError, ErrorClass, PersistenceMode,
    Precondition, ResilienceConfig, ResilientStorage, RevisionEnvelope, RevisionStore, Storage,
    StoragePath,
};
use dayplan_core::{
    Command, CoreError, Date, Document, HistoryPage, Plan, Settings, TimeZone, Timestamp, history,
    parse_timezone, plan,
};
use tokio::sync::Mutex;

use crate::error::ApiError;

const TASKS: &str = "tasks.json";
const SETTINGS: &str = "settings.json";
const MANIFEST: &str = "manifest.json";
const MANIFEST_BODY: &str = "{\"format\":\"dayplan\",\"version\":1}";
const MAX_ATTEMPTS: usize = 3;
/// Reads reuse a snapshot younger than this; writes always enforce preconditions.
const SNAPSHOT_TTL: Duration = Duration::from_secs(5);

/// Source of "now"; injectable so rollover is testable.
pub type Clock = Arc<dyn Fn() -> Timestamp + Send + Sync>;

/// The real clock.
#[must_use]
pub fn system_clock() -> Clock {
    Arc::new(Timestamp::now)
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct SnapshotPayload {
    schema_version: u32,
    tasks: Document,
    settings: Settings,
}

struct Loaded<T> {
    value: Arc<T>,
    etag: ETag,
    at: Instant,
}

impl<T> Clone for Loaded<T> {
    fn clone(&self) -> Self {
        Self {
            value: Arc::clone(&self.value),
            etag: self.etag.clone(),
            at: self.at,
        }
    }
}

struct LoadedHead {
    envelope: RevisionEnvelope,
    tasks: Arc<Document>,
    settings: Arc<Settings>,
    at: Instant,
}

impl Clone for LoadedHead {
    fn clone(&self) -> Self {
        Self {
            envelope: self.envelope.clone(),
            tasks: Arc::clone(&self.tasks),
            settings: Arc::clone(&self.settings),
            at: self.at,
        }
    }
}

#[derive(Default)]
struct State {
    tasks: Option<Loaded<Document>>,
    settings: Option<Loaded<Settings>>,
    head: Option<LoadedHead>,
    degraded_reads: bool,
    conflict_count: u64,
}

/// Public (authenticated) storage health report. Contains no credentials, URLs or paths.
#[derive(Debug, Clone, serde::Serialize)]
pub struct StorageHealthReport {
    pub provider: &'static str,
    pub persistence_mode: &'static str,
    pub consistency_mode: &'static str,
    pub conditional_guarantee: &'static str,
    pub healthy: bool,
    pub read_only: bool,
    pub status: &'static str,
    pub circuit_state: &'static str,
    pub consecutive_failures: u32,
    pub retry_after_ms: Option<u64>,
    pub last_read_ok_ms: Option<u64>,
    pub last_write_ok_ms: Option<u64>,
    pub last_sync_ok_ms: Option<u64>,
    pub local_revision: Option<u64>,
    pub remote_revision: Option<u64>,
    pub pending_ops: u64,
    pub oldest_pending_age_ms: Option<u64>,
    pub replication_lag_ms: Option<u64>,
    pub conflict_count: u64,
    pub last_backup_at_ms: Option<u64>,
    pub last_error_class: Option<&'static str>,
}

/// Result of a successful mutation.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Mutation {
    pub revision: u64,
}

pub struct TaskService {
    storage: ResilientStorage<AnyStorage>,
    revisions: Option<RevisionStore<ResilientStorage<AnyStorage>>>,
    persistence_mode: PersistenceMode,
    consistency_mode: ConsistencyMode,
    clock: Clock,
    default_timezone: String,
    state: Mutex<State>,
}

fn path(name: &str) -> StoragePath {
    StoragePath::new(name).unwrap_or_else(|_| StoragePath::root())
}

fn new_op_id() -> String {
    let mut buf = [0u8; 16];
    if getrandom::fill(&mut buf).is_err() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        return format!("op-{nanos:032x}");
    }
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(35);
    s.push_str("op-");
    for b in buf {
        s.push(char::from(HEX[usize::from(b >> 4)]));
        s.push(char::from(HEX[usize::from(b & 0x0f)]));
    }
    s
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| u64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

impl TaskService {
    /// Creates the service using mutable conditional documents and default `strict_remote` policy.
    ///
    /// # Errors
    /// Storage failures, an invalid default time zone, or an unreadable/newer existing document.
    pub async fn open(
        storage: AnyStorage,
        clock: Clock,
        default_timezone: &str,
    ) -> Result<Self, ApiError> {
        let scope = storage.capabilities().provider.to_owned();
        Self::open_with_persistence(
            storage,
            clock,
            default_timezone,
            scope,
            PersistenceMode::Mutable,
            ConsistencyMode::StrictRemote,
            ResilienceConfig::default(),
            false,
        )
        .await
    }

    /// Creates the service with explicit consistency policy, capability validation and resilience.
    ///
    /// # Errors
    /// Unsupported capability/mode, invalid config, storage failures, or unreadable documents.
    pub async fn open_with_policy(
        storage: AnyStorage,
        clock: Clock,
        default_timezone: &str,
        scope: impl Into<String>,
        consistency_mode: ConsistencyMode,
        resilience: ResilienceConfig,
        require_verified_conditional: bool,
    ) -> Result<Self, ApiError> {
        Self::open_with_persistence(
            storage,
            clock,
            default_timezone,
            scope,
            PersistenceMode::Mutable,
            consistency_mode,
            resilience,
            require_verified_conditional,
        )
        .await
    }

    /// Creates the service with explicit persistence strategy (`Mutable` or `ImmutableRevisions`).
    ///
    /// Rejects incompatible provider/policy combinations at startup; never silently downgrades.
    ///
    /// # Errors
    /// Unsupported capability/mode, invalid config, storage failures, or corrupt revisions.
    #[allow(clippy::too_many_arguments)]
    pub async fn open_with_persistence(
        storage: AnyStorage,
        clock: Clock,
        default_timezone: &str,
        scope: impl Into<String>,
        persistence_mode: PersistenceMode,
        consistency_mode: ConsistencyMode,
        resilience: ResilienceConfig,
        require_verified_conditional: bool,
    ) -> Result<Self, ApiError> {
        parse_timezone(default_timezone)?;
        storage.capabilities().validate_for_persistence(
            persistence_mode,
            consistency_mode,
            require_verified_conditional,
        )?;
        let resilient = ResilientStorage::new(storage, scope, resilience)?;
        resilient.health_check().await?;
        let revisions = (persistence_mode == PersistenceMode::ImmutableRevisions)
            .then(|| RevisionStore::new(resilient.clone()));
        let service = Self {
            storage: resilient,
            revisions,
            persistence_mode,
            consistency_mode,
            clock,
            default_timezone: default_timezone.to_owned(),
            state: Mutex::new(State::default()),
        };
        match service.persistence_mode {
            PersistenceMode::Mutable => service.init_mutable().await?,
            PersistenceMode::ImmutableRevisions => service.init_immutable().await?,
        }
        Ok(service)
    }

    /// Point-in-time storage health report for observability and the UI status indicator.
    pub async fn storage_health(&self) -> StorageHealthReport {
        let snap = self.storage.health_snapshot();
        let caps = self.storage.capabilities();
        let state = self.state.lock().await;
        let revision = match self.persistence_mode {
            PersistenceMode::Mutable => state.tasks.as_ref().map(|t| t.value.revision),
            PersistenceMode::ImmutableRevisions => state.head.as_ref().map(|h| h.tasks.revision),
        };
        let degraded = state.degraded_reads;
        let conflict_count = state.conflict_count;
        drop(state);

        let guarantee = match self.persistence_mode {
            PersistenceMode::Mutable => caps.conditional_guarantee.as_str(),
            PersistenceMode::ImmutableRevisions => caps.conditional_create_guarantee.as_str(),
        };
        let status = match snap.last_error_class {
            Some(ErrorClass::Unauthorized) => "auth_required",
            Some(ErrorClass::QuotaExceeded) => "quota_exceeded",
            Some(ErrorClass::Forbidden) => "read_only",
            _ if !snap.healthy => "unavailable",
            _ if degraded => "read_only",
            _ => "synced",
        };
        let read_only = degraded || !snap.healthy;
        StorageHealthReport {
            provider: snap.provider,
            persistence_mode: self.persistence_mode.as_str(),
            consistency_mode: self.consistency_mode.as_str(),
            conditional_guarantee: guarantee,
            healthy: snap.healthy && !degraded,
            read_only,
            status,
            circuit_state: snap.circuit_state.as_str(),
            consecutive_failures: snap.consecutive_failures,
            retry_after_ms: snap.retry_after_ms,
            last_read_ok_ms: snap.last_read_ok_ms,
            last_write_ok_ms: snap.last_write_ok_ms,
            last_sync_ok_ms: snap.last_sync_ok_ms,
            local_revision: revision,
            remote_revision: revision,
            pending_ops: 0,
            oldest_pending_age_ms: None,
            replication_lag_ms: None,
            conflict_count,
            last_backup_at_ms: None,
            last_error_class: snap.last_error_class.map(ErrorClass::as_str),
        }
    }

    async fn init_mutable(&self) -> Result<(), ApiError> {
        let create = |name: &'static str, body: Vec<u8>| async move {
            match self
                .storage
                .put(&path(name), Bytes::from(body), Precondition::IfAbsent)
                .await
            {
                Ok(_) | Err(StorageError::PreconditionFailed) => Ok(()),
                Err(e) => Err(ApiError::from(e)),
            }
        };
        create(MANIFEST, MANIFEST_BODY.as_bytes().to_vec()).await?;
        create(SETTINGS, to_json(&Settings::new(&self.default_timezone))?).await?;
        create(TASKS, to_json(&Document::default())?).await?;
        let mut state = self.state.lock().await;
        self.tasks_snapshot(&mut state, true).await?;
        self.settings_snapshot(&mut state, true).await?;
        Ok(())
    }

    async fn init_immutable(&self) -> Result<(), ApiError> {
        let store = self.revision_store()?;
        store.init().await?;
        let mut state = self.state.lock().await;
        match store.discover_latest().await? {
            Some(env) => {
                let loaded = decode_head(env)?;
                let tasks = Arc::clone(&loaded.tasks);
                let settings = Arc::clone(&loaded.settings);
                state.head = Some(loaded);
                drop(state);
                self.write_exports(store, &tasks, &settings).await;
            }
            None => {
                let tasks = Document::default();
                let settings = Settings::new(&self.default_timezone);
                let payload = encode_snapshot(&tasks, &settings)?;
                let env = match store
                    .commit(None, "genesis", &payload, now_epoch_ms())
                    .await
                {
                    Ok(env) => env,
                    // Another instance raced us to genesis: adopt the committed revision 1.
                    Err(StorageError::PreconditionFailed) => store
                        .discover_latest()
                        .await?
                        .ok_or_else(ApiError::internal)?,
                    Err(e) => return Err(e.into()),
                };
                let loaded = decode_head(env)?;
                let tasks = Arc::clone(&loaded.tasks);
                let settings = Arc::clone(&loaded.settings);
                state.head = Some(loaded);
                drop(state);
                self.write_exports(store, &tasks, &settings).await;
            }
        }
        Ok(())
    }

    fn revision_store(&self) -> Result<&RevisionStore<ResilientStorage<AnyStorage>>, ApiError> {
        self.revisions.as_ref().ok_or_else(ApiError::internal)
    }

    async fn write_exports(
        &self,
        store: &RevisionStore<ResilientStorage<AnyStorage>>,
        tasks: &Document,
        settings: &Settings,
    ) {
        if let Ok(bytes) = to_json(tasks)
            && let Err(err) = store.write_export(TASKS, Bytes::from(bytes)).await
        {
            tracing::warn!(
                error_class = err.class().as_str(),
                "best-effort tasks export failed"
            );
        }
        if let Ok(bytes) = to_json(settings)
            && let Err(err) = store.write_export(SETTINGS, Bytes::from(bytes)).await
        {
            tracing::warn!(
                error_class = err.class().as_str(),
                "best-effort settings export failed"
            );
        }
    }

    fn now(&self) -> Timestamp {
        (self.clock)()
    }

    async fn head_snapshot(&self, state: &mut State, force: bool) -> Result<LoadedHead, ApiError> {
        if !force
            && let Some(h) = &state.head
            && h.at.elapsed() < SNAPSHOT_TTL
        {
            return Ok(h.clone());
        }
        let store = self.revision_store()?;
        let env = match store.discover_latest().await {
            Ok(Some(env)) => env,
            Ok(None) => return Err(ApiError::from(CoreError::Corrupt("no revisions found"))),
            Err(err) if !force && is_outage_error(&err) => {
                if let Some(cached) = &state.head {
                    state.degraded_reads = true;
                    return Ok(cached.clone());
                }
                return Err(err.into());
            }
            Err(err) => return Err(err.into()),
        };
        let loaded = decode_head(env)?;
        state.head = Some(loaded.clone());
        state.degraded_reads = false;
        Ok(loaded)
    }

    async fn tasks_snapshot(
        &self,
        state: &mut State,
        force: bool,
    ) -> Result<Loaded<Document>, ApiError> {
        if !force
            && let Some(l) = &state.tasks
            && l.at.elapsed() < SNAPSHOT_TTL
        {
            return Ok(l.clone());
        }
        let object = match self.storage.get(&path(TASKS)).await {
            Ok(obj) => obj,
            Err(err) if !force && is_outage_error(&err) => {
                if let Some(cached) = &state.tasks {
                    state.degraded_reads = true;
                    return Ok(cached.clone());
                }
                return Err(err.into());
            }
            Err(err) => {
                if force {
                    state.tasks = None;
                }
                return Err(err.into());
            }
        };
        let doc: Document = serde_json::from_slice(&object.data).map_err(|_| {
            tracing::error!("tasks.json is not valid JSON for this version");
            ApiError::from(CoreError::Corrupt("tasks.json is unreadable"))
        })?;
        doc.validate_loaded()?;
        let etag = object.meta.etag.ok_or_else(|| {
            ApiError::from(StorageError::Protocol("provider returned no ETag".into()))
        })?;
        let loaded = Loaded {
            value: Arc::new(doc),
            etag,
            at: Instant::now(),
        };
        state.tasks = Some(loaded.clone());
        state.degraded_reads = false;
        Ok(loaded)
    }

    async fn settings_snapshot(
        &self,
        state: &mut State,
        force: bool,
    ) -> Result<Loaded<Settings>, ApiError> {
        if !force
            && let Some(l) = &state.settings
            && l.at.elapsed() < SNAPSHOT_TTL
        {
            return Ok(l.clone());
        }
        let object = match self.storage.get(&path(SETTINGS)).await {
            Ok(obj) => obj,
            Err(err) if !force && is_outage_error(&err) => {
                if let Some(cached) = &state.settings {
                    state.degraded_reads = true;
                    return Ok(cached.clone());
                }
                return Err(err.into());
            }
            Err(err) => {
                if force {
                    state.settings = None;
                }
                return Err(err.into());
            }
        };
        let settings: Settings = serde_json::from_slice(&object.data)
            .map_err(|_| ApiError::from(CoreError::Corrupt("settings.json is unreadable")))?;
        settings.validate()?;
        let etag = object.meta.etag.ok_or_else(|| {
            ApiError::from(StorageError::Protocol("provider returned no ETag".into()))
        })?;
        let loaded = Loaded {
            value: Arc::new(settings),
            etag,
            at: Instant::now(),
        };
        state.settings = Some(loaded.clone());
        Ok(loaded)
    }

    /// Current settings.
    ///
    /// # Errors
    /// Storage or format failures.
    pub async fn settings(&self) -> Result<Settings, ApiError> {
        let mut state = self.state.lock().await;
        match self.persistence_mode {
            PersistenceMode::Mutable => {
                Ok((*self.settings_snapshot(&mut state, false).await?.value).clone())
            }
            PersistenceMode::ImmutableRevisions => {
                Ok((*self.head_snapshot(&mut state, false).await?.settings).clone())
            }
        }
    }

    /// Replaces the user-editable settings (conditional write; bounded retries on conflict).
    ///
    /// # Errors
    /// Validation or storage failures.
    pub async fn update_settings(
        &self,
        timezone: String,
        default_horizon_days: u32,
    ) -> Result<Settings, ApiError> {
        let new = Settings {
            schema_version: dayplan_core::SCHEMA_VERSION,
            timezone,
            default_horizon_days,
        };
        new.validate()?;
        match self.persistence_mode {
            PersistenceMode::Mutable => self.update_settings_mutable(new).await,
            PersistenceMode::ImmutableRevisions => self.update_settings_immutable(new).await,
        }
    }

    async fn update_settings_mutable(&self, new: Settings) -> Result<Settings, ApiError> {
        let body = Bytes::from(to_json(&new)?);
        let mut state = self.state.lock().await;
        for attempt in 0..MAX_ATTEMPTS {
            let current = self.settings_snapshot(&mut state, attempt > 0).await?;
            match self
                .storage
                .put(
                    &path(SETTINGS),
                    body.clone(),
                    Precondition::IfMatch(current.etag),
                )
                .await
            {
                Ok(_) => {
                    state.settings = None;
                    return Ok(new);
                }
                Err(StorageError::PreconditionFailed) => {
                    state.conflict_count = state.conflict_count.saturating_add(1);
                }
                Err(e) => {
                    state.settings = None;
                    return Err(e.into());
                }
            }
        }
        Err(conflict_exhausted())
    }

    async fn update_settings_immutable(&self, new: Settings) -> Result<Settings, ApiError> {
        let store = self.revision_store()?;
        let op_id = new_op_id();
        let mut state = self.state.lock().await;
        for attempt in 0..MAX_ATTEMPTS {
            let head = self.head_snapshot(&mut state, attempt > 0).await?;
            let payload = encode_snapshot(&head.tasks, &new)?;
            match store
                .commit(Some(&head.envelope), &op_id, &payload, now_epoch_ms())
                .await
            {
                Ok(env) => {
                    let loaded = decode_head(env)?;
                    let tasks = Arc::clone(&loaded.tasks);
                    let settings = Arc::clone(&loaded.settings);
                    state.head = Some(loaded);
                    state.degraded_reads = false;
                    drop(state);
                    self.write_exports(store, &tasks, &settings).await;
                    return Ok(new);
                }
                Err(StorageError::PreconditionFailed) => {
                    state.conflict_count = state.conflict_count.saturating_add(1);
                }
                Err(e) => return Err(e.into()),
            }
        }
        Err(conflict_exhausted())
    }

    async fn current_docs(
        &self,
        state: &mut State,
    ) -> Result<(String, TimeZone, Arc<Document>), ApiError> {
        match self.persistence_mode {
            PersistenceMode::Mutable => {
                let settings = self.settings_snapshot(state, false).await?;
                let tz = parse_timezone(&settings.value.timezone)?;
                let snap = self.tasks_snapshot(state, false).await?;
                Ok((settings.value.timezone.clone(), tz, snap.value))
            }
            PersistenceMode::ImmutableRevisions => {
                let head = self.head_snapshot(state, false).await?;
                let tz = parse_timezone(&head.settings.timezone)?;
                Ok((head.settings.timezone.clone(), tz, head.tasks))
            }
        }
    }

    /// The plan window. `start` defaults to today in the configured zone.
    ///
    /// # Errors
    /// Validation and storage failures.
    pub async fn plan(
        &self,
        start: Option<Date>,
        days: u32,
    ) -> Result<(u64, String, Plan), ApiError> {
        let mut state = self.state.lock().await;
        let (name, tz, doc) = self.current_docs(&mut state).await?;
        drop(state);
        let plan = plan(&doc, &tz, self.now(), start, days)?;
        Ok((doc.revision, name, plan))
    }

    /// Completed-task history, newest first.
    ///
    /// # Errors
    /// Validation and storage failures.
    pub async fn history(&self, limit: usize, offset: usize) -> Result<HistoryPage, ApiError> {
        let mut state = self.state.lock().await;
        let (_, tz, doc) = self.current_docs(&mut state).await?;
        drop(state);
        Ok(history(&doc, &tz, self.now(), limit, offset)?)
    }

    /// Applies a command and persists it; returns only after authoritative persistence succeeded.
    ///
    /// # Errors
    /// Domain errors, storage failures, or `outcome_unknown` if the write could not be confirmed.
    pub async fn mutate(&self, cmd: Command) -> Result<Mutation, ApiError> {
        match self.persistence_mode {
            PersistenceMode::Mutable => self.mutate_mutable(cmd).await,
            PersistenceMode::ImmutableRevisions => self.mutate_immutable(cmd).await,
        }
    }

    async fn mutate_immutable(&self, cmd: Command) -> Result<Mutation, ApiError> {
        let store = self.revision_store()?;
        let op_id = new_op_id();
        let mut state = self.state.lock().await;
        for attempt in 0..MAX_ATTEMPTS {
            let head = self.head_snapshot(&mut state, attempt > 0).await?;
            let mut doc = (*head.tasks).clone();
            let outcome = doc.apply(cmd.clone(), self.now())?;
            if !outcome.changed {
                return Ok(Mutation {
                    revision: doc.revision,
                });
            }
            let payload = encode_snapshot(&doc, &head.settings)?;
            match store
                .commit(Some(&head.envelope), &op_id, &payload, now_epoch_ms())
                .await
            {
                Ok(env) => {
                    let loaded = decode_head(env)?;
                    let revision = loaded.tasks.revision;
                    let tasks = Arc::clone(&loaded.tasks);
                    let settings = Arc::clone(&loaded.settings);
                    state.head = Some(loaded);
                    state.degraded_reads = false;
                    drop(state);
                    self.write_exports(store, &tasks, &settings).await;
                    return Ok(Mutation { revision });
                }
                Err(StorageError::PreconditionFailed) => {
                    state.conflict_count = state.conflict_count.saturating_add(1);
                }
                Err(e) => return Err(e.into()),
            }
        }
        Err(conflict_exhausted())
    }

    async fn mutate_mutable(&self, cmd: Command) -> Result<Mutation, ApiError> {
        let mut state = self.state.lock().await;
        let mut force = false;
        for _ in 0..MAX_ATTEMPTS {
            match self.try_mutate(&mut state, &cmd, force, false).await? {
                Attempt::Done(m) => return Ok(m),
                Attempt::Stale => force = true,
                Attempt::Ambiguous(e) => return self.recover(&mut state, &cmd, e).await,
            }
        }
        Err(conflict_exhausted())
    }

    /// After an ambiguous write in mutable mode: reload, then re-apply the idempotent command once.
    async fn recover(
        &self,
        state: &mut State,
        cmd: &Command,
        original: StorageError,
    ) -> Result<Mutation, ApiError> {
        tracing::warn!(error = %original, "ambiguous write; reloading to decide");
        match self.try_mutate(state, cmd, true, true).await {
            Ok(Attempt::Done(m)) => Ok(m),
            Ok(Attempt::Stale | Attempt::Ambiguous(_)) | Err(_) => Err(ApiError::from(original)),
        }
    }

    async fn try_mutate(
        &self,
        state: &mut State,
        cmd: &Command,
        force_reload: bool,
        recovering: bool,
    ) -> Result<Attempt, ApiError> {
        let snap = self.tasks_snapshot(state, force_reload).await?;
        let mut doc = (*snap.value).clone();
        let outcome = match doc.apply(cmd.clone(), self.now()) {
            Ok(o) => o,
            Err(CoreError::NotFound) if recovering && matches!(cmd, Command::Delete { .. }) => {
                return Ok(Attempt::Done(Mutation {
                    revision: doc.revision,
                }));
            }
            Err(e) => return Err(e.into()),
        };
        if !outcome.changed {
            return Ok(Attempt::Done(Mutation {
                revision: doc.revision,
            }));
        }
        let body = Bytes::from(to_json(&doc)?);
        match self
            .storage
            .put(&path(TASKS), body, Precondition::IfMatch(snap.etag))
            .await
        {
            Ok(meta) => {
                let revision = doc.revision;
                state.tasks = meta.etag.map(|etag| Loaded {
                    value: Arc::new(doc),
                    etag,
                    at: Instant::now(),
                });
                Ok(Attempt::Done(Mutation { revision }))
            }
            Err(StorageError::PreconditionFailed) => {
                state.conflict_count = state.conflict_count.saturating_add(1);
                state.tasks = None;
                Ok(Attempt::Stale)
            }
            Err(e) if e.is_ambiguous() => {
                state.tasks = None;
                Ok(Attempt::Ambiguous(e))
            }
            Err(e) => {
                state.tasks = None;
                Err(e.into())
            }
        }
    }
}

enum Attempt {
    Done(Mutation),
    Stale,
    Ambiguous(StorageError),
}

fn encode_snapshot(tasks: &Document, settings: &Settings) -> Result<String, ApiError> {
    let payload = SnapshotPayload {
        schema_version: dayplan_core::SCHEMA_VERSION,
        tasks: tasks.clone(),
        settings: settings.clone(),
    };
    serde_json::to_string(&payload).map_err(|_| ApiError::internal())
}

fn decode_head(envelope: RevisionEnvelope) -> Result<LoadedHead, ApiError> {
    let payload: SnapshotPayload = serde_json::from_str(&envelope.payload).map_err(|_| {
        tracing::error!("revision payload is not valid JSON for this version");
        ApiError::from(CoreError::Corrupt("revision snapshot is unreadable"))
    })?;
    if payload.schema_version != dayplan_core::SCHEMA_VERSION {
        return Err(ApiError::from(CoreError::UnsupportedVersion(
            payload.schema_version,
        )));
    }
    payload.tasks.validate_loaded()?;
    payload.settings.validate()?;
    Ok(LoadedHead {
        envelope,
        tasks: Arc::new(payload.tasks),
        settings: Arc::new(payload.settings),
        at: Instant::now(),
    })
}

fn to_json<T: serde::Serialize>(value: &T) -> Result<Vec<u8>, ApiError> {
    serde_json::to_vec(value).map_err(|_| ApiError::internal())
}

fn is_outage_error(err: &StorageError) -> bool {
    matches!(
        err,
        StorageError::Unavailable(_)
            | StorageError::CircuitOpen { .. }
            | StorageError::RateLimited { .. }
    )
}

fn conflict_exhausted() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        "conflict",
        "the data changed repeatedly while saving; try again",
    )
}
