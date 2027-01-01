//! JSON API under `/api`. Authentication is applied by the caller (`app::router`).

use std::str::FromStr;
use std::sync::Arc;

use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::routing::{delete, get, patch, post, put};
use axum::{Json, Router};
use dayplan_core::{Command, Date, MAX_HORIZON_DAYS, Plan, Settings};
use serde::{Deserialize, Serialize};

use crate::error::ApiError;
use crate::service::{Mutation, TaskService};

const MAX_BODY: usize = 64 * 1024;

pub type Service = Arc<TaskService>;

/// Routes for the planner (no authentication here).
pub fn router(service: Service) -> Router {
    Router::new()
        .route("/plan", get(get_plan))
        .route("/history", get(get_history))
        .route("/settings", get(get_settings))
        .route("/settings", put(put_settings))
        .route("/storage/health", get(get_storage_health))
        .route("/tasks", post(create_task))
        .route("/tasks/{id}", patch(edit_task))
        .route("/tasks/{id}", delete(delete_task))
        .route("/tasks/{id}/complete", post(complete_task))
        .route("/tasks/{id}/reopen", post(reopen_task))
        .route("/tasks/{id}/reschedule", post(reschedule_task))
        .route("/reorder", post(reorder))
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .with_state(service)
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

async fn get_plan(
    State(s): State<Service>,
    Query(q): Query<PlanQuery>,
) -> Result<Json<PlanResponse>, ApiError> {
    let start = q.start.as_deref().map(parse_date).transpose()?;
    let days = match q.days {
        Some(d) => d,
        None => s.settings().await?.default_horizon_days,
    };
    let (revision, timezone, plan) = s.plan(start, days).await?;
    Ok(Json(PlanResponse {
        revision,
        timezone,
        plan,
    }))
}

#[derive(Deserialize)]
struct HistoryQuery {
    limit: Option<usize>,
    offset: Option<usize>,
}

async fn get_history(
    State(s): State<Service>,
    Query(q): Query<HistoryQuery>,
) -> Result<Json<dayplan_core::HistoryPage>, ApiError> {
    Ok(Json(
        s.history(q.limit.unwrap_or(50), q.offset.unwrap_or(0))
            .await?,
    ))
}

async fn get_settings(State(s): State<Service>) -> Result<Json<Settings>, ApiError> {
    Ok(Json(s.settings().await?))
}

async fn get_storage_health(State(s): State<Service>) -> Json<crate::service::StorageHealthReport> {
    Json(s.storage_health().await)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingsBody {
    timezone: String,
    default_horizon_days: u32,
}

async fn put_settings(
    State(s): State<Service>,
    Json(b): Json<SettingsBody>,
) -> Result<Json<Settings>, ApiError> {
    if b.default_horizon_days == 0 || b.default_horizon_days > MAX_HORIZON_DAYS {
        return Err(ApiError::bad_request("default horizon must be 1-366 days"));
    }
    Ok(Json(
        s.update_settings(b.timezone, b.default_horizon_days)
            .await?,
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateBody {
    id: String,
    title: String,
    notes: Option<String>,
    date: String,
}

async fn create_task(
    State(s): State<Service>,
    Json(b): Json<CreateBody>,
) -> Result<Json<Mutation>, ApiError> {
    let date = parse_date(&b.date)?;
    Ok(Json(
        s.mutate(Command::Create {
            id: b.id,
            title: b.title,
            notes: b.notes,
            date,
        })
        .await?,
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EditBody {
    title: Option<String>,
    notes: Option<String>,
}

async fn edit_task(
    State(s): State<Service>,
    Path(id): Path<String>,
    Json(b): Json<EditBody>,
) -> Result<Json<Mutation>, ApiError> {
    Ok(Json(
        s.mutate(Command::Edit {
            id,
            title: b.title,
            notes: b.notes,
        })
        .await?,
    ))
}

async fn delete_task(
    State(s): State<Service>,
    Path(id): Path<String>,
) -> Result<Json<Mutation>, ApiError> {
    Ok(Json(s.mutate(Command::Delete { id }).await?))
}

async fn complete_task(
    State(s): State<Service>,
    Path(id): Path<String>,
) -> Result<Json<Mutation>, ApiError> {
    Ok(Json(s.mutate(Command::Complete { id }).await?))
}

async fn reopen_task(
    State(s): State<Service>,
    Path(id): Path<String>,
) -> Result<Json<Mutation>, ApiError> {
    Ok(Json(s.mutate(Command::Reopen { id }).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RescheduleBody {
    date: String,
}

async fn reschedule_task(
    State(s): State<Service>,
    Path(id): Path<String>,
    Json(b): Json<RescheduleBody>,
) -> Result<Json<Mutation>, ApiError> {
    let date = parse_date(&b.date)?;
    Ok(Json(s.mutate(Command::Reschedule { id, date }).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReorderBody {
    ids: Vec<String>,
}

async fn reorder(
    State(s): State<Service>,
    Json(b): Json<ReorderBody>,
) -> Result<Json<Mutation>, ApiError> {
    Ok(Json(s.mutate(Command::Reorder { ids: b.ids }).await?))
}
