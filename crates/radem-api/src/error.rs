//! JSON errors: `{ "error": { "code": "…", "message": "…" } }`.
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use radem_engine::runtime::EngineGone;
use radem_engine::EngineError;

#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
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
        Self::new(StatusCode::BAD_REQUEST, "INVALID", message)
    }
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, "NOT_FOUND", message)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = serde_json::json!({ "error": { "code": self.code, "message": self.message } });
        (self.status, Json(body)).into_response()
    }
}

impl From<EngineError> for ApiError {
    fn from(e: EngineError) -> Self {
        let msg = e.to_string();
        match e {
            EngineError::UnknownProfile(_) => {
                Self::new(StatusCode::NOT_FOUND, "UNKNOWN_PROFILE", msg)
            }
            EngineError::UnknownZone(_) => Self::new(StatusCode::NOT_FOUND, "UNKNOWN_ZONE", msg),
            EngineError::NotFound(_) => Self::not_found(msg),
            EngineError::Invalid(_) => Self::bad_request(msg),
            EngineError::Conflict(_) => Self::new(StatusCode::CONFLICT, "CONFLICT", msg),
            EngineError::Io(_) => Self::new(StatusCode::INTERNAL_SERVER_ERROR, "IO", msg),
        }
    }
}

impl From<EngineGone> for ApiError {
    fn from(_: EngineGone) -> Self {
        Self::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "ENGINE_STOPPED",
            "the engine is not running",
        )
    }
}

pub type ApiResult<T> = Result<T, ApiError>;
