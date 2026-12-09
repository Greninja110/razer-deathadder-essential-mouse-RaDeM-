//! Input control: run actions and macros, record, pause/resume, panic.
use super::ok;
use crate::body::{from_value, JsonBody};
use crate::error::{ApiError, ApiResult};
use crate::ApiState;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use radem_core::action::Action;
use radem_engine::input::{InputError, InputSystem};
use serde_json::{json, Value};
use std::sync::Arc;

fn input(s: &ApiState) -> ApiResult<Arc<InputSystem>> {
    s.input.clone().ok_or_else(|| {
        ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "INPUT_UNAVAILABLE",
            "input remapping is not running",
        )
    })
}

fn map(e: InputError) -> ApiError {
    match e {
        InputError::Paused => ApiError::new(StatusCode::CONFLICT, "INPUT_PAUSED", e.to_string()),
        InputError::UnknownMacro(_) => ApiError::not_found(e.to_string()),
        InputError::TooMany => ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "TOO_MANY_MACROS",
            e.to_string(),
        ),
    }
}

pub async fn status(State(s): State<ApiState>) -> ApiResult<Json<Value>> {
    let i = input(&s)?;
    let guard = s.call(|e| e.status().input_guard).await?;
    Ok(Json(json!({
        "paused": i.is_paused(),
        "guard": guard,
        "recording": i.is_recording(),
        "runningMacros": i.running_macros(),
    })))
}

pub async fn execute(
    State(s): State<ApiState>,
    JsonBody(v): JsonBody<Value>,
) -> ApiResult<Json<Value>> {
    let i = input(&s)?;
    let action: Action = from_value(v)?;
    match action {
        // Engine-level actions don't need the injector.
        Action::Sensitivity(_) | Action::Profile(_) => {
            let r = s
                .call(move |e| {
                    use radem_core::action::{ProfileOp, SensitivityOp};
                    use radem_engine::Input;
                    let input = match action {
                        Action::Sensitivity(SensitivityOp::Clutch { .. }) => return Ok(()),
                        Action::Sensitivity(op) => Input::Sensitivity(op),
                        Action::Profile(ProfileOp::Next) => Input::ProfileStep { forward: true },
                        Action::Profile(ProfileOp::Previous) => {
                            Input::ProfileStep { forward: false }
                        }
                        Action::Profile(ProfileOp::Switch { id }) => Input::ActivateProfile { id },
                        _ => unreachable!(),
                    };
                    e.handle(input)
                })
                .await?;
            r?;
        }
        Action::Default | Action::Disable | Action::Hypershift => {
            return Err(ApiError::bad_request(
                "this action only makes sense on a button",
            ))
        }
        other => i.execute(other).map_err(map)?,
    }
    Ok(ok())
}

pub async fn run_macro(
    State(s): State<ApiState>,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    input(&s)?.run_macro(&id).map_err(map)?;
    Ok(ok())
}

pub async fn stop_macro(
    State(s): State<ApiState>,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    input(&s)?.stop_macro(&id);
    Ok(ok())
}

pub async fn record_start(State(s): State<ApiState>) -> ApiResult<Json<Value>> {
    input(&s)?.record_start();
    Ok(ok())
}

pub async fn record_stop(State(s): State<ApiState>) -> ApiResult<Json<Value>> {
    let steps = input(&s)?.record_stop();
    Ok(Json(json!({ "steps": steps })))
}

pub async fn pause(State(s): State<ApiState>) -> ApiResult<Json<Value>> {
    input(&s)?.pause();
    Ok(ok())
}

pub async fn resume(State(s): State<ApiState>) -> ApiResult<Json<Value>> {
    input(&s)?.resume();
    Ok(ok())
}

pub async fn panic(State(s): State<ApiState>) -> ApiResult<Json<Value>> {
    input(&s)?.panic();
    Ok(ok())
}
