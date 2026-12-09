use super::ok;
use crate::body::{from_value, merge_patch, JsonBody};
use crate::error::{ApiError, ApiResult};
use crate::ApiState;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use radem_core::settings::{Api, AppLink, Settings};
use serde_json::Value;

async fn current(s: &ApiState) -> ApiResult<Settings> {
    s.call(|e| e.settings().clone()).await
}

async fn save(s: &ApiState, new: Settings) -> ApiResult<()> {
    s.call(move |e| e.update_settings(new)).await??;
    Ok(())
}

pub async fn get_all(State(s): State<ApiState>) -> ApiResult<Json<Settings>> {
    Ok(Json(current(&s).await?))
}

pub async fn patch(
    State(s): State<ApiState>,
    JsonBody(patch): JsonBody<Value>,
) -> ApiResult<Json<Settings>> {
    let mut v = serde_json::to_value(current(&s).await?).expect("settings to json");
    merge_patch(&mut v, &patch);
    let new: Settings = from_value(v)?;
    let out = new.clone();
    save(&s, new).await?;
    Ok(Json(out))
}

pub async fn set_api(
    State(s): State<ApiState>,
    JsonBody(api): JsonBody<Api>,
) -> ApiResult<Json<Value>> {
    let mut settings = current(&s).await?;
    if api.port != settings.api.port || api.lan.enabled != settings.api.lan.enabled {
        let ip = if api.lan.enabled {
            "0.0.0.0"
        } else {
            "127.0.0.1"
        };
        if api.port != settings.api.port && std::net::TcpListener::bind((ip, api.port)).is_err() {
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                "PORT_IN_USE",
                format!("port {} is already in use", api.port),
            ));
        }
    }
    settings.api = api;
    save(&s, settings).await?;
    Ok(ok())
}

pub async fn links(State(s): State<ApiState>) -> ApiResult<Json<Vec<AppLink>>> {
    Ok(Json(current(&s).await?.app_links))
}

pub async fn add_link(
    State(s): State<ApiState>,
    JsonBody(link): JsonBody<AppLink>,
) -> ApiResult<impl IntoResponse> {
    let mut settings = current(&s).await?;
    if settings.link_for_exe(&link.exe).is_some() {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "CONFLICT",
            format!("{} is already linked", link.exe),
        ));
    }
    settings.app_links.push(link.clone());
    save(&s, settings).await?;
    Ok((StatusCode::CREATED, Json(link)))
}

pub async fn replace_link(
    State(s): State<ApiState>,
    Path(exe): Path<String>,
    JsonBody(mut link): JsonBody<AppLink>,
) -> ApiResult<Json<AppLink>> {
    let mut settings = current(&s).await?;
    let slot = settings
        .app_links
        .iter_mut()
        .find(|l| l.exe.eq_ignore_ascii_case(&exe))
        .ok_or_else(|| ApiError::not_found(format!("{exe} is not linked")))?;
    link.exe = slot.exe.clone();
    *slot = link.clone();
    save(&s, settings).await?;
    Ok(Json(link))
}

pub async fn delete_link(
    State(s): State<ApiState>,
    Path(exe): Path<String>,
) -> ApiResult<StatusCode> {
    let mut settings = current(&s).await?;
    let before = settings.app_links.len();
    settings
        .app_links
        .retain(|l| !l.exe.eq_ignore_ascii_case(&exe));
    if settings.app_links.len() == before {
        return Err(ApiError::not_found(format!("{exe} is not linked")));
    }
    save(&s, settings).await?;
    Ok(StatusCode::NO_CONTENT)
}
