use crate::body::JsonBody;
use crate::error::{ApiError, ApiResult};
use crate::ApiState;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use radem_core::macros::Macro;
use serde_json::Value;

fn parse(v: Value) -> ApiResult<Macro> {
    Macro::from_json(&v.to_string()).map_err(|e| ApiError::bad_request(e.to_string()))
}

pub async fn list(State(s): State<ApiState>) -> ApiResult<Json<Vec<Macro>>> {
    Ok(Json(s.call(|e| e.macros().cloned().collect()).await?))
}

pub async fn create(
    State(s): State<ApiState>,
    JsonBody(v): JsonBody<Value>,
) -> ApiResult<impl IntoResponse> {
    let m = parse(v)?;
    let out = m.clone();
    s.call(move |e| {
        if e.macro_(&m.id).is_some() {
            return Err(radem_engine::EngineError::Conflict(format!(
                "macro {:?} exists",
                m.id
            )));
        }
        e.save_macro(m)
    })
    .await??;
    Ok((StatusCode::CREATED, Json(out)))
}

pub async fn get_one(State(s): State<ApiState>, Path(id): Path<String>) -> ApiResult<Json<Macro>> {
    s.call(move |e| e.macro_(&id).cloned())
        .await?
        .map(Json)
        .ok_or_else(|| ApiError::not_found("no such macro"))
}

pub async fn replace(
    State(s): State<ApiState>,
    Path(id): Path<String>,
    JsonBody(mut v): JsonBody<Value>,
) -> ApiResult<Json<Macro>> {
    v["id"] = Value::String(id);
    let m = parse(v)?;
    let out = m.clone();
    s.call(move |e| e.save_macro(m)).await??;
    Ok(Json(out))
}

pub async fn delete(State(s): State<ApiState>, Path(id): Path<String>) -> ApiResult<StatusCode> {
    s.call(move |e| e.delete_macro(&id)).await??;
    Ok(StatusCode::NO_CONTENT)
}
