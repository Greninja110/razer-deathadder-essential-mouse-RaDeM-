//! Themes: built-ins (read-only, compiled in) + user themes in `<data>/themes/<id>.json`.
use crate::body::JsonBody;
use crate::error::{ApiError, ApiResult};
use crate::ApiState;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use radem_core::theme::{builtin_themes, Theme};
use radem_core::validate::is_valid_id;
use serde::Deserialize;
use serde_json::{json, Value};

const DEFAULT_THEME: &str = "graphite-ice";

fn user_themes(s: &ApiState) -> Vec<Theme> {
    let Some(dir) = s.data_dir.as_ref().map(|d| d.join("themes")) else {
        return vec![];
    };
    let Ok(rd) = std::fs::read_dir(dir) else {
        return vec![];
    };
    let mut out: Vec<Theme> = rd
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| {
            let mut t = Theme::from_json(&std::fs::read_to_string(e.path()).ok()?).ok()?;
            t.id = e.path().file_stem()?.to_string_lossy().into_owned();
            t.built_in = false;
            (t.validate().is_ok() && !is_builtin(&t.id)).then_some(t)
        })
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

fn is_builtin(id: &str) -> bool {
    builtin_themes().iter().any(|t| t.id == id)
}

fn all(s: &ApiState) -> Vec<Theme> {
    let mut v = builtin_themes();
    v.extend(user_themes(s));
    v
}

fn parse(v: Value) -> ApiResult<Theme> {
    let mut t =
        Theme::from_json(&v.to_string()).map_err(|e| ApiError::bad_request(e.to_string()))?;
    t.built_in = false;
    t.validate()
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    Ok(t)
}

fn write(s: &ApiState, t: &Theme) -> ApiResult<()> {
    if !is_valid_id(&t.id) {
        return Err(ApiError::bad_request("invalid theme id"));
    }
    let path = s.data_dir()?.join("themes").join(format!("{}.json", t.id));
    radem_engine::store::write_atomic(&path, t.to_json().as_bytes())
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "IO", e.to_string()))
}

fn read_only(id: &str) -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        "BUILT_IN",
        format!("{id} is a built-in theme; duplicate it to edit"),
    )
}

pub async fn list(State(s): State<ApiState>) -> Json<Vec<Theme>> {
    Json(all(&s))
}

pub async fn get_one(State(s): State<ApiState>, Path(id): Path<String>) -> ApiResult<Json<Theme>> {
    all(&s)
        .into_iter()
        .find(|t| t.id == id)
        .map(Json)
        .ok_or_else(|| ApiError::not_found("no such theme"))
}

pub async fn create(
    State(s): State<ApiState>,
    JsonBody(v): JsonBody<Value>,
) -> ApiResult<impl IntoResponse> {
    let t = parse(v)?;
    if all(&s).iter().any(|x| x.id == t.id) {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "CONFLICT",
            format!("theme {:?} exists", t.id),
        ));
    }
    write(&s, &t)?;
    s.emit(json!({ "type": "theme.changed", "id": t.id }));
    Ok((
        StatusCode::CREATED,
        Json(json!({ "theme": t, "warnings": t.contrast_warnings() })),
    ))
}

pub async fn replace(
    State(s): State<ApiState>,
    Path(id): Path<String>,
    JsonBody(mut v): JsonBody<Value>,
) -> ApiResult<Json<Value>> {
    if is_builtin(&id) {
        return Err(read_only(&id));
    }
    v["id"] = Value::String(id);
    let t = parse(v)?;
    write(&s, &t)?;
    s.emit(json!({ "type": "theme.changed", "id": t.id }));
    Ok(Json(
        json!({ "theme": t, "warnings": t.contrast_warnings() }),
    ))
}

pub async fn delete(State(s): State<ApiState>, Path(id): Path<String>) -> ApiResult<StatusCode> {
    if is_builtin(&id) {
        return Err(read_only(&id));
    }
    if !is_valid_id(&id) {
        return Err(ApiError::not_found("no such theme"));
    }
    let path = s.data_dir()?.join("themes").join(format!("{id}.json"));
    std::fs::remove_file(&path).map_err(|_| ApiError::not_found("no such theme"))?;
    let was_active = s
        .call({
            let id = id.clone();
            move |e| e.settings().active_theme == id
        })
        .await?;
    if was_active {
        activate(&s, DEFAULT_THEME.into()).await?;
    }
    s.emit(json!({ "type": "theme.changed", "id": id }));
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct ActiveReq {
    id: String,
}

async fn activate(s: &ApiState, id: String) -> ApiResult<()> {
    s.call(move |e| {
        let mut settings = e.settings().clone();
        settings.active_theme = id;
        e.update_settings(settings)
    })
    .await??;
    Ok(())
}

pub async fn set_active(
    State(s): State<ApiState>,
    JsonBody(r): JsonBody<ActiveReq>,
) -> ApiResult<Json<Value>> {
    if !all(&s).iter().any(|t| t.id == r.id) {
        return Err(ApiError::not_found("no such theme"));
    }
    activate(&s, r.id.clone()).await?;
    s.emit(json!({ "type": "theme.changed", "id": r.id, "active": true }));
    Ok(Json(json!({ "ok": true })))
}
