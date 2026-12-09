use super::{ok, run_input};
use crate::body::{from_value, merge_patch, JsonBody};
use crate::error::{ApiError, ApiResult};
use crate::ApiState;
use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::Json;
use radem_core::action::Action;
use radem_core::profile::{Bindings, Button, Layer, Profile, Stage};
use radem_engine::Input;
use serde::Deserialize;
use serde_json::Value;

fn parse_profile(v: Value) -> ApiResult<Profile> {
    Profile::from_json(&v.to_string()).map_err(|e| ApiError::bad_request(e.to_string()))
}

async fn fetch(s: &ApiState, id: String) -> ApiResult<Profile> {
    s.call(move |e| e.profile(&id).cloned())
        .await?
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "UNKNOWN_PROFILE", "no such profile"))
}

pub async fn list(State(s): State<ApiState>) -> ApiResult<Json<Vec<Profile>>> {
    Ok(Json(s.call(|e| e.profiles().cloned().collect()).await?))
}

pub async fn create(
    State(s): State<ApiState>,
    JsonBody(v): JsonBody<Value>,
) -> ApiResult<impl IntoResponse> {
    let p = parse_profile(v)?;
    let out = p.clone();
    s.call(move |e| e.create_profile(p)).await??;
    Ok((StatusCode::CREATED, Json(out)))
}

pub async fn get_one(
    State(s): State<ApiState>,
    Path(id): Path<String>,
) -> ApiResult<Json<Profile>> {
    Ok(Json(fetch(&s, id).await?))
}

pub async fn replace(
    State(s): State<ApiState>,
    Path(id): Path<String>,
    JsonBody(mut v): JsonBody<Value>,
) -> ApiResult<Json<Profile>> {
    v["id"] = Value::String(id);
    let p = parse_profile(v)?;
    let out = p.clone();
    s.call(move |e| e.update_profile(p)).await??;
    Ok(Json(out))
}

pub async fn patch(
    State(s): State<ApiState>,
    Path(id): Path<String>,
    JsonBody(patch): JsonBody<Value>,
) -> ApiResult<Json<Profile>> {
    let current = fetch(&s, id.clone()).await?;
    let mut v = serde_json::to_value(&current).expect("profile to json");
    merge_patch(&mut v, &patch);
    v["id"] = Value::String(id);
    let p = parse_profile(v)?;
    let out = p.clone();
    s.call(move |e| e.update_profile(p)).await??;
    Ok(Json(out))
}

pub async fn delete(State(s): State<ApiState>, Path(id): Path<String>) -> ApiResult<StatusCode> {
    s.call(move |e| e.delete_profile(&id)).await??;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn activate(State(s): State<ApiState>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    run_input(&s, Input::ActivateProfile { id }).await?;
    Ok(ok())
}

pub async fn next(State(s): State<ApiState>) -> ApiResult<Json<Value>> {
    run_input(&s, Input::ProfileStep { forward: true }).await?;
    Ok(ok())
}

pub async fn previous(State(s): State<ApiState>) -> ApiResult<Json<Value>> {
    run_input(&s, Input::ProfileStep { forward: false }).await?;
    Ok(ok())
}

#[derive(Deserialize)]
pub struct DuplicateReq {
    id: String,
    name: String,
}

pub async fn duplicate(
    State(s): State<ApiState>,
    Path(id): Path<String>,
    JsonBody(req): JsonBody<DuplicateReq>,
) -> ApiResult<impl IntoResponse> {
    let p = s
        .call(move |e| e.duplicate_profile(&id, &req.id, &req.name))
        .await??;
    Ok((StatusCode::CREATED, Json(p)))
}

pub async fn export(
    State(s): State<ApiState>,
    Path(id): Path<String>,
) -> ApiResult<impl IntoResponse> {
    let p = fetch(&s, id.clone()).await?;
    let disposition = format!("attachment; filename=\"{id}.json\"");
    Ok(([(header::CONTENT_DISPOSITION, disposition)], Json(p)))
}

#[derive(Deserialize)]
pub struct ImportQ {
    overwrite: Option<bool>,
}

pub async fn import(
    State(s): State<ApiState>,
    Query(q): Query<ImportQ>,
    JsonBody(v): JsonBody<Value>,
) -> ApiResult<impl IntoResponse> {
    let p = parse_profile(v)?;
    let out = p.clone();
    let overwrite = q.overwrite.unwrap_or(false);
    let created = s
        .call(move |e| {
            if e.profile(&p.id).is_some() {
                if !overwrite {
                    return Err(radem_engine::EngineError::Conflict(format!(
                        "profile {:?} exists (use ?overwrite=true)",
                        p.id
                    )));
                }
                e.update_profile(p).map(|_| false)
            } else {
                e.create_profile(p).map(|_| true)
            }
        })
        .await??;
    Ok((
        if created {
            StatusCode::CREATED
        } else {
            StatusCode::OK
        },
        Json(out),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StagesReq {
    stages: Vec<Stage>,
    active_stage: Option<usize>,
}

pub async fn stages(
    State(s): State<ApiState>,
    Path(id): Path<String>,
    JsonBody(req): JsonBody<StagesReq>,
) -> ApiResult<Json<Profile>> {
    let mut p = fetch(&s, id).await?;
    p.performance.stages = req.stages;
    if let Some(a) = req.active_stage {
        p.performance.active_stage = a;
    }
    let out = p.clone();
    s.call(move |e| e.update_profile(p)).await??;
    Ok(Json(out))
}

pub async fn bindings(
    State(s): State<ApiState>,
    Path(id): Path<String>,
) -> ApiResult<Json<Bindings>> {
    Ok(Json(fetch(&s, id).await?.bindings))
}

fn layer_button(layer: String, button: String) -> ApiResult<(Layer, Button)> {
    let layer: Layer = from_value(Value::String(layer))
        .map_err(|_| ApiError::bad_request("layer must be standard or hypershift"))?;
    let button: Button =
        from_value(Value::String(button)).map_err(|_| ApiError::bad_request("unknown button"))?;
    Ok((layer, button))
}

pub async fn set_binding(
    State(s): State<ApiState>,
    Path((id, layer, button)): Path<(String, String, String)>,
    JsonBody(v): JsonBody<Value>,
) -> ApiResult<Json<Value>> {
    let (layer, button) = layer_button(layer, button)?;
    let action: Action = from_value(v)?;
    s.call(move |e| e.set_binding(&id, layer, button, action))
        .await??;
    Ok(ok())
}

pub async fn remove_binding(
    State(s): State<ApiState>,
    Path((id, layer, button)): Path<(String, String, String)>,
) -> ApiResult<StatusCode> {
    let (layer, button) = layer_button(layer, button)?;
    s.call(move |e| e.remove_binding(&id, layer, button))
        .await??;
    Ok(StatusCode::NO_CONTENT)
}
