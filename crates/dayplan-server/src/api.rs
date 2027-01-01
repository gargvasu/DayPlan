//! Versioned DayPlan planner API mounted under `/api/v1`.
//!
//! Authorization is enforced centrally via FoundryKit's [`AuthPolicy`] + [`require_policy`].
//! Browser owner sessions have full owner access; Bearer API keys and CLI credentials are
//! strictly checked against least-privilege scopes (`tasks:read`, `tasks:write`,
//! `settings:read`, `settings:write`). Mixed Cookie+Bearer auth returns `400 ambiguous_auth`
//! on all HTTP methods including GET/HEAD.

use std::str::FromStr;

use axum::extract::{DefaultBodyLimit, Extension, Path, Query, State};
use axum::http::StatusCode;
use axum::middleware::from_fn_with_state;
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use dayplan_core::{Command, Date, HistoryPage, MAX_HORIZON_DAYS, Plan, Settings, Timestamp};
use foundry_auth::{ActorKind, CredentialKind, VerifiedCredential};
use foundry_server::auth_routes::AuthShared;
use foundry_server::error::ApiError;
use foundry_server::security::{AuthPolicy, require_policy};
use serde::{Deserialize, Serialize};
use utoipa::{OpenApi, ToSchema};

use crate::db::PlannerStore;
use crate::error::map_store_error;

const MAX_BODY: usize = 64 * 1024;

pub const SCOPE_TASKS_READ: &str = "tasks:read";
pub const SCOPE_TASKS_WRITE: &str = "tasks:write";
pub const SCOPE_SETTINGS_READ: &str = "settings:read";
pub const SCOPE_SETTINGS_WRITE: &str = "settings:write";

#[derive(Clone)]
pub struct AppState {
    pub store: PlannerStore,
}

/// Builds the authenticated `/api/v1` planner router with centralized [`AuthPolicy`] route groups.
pub fn router(store: PlannerStore, auth_shared: AuthShared) -> Router {
    let state = AppState { store };

    let tasks_read = Router::new()
        .route("/plan", get(get_plan))
        .route("/history", get(get_history))
        .route("/tasks", get(list_tasks))
        .layer(from_fn_with_state(
            (
                auth_shared.clone(),
                AuthPolicy::require_scopes(&[SCOPE_TASKS_READ]),
            ),
            require_policy,
        ));

    let tasks_write = Router::new()
        .route("/tasks", post(create_task))
        .route("/tasks/{id}", patch(edit_task).delete(delete_task))
        .route("/tasks/{id}/complete", post(complete_task))
        .route("/tasks/{id}/reopen", post(reopen_task))
        .route("/tasks/{id}/reschedule", post(reschedule_task))
        .route("/reorder", post(reorder_tasks))
        .layer(from_fn_with_state(
            (
                auth_shared.clone(),
                AuthPolicy::require_scopes(&[SCOPE_TASKS_WRITE]),
            ),
            require_policy,
        ));

    let settings_read =
        Router::new()
            .route("/settings", get(get_settings))
            .layer(from_fn_with_state(
                (
                    auth_shared.clone(),
                    AuthPolicy::require_scopes(&[SCOPE_SETTINGS_READ]),
                ),
                require_policy,
            ));

    let settings_write = Router::new()
        .route("/settings", axum::routing::put(put_settings))
        .layer(from_fn_with_state(
            (
                auth_shared,
                AuthPolicy::require_scopes(&[SCOPE_SETTINGS_WRITE]),
            ),
            require_policy,
        ));

    Router::new()
        .merge(tasks_read)
        .merge(tasks_write)
        .merge(settings_read)
        .merge(settings_write)
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .with_state(state)
}

fn actor_from_cred(cred: Option<&VerifiedCredential>) -> (ActorKind, String) {
    match cred {
        None => (ActorKind::Browser, "owner".to_owned()),
        Some(c) => {
            let kind = match c.kind {
                CredentialKind::ApiKey => ActorKind::ApiKey,
                CredentialKind::Cli => ActorKind::Cli,
            };
            (kind, c.id.clone())
        }
    }
}

fn parse_date(s: &str) -> Result<Date, ApiError> {
    Date::from_str(s).map_err(|_| ApiError::bad_request("dates must look like YYYY-MM-DD"))
}

