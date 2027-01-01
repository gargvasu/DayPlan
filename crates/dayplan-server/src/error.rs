//! Planner API error mapping onto FoundryKit's [`foundry_server::error::ApiError`].

use axum::http::StatusCode;
use dayplan_core::CoreError;
use foundry_server::error::ApiError;

use crate::db::StoreError;

pub fn map_store_error(err: StoreError) -> ApiError {
    match err {
        StoreError::Core(core) => map_core_error(core),
        StoreError::Db(msg) => {
            tracing::error!(error = %msg, "dayplan database error");
            ApiError::internal()
        }
    }
}

pub fn map_core_error(err: CoreError) -> ApiError {
    match err {
        CoreError::Validation(msg) => ApiError::bad_request(msg),
        CoreError::NotFound => ApiError::new(StatusCode::NOT_FOUND, "not_found", "task not found"),
        CoreError::Conflict => ApiError::new(
            StatusCode::CONFLICT,
            "conflict",
            "a task with this id already exists with different details",
        ),
        CoreError::InvalidState(msg) => ApiError::new(StatusCode::CONFLICT, "invalid_state", msg),
        CoreError::LimitExceeded(msg) => {
            ApiError::new(StatusCode::PAYLOAD_TOO_LARGE, "limit_exceeded", msg)
        }
        CoreError::UnsupportedVersion(_) | CoreError::Corrupt(_) => {
            tracing::error!(error = %err, "dayplan data integrity error");
            ApiError::internal()
        }
    }
}
