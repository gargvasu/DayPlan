//! API error type: stable machine-readable codes, never task content or secrets.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use byos_storage::Error as StorageError;
use dayplan_core::CoreError;
use serde::Serialize;

#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
}

#[derive(Serialize)]
struct Body<'a> {
    error: Inner<'a>,
}
#[derive(Serialize)]
struct Inner<'a> {
    code: &'static str,
    message: &'a str,
}

impl ApiError {
    pub fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
        }
    }

    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "bad_request", message)
    }

    pub fn unauthorized() -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "authentication required",
        )
    }

    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::new(StatusCode::FORBIDDEN, "forbidden", message)
    }

    pub fn internal() -> Self {
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "internal error",
        )
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = Json(Body {
            error: Inner {
                code: self.code,
                message: &self.message,
            },
        });
        (self.status, body).into_response()
    }
}

impl From<CoreError> for ApiError {
    fn from(err: CoreError) -> Self {
        let (status, code) = match &err {
            CoreError::Validation(_) => (StatusCode::BAD_REQUEST, "invalid"),
            CoreError::NotFound => (StatusCode::NOT_FOUND, "not_found"),
            CoreError::InvalidState(_) | CoreError::Conflict => (StatusCode::CONFLICT, "conflict"),
            CoreError::LimitExceeded(_) => (StatusCode::UNPROCESSABLE_ENTITY, "limit_exceeded"),
            CoreError::UnsupportedVersion(_) | CoreError::Corrupt(_) => {
                (StatusCode::INTERNAL_SERVER_ERROR, "storage_format")
            }
        };
        Self::new(status, code, err.to_string())
    }
}

impl From<StorageError> for ApiError {
    fn from(err: StorageError) -> Self {
        // Log the detail (never contains content or credentials); tell the client only the class.
        match &err {
            StorageError::Ambiguous(_) => {
                tracing::error!(error = %err, "write outcome unknown");
                Self::new(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "outcome_unknown",
                    "the change may or may not have been saved; reload to check",
                )
            }
            StorageError::PreconditionNotHonored(_) => {
                tracing::error!(error = %err, "storage integrity alarm");
                Self::new(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "storage_integrity",
                    "storage did not honour a conditional write",
                )
            }
            StorageError::Unauthorized => {
                tracing::error!(
                    error_class = err.class().as_str(),
                    "storage authentication required"
                );
                // 503 (not 401) so the client does not mistake a storage outage for a logged-out session.
                Self::new(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "storage_auth_required",
                    "storage authentication failed; check server storage credentials",
                )
            }
            StorageError::Forbidden => {
                tracing::error!(
                    error_class = err.class().as_str(),
                    "storage permission denied"
                );
                Self::new(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "storage_forbidden",
                    "storage access was denied",
                )
            }
            StorageError::QuotaExceeded(_) => {
                tracing::error!(error_class = err.class().as_str(), "storage quota exceeded");
                Self::new(
                    StatusCode::INSUFFICIENT_STORAGE,
                    "storage_quota_exceeded",
                    "storage quota is full",
                )
            }
            StorageError::Unsupported(msg) => {
                tracing::error!(
                    error_class = err.class().as_str(),
                    "unsupported storage capability"
                );
                Self::new(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "storage_unsupported",
                    msg.clone(),
                )
            }
            StorageError::CircuitOpen { .. } => {
                tracing::warn!(
                    error_class = err.class().as_str(),
                    "storage circuit breaker open"
                );
                Self::new(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "storage_unavailable",
                    "storage is temporarily unavailable",
                )
            }
            _ => {
                tracing::warn!(error = %err, error_class = err.class().as_str(), "storage unavailable");
                Self::new(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "storage_unavailable",
                    "storage is unavailable",
                )
            }
        }
    }
}
