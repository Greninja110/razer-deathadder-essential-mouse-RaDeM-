use crate::error::{ApiError, ApiResult};
use crate::ApiState;
use axum::extract::State;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

mod apps;
mod config;
mod control;
mod device;
mod events;
mod input;
mod macros;
mod profiles;
mod settings;
mod stats;
mod system;
mod themes;

/// `?persist=false` makes a change temporary (default: saved).
#[derive(Deserialize)]
pub struct PersistQ {
    pub persist: Option<bool>,
}

impl PersistQ {
    pub fn persist(&self) -> bool {
        self.persist.unwrap_or(true)
    }
}

pub fn router(_state: ApiState) -> Router<ApiState> {
    Router::new()
        .route("/v1/health", get(health))
        .route("/v1/status", get(status))
        .route("/v1/openapi.json", get(openapi))
        .route("/docs", get(docs))
        // profiles
        .route("/v1/profiles", get(profiles::list).post(profiles::create))
        .route("/v1/profiles/import", post(profiles::import))
        .route("/v1/profiles/next", post(profiles::next))
        .route("/v1/profiles/previous", post(profiles::previous))
        .route(
            "/v1/profiles/{id}",
            get(profiles::get_one)
                .put(profiles::replace)
                .patch(profiles::patch)
                .delete(profiles::delete),
        )
        .route("/v1/profiles/{id}/activate", post(profiles::activate))
        .route("/v1/profiles/{id}/duplicate", post(profiles::duplicate))
        .route("/v1/profiles/{id}/export", get(profiles::export))
        .route("/v1/profiles/{id}/stages", put(profiles::stages))
        .route("/v1/profiles/{id}/bindings", get(profiles::bindings))
        .route(
            "/v1/profiles/{id}/bindings/{layer}/{button}",
            put(profiles::set_binding).delete(profiles::remove_binding),
        )
        // live control
        .route("/v1/dpi", get(input::get_dpi).put(input::set_dpi))
        .route("/v1/dpi/stage", put(input::set_stage))
        .route("/v1/dpi/stage/{op}", post(input::stage_op))
        .route(
            "/v1/polling",
            get(input::get_polling).put(input::set_polling),
        )
        .route("/v1/lighting", get(input::get_lighting))
        .route("/v1/lighting/off", post(input::lights_off))
        .route("/v1/lighting/on", post(input::lights_on))
        .route("/v1/lighting/{zone}", put(input::set_zone))
        // macros
        .route("/v1/macros", get(macros::list).post(macros::create))
        .route("/v1/macros/record/start", post(control::record_start))
        .route("/v1/macros/record/stop", post(control::record_stop))
        .route("/v1/macros/{id}/run", post(control::run_macro))
        .route("/v1/macros/{id}/stop", post(control::stop_macro))
        // input control
        .route("/v1/input", get(control::status))
        .route("/v1/actions/execute", post(control::execute))
        .route("/v1/remap/pause", post(control::pause))
        .route("/v1/remap/resume", post(control::resume))
        .route("/v1/panic", post(control::panic))
        // statistics
        .route("/v1/stats", get(stats::query).delete(stats::clear))
        .route("/v1/stats/summary", get(stats::summary))
        .route("/v1/stats/export", get(stats::export))
        .route(
            "/v1/macros/{id}",
            get(macros::get_one)
                .put(macros::replace)
                .delete(macros::delete),
        )
        // settings
        .route(
            "/v1/settings",
            get(settings::get_all).patch(settings::patch),
        )
        .route("/v1/settings/api", put(settings::set_api))
        .route(
            "/v1/app-links",
            get(settings::links).post(settings::add_link),
        )
        .route(
            "/v1/app-links/{exe}",
            put(settings::replace_link).delete(settings::delete_link),
        )
        // device & config
        .route("/v1/device", get(device::info))
        .route("/v1/device/reapply", post(device::reapply))
        .route("/v1/devices/definitions", get(device::definitions))
        .route("/v1/themes", get(themes::list).post(themes::create))
        .route("/v1/themes/active", put(themes::set_active))
        .route(
            "/v1/themes/{id}",
            get(themes::get_one)
                .put(themes::replace)
                .delete(themes::delete),
        )
        .route(
            "/v1/anticheat",
            get(apps::get_anticheat).put(apps::set_anticheat),
        )
        .route("/v1/apps/running", get(apps::running))
        .route("/v1/settings/autostart", post(apps::autostart))
        .route("/v1/config", get(config::get_all))
        .route("/v1/config/reload", post(system::reload))
        .route("/v1/token/rotate", post(system::rotate_token))
        .route("/v1/logs", get(system::logs))
        .route("/v1/engine/shutdown", post(system::shutdown))
        .route("/v1/update", get(system::update))
        .route("/v1/events", get(events::ws))
        .fallback(not_found)
}

async fn not_found() -> ApiError {
    ApiError::not_found("no such endpoint")
}

async fn health(State(s): State<ApiState>) -> Json<Value> {
    Json(
        json!({ "name": radem_brand::NAME, "version": radem_brand::VERSION, "uptimeSecs": s.started.elapsed().as_secs() }),
    )
}

async fn status(State(s): State<ApiState>) -> ApiResult<Json<radem_engine::Status>> {
    Ok(Json(s.call(|e| e.status()).await?))
}

/// Runs an engine input and maps its error.
pub async fn run_input(s: &ApiState, input: radem_engine::Input) -> ApiResult<()> {
    s.call(move |e| e.handle(input))
        .await?
        .map_err(ApiError::from)
}

pub fn ok() -> Json<Value> {
    Json(json!({ "ok": true }))
}

async fn openapi() -> Json<Value> {
    Json(crate::openapi::spec())
}

async fn docs() -> axum::response::Html<&'static str> {
    axum::response::Html(crate::openapi::DOCS_HTML)
}
