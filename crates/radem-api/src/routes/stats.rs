//! Usage statistics.
use crate::error::{ApiError, ApiResult};
use crate::ApiState;
use axum::extract::{Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use radem_stats::{GroupBy, StatsService};
use serde::Deserialize;
use serde_json::Value;
use std::sync::Arc;

fn stats(s: &ApiState) -> ApiResult<Arc<StatsService>> {
    s.stats.clone().ok_or_else(|| {
        ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "STATS_UNAVAILABLE",
            "statistics are not running",
        )
    })
}

fn db(e: radem_stats::StatsError) -> ApiError {
    ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "STATS_DB", e.to_string())
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> ApiResult<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL", e.to_string()))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryQ {
    from: Option<u64>,
    to: Option<u64>,
    group_by: Option<GroupBy>,
    tz: Option<i32>,
}

pub async fn query(State(s): State<ApiState>, Query(q): Query<QueryQ>) -> ApiResult<Json<Value>> {
    let st = stats(&s)?;
    let rows = blocking(move || {
        st.query(
            q.from.unwrap_or(0),
            q.to.unwrap_or(u64::MAX),
            q.group_by.unwrap_or(GroupBy::Day),
            q.tz.unwrap_or(0),
        )
    })
    .await?
    .map_err(db)?;
    Ok(Json(serde_json::to_value(rows).unwrap_or_default()))
}

#[derive(Deserialize)]
pub struct TzQ {
    tz: Option<i32>,
}

pub async fn summary(State(s): State<ApiState>, Query(q): Query<TzQ>) -> ApiResult<Json<Value>> {
    let st = stats(&s)?;
    Ok(Json(
        blocking(move || st.summary(now_ms(), q.tz.unwrap_or(0)))
            .await?
            .map_err(db)?,
    ))
}

#[derive(Deserialize)]
pub struct ExportQ {
    format: Option<String>,
}

pub async fn export(State(s): State<ApiState>, Query(q): Query<ExportQ>) -> ApiResult<Response> {
    let st = stats(&s)?;
    if q.format.as_deref() == Some("json") {
        let v = blocking(move || st.export_json()).await?.map_err(db)?;
        return Ok((
            [(
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"stats.json\"",
            )],
            Json(v),
        )
            .into_response());
    }
    let csv = blocking(move || st.export_csv()).await?.map_err(db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"stats.csv\"",
            ),
        ],
        csv,
    )
        .into_response())
}

#[derive(Deserialize)]
pub struct ConfirmQ {
    confirm: Option<bool>,
}

pub async fn clear(State(s): State<ApiState>, Query(q): Query<ConfirmQ>) -> ApiResult<StatusCode> {
    if q.confirm != Some(true) {
        return Err(ApiError::bad_request(
            "add ?confirm=true to delete all statistics",
        ));
    }
    let st = stats(&s)?;
    blocking(move || st.clear()).await?.map_err(db)?;
    Ok(StatusCode::NO_CONTENT)
}
