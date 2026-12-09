use super::{ok, run_input};
use crate::error::ApiResult;
use crate::ApiState;
use axum::extract::State;
use axum::Json;
use radem_engine::Input;
use radem_proto::device_def::{builtin_devices, DeviceDef};
use serde_json::{json, Value};

pub async fn info(State(s): State<ApiState>) -> ApiResult<Json<Value>> {
    Ok(Json(
        s.call(|e| {
            let connected = e.device_def().is_some();
            json!({ "connected": connected, "definition": e.device_def().cloned().unwrap_or_else(|| e.validation_def()) })
        })
        .await?,
    ))
}

pub async fn reapply(State(s): State<ApiState>) -> ApiResult<Json<Value>> {
    run_input(&s, Input::Reapply).await?;
    Ok(ok())
}

pub async fn definitions() -> Json<Vec<DeviceDef>> {
    Json(builtin_devices())
}
