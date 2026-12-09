use super::{ok, run_input, PersistQ};
use crate::body::JsonBody;
use crate::error::{ApiError, ApiResult};
use crate::ApiState;
use axum::extract::{Path, Query, State};
use axum::Json;
use radem_core::action::SensitivityOp;
use radem_core::profile::Effect;
use radem_engine::Input;
use serde::Deserialize;
use serde_json::{json, Value};

pub async fn get_dpi(State(s): State<ApiState>) -> ApiResult<Json<Value>> {
    Ok(Json(
        s.call(|e| {
            let st = e.status();
            let perf = &e.active().performance;
            json!({ "x": st.dpi.0, "y": st.dpi.1, "stage": perf.active_stage, "stages": perf.stages, "stagesEnabled": perf.stages_enabled })
        })
        .await?,
    ))
}

#[derive(Deserialize)]
pub struct DpiReq {
    x: u16,
    y: Option<u16>,
}

pub async fn set_dpi(
    State(s): State<ApiState>,
    Query(q): Query<PersistQ>,
    JsonBody(r): JsonBody<DpiReq>,
) -> ApiResult<Json<Value>> {
    run_input(
        &s,
        Input::SetDpi {
            x: r.x,
            y: r.y.unwrap_or(r.x),
            persist: q.persist(),
        },
    )
    .await?;
    Ok(ok())
}

#[derive(Deserialize)]
pub struct StageReq {
    index: usize,
}

pub async fn set_stage(
    State(s): State<ApiState>,
    JsonBody(r): JsonBody<StageReq>,
) -> ApiResult<Json<Value>> {
    run_input(
        &s,
        Input::Sensitivity(SensitivityOp::SetStage { index: r.index }),
    )
    .await?;
    Ok(ok())
}

pub async fn stage_op(State(s): State<ApiState>, Path(op): Path<String>) -> ApiResult<Json<Value>> {
    let op = match op.as_str() {
        "up" => SensitivityOp::StageUp,
        "down" => SensitivityOp::StageDown,
        "cycle" => SensitivityOp::Cycle,
        _ => return Err(ApiError::not_found("use up, down or cycle")),
    };
    run_input(&s, Input::Sensitivity(op)).await?;
    Ok(ok())
}

pub async fn get_polling(State(s): State<ApiState>) -> ApiResult<Json<Value>> {
    let (hz, supported) = s
        .call(|e| (e.status().polling_rate, e.validation_def().polling_rates))
        .await?;
    Ok(Json(json!({ "hz": hz, "supported": supported })))
}

#[derive(Deserialize)]
pub struct PollReq {
    hz: u16,
}

pub async fn set_polling(
    State(s): State<ApiState>,
    Query(q): Query<PersistQ>,
    JsonBody(r): JsonBody<PollReq>,
) -> ApiResult<Json<Value>> {
    run_input(
        &s,
        Input::SetPolling {
            hz: r.hz,
            persist: q.persist(),
        },
    )
    .await?;
    Ok(ok())
}

pub async fn get_lighting(State(s): State<ApiState>) -> ApiResult<Json<Value>> {
    Ok(Json(
        s.call(|e| {
            let def = e.validation_def();
            let zones: Vec<Value> = def
                .lighting
                .zones
                .iter()
                .map(|z| {
                    let st = e.zone_state(&z.id);
                    json!({ "id": z.id, "label": z.label.clone().unwrap_or_else(|| z.id.clone()), "effect": st.effect, "brightness": st.brightness })
                })
                .collect();
            let l = &e.active().lighting;
            json!({
                "zones": zones,
                "effects": def.lighting.effects,
                "color": def.lighting.color,
                "autoOff": e.status().lights_auto_off,
                "offWhenDisplayOff": l.off_when_display_off,
                "offWhenIdleMinutes": l.off_when_idle_minutes,
            })
        })
        .await?,
    ))
}

#[derive(Deserialize)]
pub struct ZoneReq {
    effect: Option<Effect>,
    brightness: Option<u8>,
}

pub async fn set_zone(
    State(s): State<ApiState>,
    Path(zone): Path<String>,
    Query(q): Query<PersistQ>,
    JsonBody(r): JsonBody<ZoneReq>,
) -> ApiResult<Json<Value>> {
    run_input(
        &s,
        Input::SetZone {
            zone,
            effect: r.effect,
            brightness: r.brightness,
            persist: q.persist(),
        },
    )
    .await?;
    Ok(ok())
}

pub async fn lights_off(State(s): State<ApiState>) -> ApiResult<Json<Value>> {
    s.call(|e| {
        let zones: Vec<String> = e
            .validation_def()
            .lighting
            .zones
            .iter()
            .map(|z| z.id.clone())
            .collect();
        zones.into_iter().try_for_each(|zone| {
            e.handle(Input::SetZone {
                zone,
                effect: Some(Effect::Off),
                brightness: None,
                persist: false,
            })
        })
    })
    .await??;
    Ok(ok())
}

pub async fn lights_on(State(s): State<ApiState>) -> ApiResult<Json<Value>> {
    run_input(&s, Input::ClearLightingOverrides).await?;
    Ok(ok())
}
