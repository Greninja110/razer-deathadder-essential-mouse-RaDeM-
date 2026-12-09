use crate::error::{ApiError, ApiResult};
use crate::ApiState;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::Json;
use radem_engine::store::FileStore;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

pub async fn reload(State(s): State<ApiState>) -> ApiResult<Json<Value>> {
    let dir = s.data_dir.clone().ok_or_else(|| {
        ApiError::new(
            StatusCode::NOT_IMPLEMENTED,
            "NO_DATA_DIR",
            "no data directory",
        )
    })?;
    let (snap, problems) = tokio::task::spawn_blocking(move || FileStore::new(dir).load())
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL", e.to_string()))?;
    s.call(move |e| e.reload(snap)).await?;
    Ok(Json(json!({ "ok": true, "problems": problems })))
}

pub async fn rotate_token(State(s): State<ApiState>) -> ApiResult<Json<Value>> {
    let token = crate::generate_token();
    if let Some(path) = &s.token_file {
        radem_engine::store::write_atomic(path, token.as_bytes())
            .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "IO", e.to_string()))?;
    }
    s.set_token(Arc::from(token.as_str()));
    Ok(Json(json!({ "token": token })))
}

#[derive(Deserialize)]
pub struct TailQ {
    tail: Option<usize>,
}

pub async fn logs(State(s): State<ApiState>, Query(q): Query<TailQ>) -> ApiResult<Json<Value>> {
    let dir = s
        .log_dir
        .clone()
        .ok_or_else(|| ApiError::not_found("no log directory"))?;
    let n = q.tail.unwrap_or(200).min(5000);
    let lines = tokio::task::spawn_blocking(move || -> std::io::Result<Vec<String>> {
        let mut files: Vec<_> = std::fs::read_dir(&dir)?
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with("engine"))
            .collect();
        files.sort_by_key(|e| e.metadata().and_then(|m| m.modified()).ok());
        let Some(last) = files.last() else {
            return Ok(vec![]);
        };
        let text = std::fs::read_to_string(last.path())?;
        let all: Vec<&str> = text.lines().collect();
        Ok(all[all.len().saturating_sub(n)..]
            .iter()
            .map(|l| l.to_string())
            .collect())
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL", e.to_string()))?
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "IO", e.to_string()))?;
    Ok(Json(json!({ "lines": lines })))
}

pub async fn shutdown(State(s): State<ApiState>) -> (StatusCode, Json<Value>) {
    if let Some(f) = s.shutdown.clone() {
        // Reply first, then stop.
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            f();
        });
    }
    (StatusCode::ACCEPTED, Json(json!({ "ok": true })))
}

/// The last update check (nothing is downloaded; this is only a notice).
pub async fn update(State(s): State<ApiState>) -> Json<Value> {
    let st = s.update.read().unwrap_or_else(|e| e.into_inner()).clone();
    Json(serde_json::to_value(st).unwrap_or_default())
}