#[derive(Deserialize)]
struct PlanQuery {
    start: Option<String>,
    days: Option<u32>,
}

#[derive(Serialize)]
struct PlanResponse {
    revision: u64,
    timezone: String,
    #[serde(flatten)]
    plan: Plan,
}

#[derive(Deserialize)]
struct HistoryQuery {
    limit: Option<usize>,
    offset: Option<usize>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SettingsBody {
    pub timezone: String,
    pub default_horizon_days: u32,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateTaskBody {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub notes: Option<String>,
    pub date: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct EditTaskBody {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RescheduleBody {
    pub date: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ReorderBody {
    pub ids: Vec<String>,
}

#[derive(Serialize, ToSchema)]
pub struct MutationResponse {
    pub revision: u64,
    pub changed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
}

#[derive(Serialize)]
struct TasksListResponse {
    revision: u64,
    tasks: Vec<dayplan_core::Task>,
}

async fn get_plan(
    State(state): State<AppState>,
    Query(q): Query<PlanQuery>,
) -> Result<Json<PlanResponse>, ApiError> {
    let start = q.start.as_deref().map(parse_date).transpose()?;
    let (revision, timezone, plan) = state
        .store
        .plan(start, q.days, Timestamp::now())
        .await
        .map_err(map_store_error)?;
    Ok(Json(PlanResponse {
        revision,
        timezone,
        plan,
    }))
}

async fn get_history(
    State(state): State<AppState>,
    Query(q): Query<HistoryQuery>,
) -> Result<Json<HistoryPage>, ApiError> {
    let page = state
        .store
        .history(q.limit.unwrap_or(50), q.offset.unwrap_or(0))
        .await
        .map_err(map_store_error)?;
    Ok(Json(page))
}

async fn get_settings(State(state): State<AppState>) -> Result<Json<Settings>, ApiError> {
    let (settings, _) = state.store.settings().await.map_err(map_store_error)?;
    Ok(Json(settings))
}

async fn put_settings(
    State(state): State<AppState>,
    cred: Option<Extension<VerifiedCredential>>,
    Json(body): Json<SettingsBody>,
) -> Result<Json<Settings>, ApiError> {
    if body.default_horizon_days == 0 || body.default_horizon_days > MAX_HORIZON_DAYS {
        return Err(ApiError::bad_request("default horizon must be 1-366 days"));
    }
    let (actor_kind, actor_id) = actor_from_cred(cred.as_ref().map(|e| &e.0));
    let updated = state
        .store
        .update_settings(
            body.timezone,
            body.default_horizon_days,
            actor_kind,
            actor_id,
        )
        .await
        .map_err(map_store_error)?;
    Ok(Json(updated))
}

async fn list_tasks(State(state): State<AppState>) -> Result<Json<TasksListResponse>, ApiError> {
    let (revision, tasks) = state.store.list_tasks().await.map_err(map_store_error)?;
    Ok(Json(TasksListResponse { revision, tasks }))
}

async fn create_task(
    State(state): State<AppState>,
    cred: Option<Extension<VerifiedCredential>>,
    Json(body): Json<CreateTaskBody>,
) -> Result<(StatusCode, Json<MutationResponse>), ApiError> {
    let date = parse_date(&body.date)?;
    let (actor_kind, actor_id) = actor_from_cred(cred.as_ref().map(|e| &e.0));
    let (revision, outcome, _) = state
        .store
        .apply(
            Command::Create {
                id: body.id,
                title: body.title,
                notes: body.notes,
                date,
            },
            Timestamp::now(),
            actor_kind,
            actor_id,
        )
        .await
        .map_err(map_store_error)?;
    let status = if outcome.changed {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((
        status,
        Json(MutationResponse {
            revision,
            changed: outcome.changed,
            task_id: outcome.task_id,
        }),
    ))
}

async fn edit_task(
    State(state): State<AppState>,
    cred: Option<Extension<VerifiedCredential>>,
    Path(id): Path<String>,
    Json(body): Json<EditTaskBody>,
) -> Result<Json<MutationResponse>, ApiError> {
    let (actor_kind, actor_id) = actor_from_cred(cred.as_ref().map(|e| &e.0));
    let (revision, outcome, _) = state
        .store
        .apply(
            Command::Edit {
                id,
                title: body.title,
                notes: body.notes,
            },
            Timestamp::now(),
            actor_kind,
            actor_id,
        )
        .await
        .map_err(map_store_error)?;
    Ok(Json(MutationResponse {
        revision,
        changed: outcome.changed,
        task_id: outcome.task_id,
    }))
}

async fn delete_task(
    State(state): State<AppState>,
    cred: Option<Extension<VerifiedCredential>>,
    Path(id): Path<String>,
) -> Result<Json<MutationResponse>, ApiError> {
    let (actor_kind, actor_id) = actor_from_cred(cred.as_ref().map(|e| &e.0));
    let (revision, outcome, _) = state
        .store
        .apply(
            Command::Delete { id },
            Timestamp::now(),
            actor_kind,
            actor_id,
        )
        .await
        .map_err(map_store_error)?;
    Ok(Json(MutationResponse {
        revision,
        changed: outcome.changed,
        task_id: outcome.task_id,
    }))
}

async fn complete_task(
    State(state): State<AppState>,
    cred: Option<Extension<VerifiedCredential>>,
    Path(id): Path<String>,
) -> Result<Json<MutationResponse>, ApiError> {
    let (actor_kind, actor_id) = actor_from_cred(cred.as_ref().map(|e| &e.0));
    let (revision, outcome, _) = state
        .store
        .apply(
            Command::Complete { id },
            Timestamp::now(),
            actor_kind,
            actor_id,
        )
        .await
        .map_err(map_store_error)?;
    Ok(Json(MutationResponse {
        revision,
        changed: outcome.changed,
        task_id: outcome.task_id,
    }))
}

async fn reopen_task(
    State(state): State<AppState>,
    cred: Option<Extension<VerifiedCredential>>,
    Path(id): Path<String>,
) -> Result<Json<MutationResponse>, ApiError> {
    let (actor_kind, actor_id) = actor_from_cred(cred.as_ref().map(|e| &e.0));
    let (revision, outcome, _) = state
        .store
        .apply(
            Command::Reopen { id },
            Timestamp::now(),
            actor_kind,
            actor_id,
        )
        .await
        .map_err(map_store_error)?;
    Ok(Json(MutationResponse {
        revision,
        changed: outcome.changed,
        task_id: outcome.task_id,
    }))
}

async fn reschedule_task(
    State(state): State<AppState>,
    cred: Option<Extension<VerifiedCredential>>,
    Path(id): Path<String>,
    Json(body): Json<RescheduleBody>,
) -> Result<Json<MutationResponse>, ApiError> {
    let date = parse_date(&body.date)?;
    let (actor_kind, actor_id) = actor_from_cred(cred.as_ref().map(|e| &e.0));
    let (revision, outcome, _) = state
        .store
        .apply(
            Command::Reschedule { id, date },
            Timestamp::now(),
            actor_kind,
            actor_id,
        )
        .await
        .map_err(map_store_error)?;
    Ok(Json(MutationResponse {
        revision,
        changed: outcome.changed,
        task_id: outcome.task_id,
    }))
}

async fn reorder_tasks(
    State(state): State<AppState>,
    cred: Option<Extension<VerifiedCredential>>,
    Json(body): Json<ReorderBody>,
) -> Result<Json<MutationResponse>, ApiError> {
    let (actor_kind, actor_id) = actor_from_cred(cred.as_ref().map(|e| &e.0));
    let (revision, outcome, _) = state
        .store
        .apply(
            Command::Reorder { ids: body.ids },
            Timestamp::now(),
            actor_kind,
            actor_id,
        )
        .await
        .map_err(map_store_error)?;
    Ok(Json(MutationResponse {
        revision,
        changed: outcome.changed,
        task_id: outcome.task_id,
    }))
}

/// Typed OpenAPI DTOs matching DayPlan's exact serialized JSON payloads.
#[derive(Serialize, ToSchema)]
pub struct ProgressDoc {
    pub completed: u32,
    pub total: u32,
}

#[derive(Serialize, ToSchema)]
pub struct TaskViewDoc {
    pub id: String,
    pub title: String,
    pub notes: Option<String>,
    pub original_scheduled_date: String,
    pub scheduled_date: String,
    pub effective_date: String,
    pub carried_over: bool,
    pub overdue_days: i32,
    pub completed: bool,
    pub completed_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Serialize, ToSchema)]
pub struct DayPlanDoc {
    pub date: String,
    pub is_today: bool,
    pub tasks: Vec<TaskViewDoc>,
    pub progress: ProgressDoc,
}

#[derive(Serialize, ToSchema)]
pub struct PlanResponseDoc {
    pub revision: u64,
    pub timezone: String,
    pub today: String,
    pub start: String,
    pub days: Vec<DayPlanDoc>,
    pub progress: ProgressDoc,
}

#[derive(Serialize, ToSchema)]
pub struct HistoryPageDoc {
    pub items: Vec<TaskViewDoc>,
    pub total: usize,
}

#[derive(Serialize, ToSchema)]
pub struct TaskDoc {
    pub id: String,
    pub title: String,
    pub notes: Option<String>,
    pub original_scheduled_date: String,
    pub scheduled_date: String,
    pub created_at: String,
    pub updated_at: String,
    pub completed_at: Option<String>,
    pub sort_key: i64,
}

#[derive(Serialize, ToSchema)]
pub struct TasksListDoc {
    pub revision: u64,
    pub tasks: Vec<TaskDoc>,
}

#[derive(Serialize, ToSchema)]
pub struct SettingsDoc {
    pub schema_version: u32,
    pub timezone: String,
    pub default_horizon_days: u32,
}

/// DayPlan OpenAPI specification (auto-composed with FoundryKit shared routes at `/api/v1/openapi.json`).
#[utoipa::path(get, path = "/api/v1/plan", tag = "planner", operation_id = "get_plan", security(("session_cookie" = []), ("bearer_auth" = [])), params(("start" = Option<String>, Query, description = "Start date YYYY-MM-DD"), ("days" = Option<u32>, Query, description = "Horizon days (1-366)")), responses((status = 200, description = "Computed plan with read-time carry-forward", body = PlanResponseDoc), (status = 401, description = "Unauthorized"), (status = 403, description = "Missing tasks:read scope")))]
fn _doc_get_plan() {}

#[utoipa::path(get, path = "/api/v1/history", tag = "planner", operation_id = "get_history", security(("session_cookie" = []), ("bearer_auth" = [])), params(("limit" = Option<usize>, Query, description = "Page size (1-100)"), ("offset" = Option<usize>, Query, description = "Offset")), responses((status = 200, description = "Paginated completed tasks", body = HistoryPageDoc), (status = 401, description = "Unauthorized"), (status = 403, description = "Missing tasks:read scope")))]
fn _doc_get_history() {}

#[utoipa::path(get, path = "/api/v1/settings", tag = "settings", operation_id = "get_settings", security(("session_cookie" = []), ("bearer_auth" = [])), responses((status = 200, description = "Current planner settings", body = SettingsDoc), (status = 401, description = "Unauthorized"), (status = 403, description = "Missing settings:read scope")))]
fn _doc_get_settings() {}

#[utoipa::path(put, path = "/api/v1/settings", tag = "settings", operation_id = "put_settings", security(("session_cookie" = []), ("bearer_auth" = [])), request_body = SettingsBody, responses((status = 200, description = "Updated planner settings", body = SettingsDoc), (status = 400, description = "Validation error"), (status = 401, description = "Unauthorized"), (status = 403, description = "Missing settings:write scope")))]
fn _doc_put_settings() {}

#[utoipa::path(get, path = "/api/v1/tasks", tag = "tasks", operation_id = "list_tasks", security(("session_cookie" = []), ("bearer_auth" = [])), responses((status = 200, description = "All tasks ordered by sort_key", body = TasksListDoc), (status = 401, description = "Unauthorized"), (status = 403, description = "Missing tasks:read scope")))]
fn _doc_list_tasks() {}

#[utoipa::path(post, path = "/api/v1/tasks", tag = "tasks", operation_id = "create_task", security(("session_cookie" = []), ("bearer_auth" = [])), request_body = CreateTaskBody, responses((status = 201, description = "Task created", body = MutationResponse), (status = 200, description = "Idempotent replay", body = MutationResponse), (status = 401, description = "Unauthorized"), (status = 403, description = "Missing tasks:write scope"), (status = 409, description = "ID conflict")))]
fn _doc_create_task() {}

#[utoipa::path(patch, path = "/api/v1/tasks/{id}", tag = "tasks", operation_id = "edit_task", security(("session_cookie" = []), ("bearer_auth" = [])), params(("id" = String, Path, description = "Task ID")), request_body = EditTaskBody, responses((status = 200, description = "Task updated", body = MutationResponse), (status = 401, description = "Unauthorized"), (status = 403, description = "Missing tasks:write scope"), (status = 404, description = "Task not found")))]
fn _doc_edit_task() {}

#[utoipa::path(delete, path = "/api/v1/tasks/{id}", tag = "tasks", operation_id = "delete_task", security(("session_cookie" = []), ("bearer_auth" = [])), params(("id" = String, Path, description = "Task ID")), responses((status = 200, description = "Task deleted", body = MutationResponse), (status = 401, description = "Unauthorized"), (status = 403, description = "Missing tasks:write scope"), (status = 404, description = "Task not found")))]
fn _doc_delete_task() {}

#[utoipa::path(post, path = "/api/v1/tasks/{id}/complete", tag = "tasks", operation_id = "complete_task", security(("session_cookie" = []), ("bearer_auth" = [])), params(("id" = String, Path, description = "Task ID")), responses((status = 200, description = "Task completed", body = MutationResponse), (status = 401, description = "Unauthorized"), (status = 403, description = "Missing tasks:write scope"), (status = 404, description = "Task not found")))]
fn _doc_complete_task() {}

#[utoipa::path(post, path = "/api/v1/tasks/{id}/reopen", tag = "tasks", operation_id = "reopen_task", security(("session_cookie" = []), ("bearer_auth" = [])), params(("id" = String, Path, description = "Task ID")), responses((status = 200, description = "Task reopened", body = MutationResponse), (status = 401, description = "Unauthorized"), (status = 403, description = "Missing tasks:write scope"), (status = 404, description = "Task not found")))]
fn _doc_reopen_task() {}

#[utoipa::path(post, path = "/api/v1/tasks/{id}/reschedule", tag = "tasks", operation_id = "reschedule_task", security(("session_cookie" = []), ("bearer_auth" = [])), params(("id" = String, Path, description = "Task ID")), request_body = RescheduleBody, responses((status = 200, description = "Task rescheduled", body = MutationResponse), (status = 401, description = "Unauthorized"), (status = 403, description = "Missing tasks:write scope"), (status = 404, description = "Task not found"), (status = 409, description = "Completed task cannot be rescheduled")))]
fn _doc_reschedule_task() {}

#[utoipa::path(post, path = "/api/v1/reorder", tag = "tasks", operation_id = "reorder_tasks", security(("session_cookie" = []), ("bearer_auth" = [])), request_body = ReorderBody, responses((status = 200, description = "Tasks reordered", body = MutationResponse), (status = 401, description = "Unauthorized"), (status = 403, description = "Missing tasks:write scope")))]
fn _doc_reorder_tasks() {}

#[derive(OpenApi)]
#[openapi(
    info(
        title = "DayPlan API",
        version = "0.2.0",
        description = "Single-owner FoundryKit-native DayPlan planner API."
    ),
    paths(
        _doc_get_plan,
        _doc_get_history,
        _doc_get_settings,
        _doc_put_settings,
        _doc_list_tasks,
        _doc_create_task,
        _doc_edit_task,
        _doc_delete_task,
        _doc_complete_task,
        _doc_reopen_task,
        _doc_reschedule_task,
        _doc_reorder_tasks,
    ),
    components(schemas(
        SettingsBody,
        SettingsDoc,
        CreateTaskBody,
        EditTaskBody,
        RescheduleBody,
        ReorderBody,
        MutationResponse,
        ProgressDoc,
        TaskViewDoc,
        DayPlanDoc,
        PlanResponseDoc,
        HistoryPageDoc,
        TaskDoc,
        TasksListDoc,
    ))
)]
pub struct DayPlanApiDoc;
