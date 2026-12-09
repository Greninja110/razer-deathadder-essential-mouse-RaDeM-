//! Local HTTP + WebSocket API. Everything the GUI can do goes through here.
mod body;
pub mod error;
mod guard;
pub mod openapi;
mod routes;
mod server;
pub mod watch;

use axum::Router;
use radem_engine::EngineHandle;
use std::future::Future;
use std::sync::{Arc, RwLock};
use std::time::Instant;
use tokio::sync::broadcast;

pub use error::{ApiError, ApiResult};
pub use server::ApiServer;

/// Shared state for all handlers.
#[derive(Clone)]
pub struct ApiState {
    pub(crate) engine: EngineHandle,
    token: Arc<RwLock<Arc<str>>>,
    pub(crate) events: broadcast::Sender<Arc<str>>,
    pub(crate) started: Instant,
    pub(crate) machine_name: String,
    pub(crate) log_dir: Option<std::path::PathBuf>,
    pub(crate) data_dir: Option<std::path::PathBuf>,
    pub(crate) token_file: Option<std::path::PathBuf>,
    pub(crate) shutdown: Option<Arc<dyn Fn() + Send + Sync>>,
    pub(crate) input: Option<Arc<radem_engine::input::InputSystem>>,
    pub(crate) extra_origins: Vec<String>,
    pub(crate) stats: Option<Arc<radem_stats::StatsService>>,
    pub(crate) update: Arc<RwLock<radem_engine::update::UpdateStatus>>,
}

/// A new random API token (256 bits, hex).
pub fn generate_token() -> String {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).expect("OS random generator");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

impl ApiState {
    pub fn new(engine: EngineHandle, token: Arc<str>) -> Self {
        let (tx, _) = broadcast::channel(256);
        let events = tx.clone();
        engine.subscribe(move |ev| {
            if let Ok(json) = serde_json::to_string(ev) {
                let _ = events.send(Arc::from(json));
            }
        });
        Self {
            engine,
            token: Arc::new(RwLock::new(token)),
            events: tx,
            started: Instant::now(),
            machine_name: std::env::var("COMPUTERNAME")
                .unwrap_or_default()
                .to_ascii_lowercase(),
            log_dir: None,
            data_dir: None,
            token_file: None,
            shutdown: None,
            input: None,
            stats: None,
            extra_origins: Vec::new(),
            update: Arc::new(RwLock::new(radem_engine::update::UpdateStatus::unchecked(
                radem_brand::VERSION,
            ))),
        }
    }

    /// Records the result of an update check; announces `update.available` when newer.
    pub fn set_update(&self, status: radem_engine::update::UpdateStatus) {
        if status.available {
            self.emit(serde_json::json!({
                "type": "update.available",
                "version": status.latest,
                "url": status.url,
            }));
        }
        *self.update.write().unwrap_or_else(|e| e.into_inner()) = status;
    }

    pub fn engine_handle(&self) -> EngineHandle {
        self.engine.clone()
    }

    /// Enables the input endpoints (actions, macros, pause/panic); forwards input events.
    pub fn with_input(mut self, input: Arc<radem_engine::input::InputSystem>) -> Self {
        let tx = self.events.clone();
        input.set_event_sink(move |v| {
            let _ = tx.send(Arc::from(v.to_string()));
        });
        self.input = Some(input);
        self
    }

    /// Allows another browser origin (development only, e.g. the Vite dev server).
    pub fn allow_origin(mut self, origin: &str) -> Self {
        self.extra_origins.push(origin.to_string());
        self
    }

    /// Enables the statistics endpoints.
    pub fn with_stats(mut self, stats: Arc<radem_stats::StatsService>) -> Self {
        self.stats = Some(stats);
        self
    }

    /// Data directory, for `POST /v1/config/reload`.
    pub fn with_data_dir(mut self, dir: std::path::PathBuf) -> Self {
        self.data_dir = Some(dir);
        self
    }

    /// Where a rotated token is written.
    pub fn with_token_file(mut self, path: std::path::PathBuf) -> Self {
        self.token_file = Some(path);
        self
    }

    /// Called by `POST /v1/engine/shutdown`.
    pub fn on_shutdown(mut self, f: impl Fn() + Send + Sync + 'static) -> Self {
        self.shutdown = Some(Arc::new(f));
        self
    }

    /// Directory with engine logs (for `GET /v1/logs`).
    pub fn with_log_dir(mut self, dir: std::path::PathBuf) -> Self {
        self.log_dir = Some(dir);
        self
    }

    pub(crate) fn token_matches(&self, supplied: &str) -> bool {
        let t = self.token.read().unwrap_or_else(|e| e.into_inner());
        // Constant-time comparison.
        let (a, b) = (t.as_bytes(), supplied.as_bytes());
        a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
    }

    /// The data directory, or a 501 error when there is none.
    pub(crate) fn data_dir(&self) -> ApiResult<&std::path::Path> {
        self.data_dir.as_deref().ok_or_else(|| {
            ApiError::new(
                axum::http::StatusCode::NOT_IMPLEMENTED,
                "NO_DATA_DIR",
                "no data directory configured",
            )
        })
    }

    /// Broadcasts an API-level event (one the engine doesn't produce itself).
    pub fn emit(&self, event: serde_json::Value) {
        let _ = self.events.send(Arc::from(event.to_string()));
    }

    /// Calls `f` with every event (engine and API events) as JSON, on a helper thread.
    pub fn subscribe_json(&self, f: impl Fn(&str) + Send + 'static) {
        let mut rx = self.events.subscribe();
        std::thread::spawn(move || loop {
            match rx.blocking_recv() {
                Ok(j) => f(&j),
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => return,
            }
        });
    }

    pub(crate) fn set_token(&self, token: Arc<str>) {
        *self.token.write().unwrap_or_else(|e| e.into_inner()) = token;
    }

    /// Runs `f` on the engine thread without blocking the async runtime.
    pub(crate) async fn call<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut radem_engine::Engine) -> T + Send + 'static,
    ) -> ApiResult<T> {
        let h = self.engine.clone();
        tokio::task::spawn_blocking(move || h.call(f))
            .await
            .map_err(|e| {
                ApiError::new(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "INTERNAL",
                    e.to_string(),
                )
            })?
            .map_err(ApiError::from)
    }
}

/// Builds the router.
pub fn router(state: ApiState) -> Router {
    routes::router(state.clone())
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            guard::guard,
        ))
        .with_state(state)
}

/// Serves the API on `listener` until `shutdown` resolves.
pub async fn serve(
    listener: tokio::net::TcpListener,
    state: ApiState,
    shutdown: impl Future<Output = ()> + Send + 'static,
) {
    let app = router(state);
    if let Err(e) = axum::serve(listener, app)
        .with_graceful_shutdown(shutdown)
        .await
    {
        tracing::error!("api server: {e}");
    }
}
