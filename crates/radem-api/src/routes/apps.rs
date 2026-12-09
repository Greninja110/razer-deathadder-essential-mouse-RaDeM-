//! Anti-cheat list, running apps, autostart.
use crate::body::JsonBody;
use crate::error::{ApiError, ApiResult};
use crate::ApiState;
use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use radem_core::anticheat::{self, AntiCheatOverrides};
use serde::Deserialize;
use serde_json::{json, Value};

fn overrides(s: &ApiState) -> AntiCheatOverrides {
    s.data_dir
        .as_ref()
        .and_then(|d| std::fs::read_to_string(d.join("anticheat.json")).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn effective_list(o: &AntiCheatOverrides) -> Vec<String> {
    let builtin = anticheat::builtin();
    let set = builtin.effective(o);
    let mut v: Vec<String> = builtin
        .entries
        .iter()
        .map(|e| e.exe.to_ascii_lowercase())
        .chain(o.added.iter().map(|e| e.to_ascii_lowercase()))
        .filter(|e| set.matches(e))
        .collect();
    v.sort();
    v.dedup();
    v
}

pub async fn get_anticheat(State(s): State<ApiState>) -> Json<Value> {
    let o = overrides(&s);
    Json(
        json!({ "builtin": anticheat::builtin().entries, "added": o.added, "removed": o.removed, "effective": effective_list(&o) }),
    )
}

pub async fn set_anticheat(
    State(s): State<ApiState>,
    JsonBody(o): JsonBody<AntiCheatOverrides>,
) -> ApiResult<Json<Value>> {
    if o.added
        .iter()
        .chain(&o.removed)
        .any(|e| !e.to_ascii_lowercase().ends_with(".exe"))
    {
        return Err(ApiError::bad_request("entries must be .exe names"));
    }
    let path = s.data_dir()?.join("anticheat.json");
    let text = serde_json::to_string_pretty(&o).expect("overrides to json");
    radem_engine::store::write_atomic(&path, text.as_bytes())
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "IO", e.to_string()))?;
    let set = anticheat::builtin().effective(&o);
    s.call(move |e| e.set_anticheat(set)).await?;
    Ok(Json(json!({ "ok": true, "effective": effective_list(&o) })))
}

/// Executables that currently have a visible window (for the per-app link picker).
pub async fn running() -> ApiResult<Json<Vec<String>>> {
    #[cfg(windows)]
    {
        let apps = tokio::task::spawn_blocking(radem_engine::win::running_apps)
            .await
            .map_err(|e| {
                ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL", e.to_string())
            })?;
        Ok(Json(apps))
    }
    #[cfg(not(windows))]
    Ok(Json(vec![]))
}

#[derive(Deserialize)]
pub struct AutostartReq {
    enabled: bool,
}

/// Registers/unregisters the elevated logon task (needs the engine to be elevated).
pub async fn autostart(
    State(s): State<ApiState>,
    JsonBody(r): JsonBody<AutostartReq>,
) -> ApiResult<Json<Value>> {
    #[cfg(windows)]
    {
        let enabled = r.enabled;
        let res = tokio::task::spawn_blocking(move || -> std::io::Result<()> {
            let task = radem_engine::autostart::task_name(radem_brand::SLUG);
            if enabled {
                let exe = std::env::current_exe()?;
                let desc = format!("Starts the {} mouse engine at logon", radem_brand::NAME);
                radem_engine::autostart::register(&task, &exe, &desc)
            } else {
                radem_engine::autostart::unregister(&task)
            }
        })
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL", e.to_string()))?;
        res.map_err(|e| ApiError::new(StatusCode::FORBIDDEN, "AUTOSTART_FAILED", e.to_string()))?;
    }
    #[cfg(not(windows))]
    let _ = r.enabled;
    s.call(move |e| {
        let mut st = e.settings().clone();
        st.start_with_windows = r.enabled;
        e.update_settings(st)
    })
    .await??;
    Ok(Json(json!({ "ok": true })))
}
