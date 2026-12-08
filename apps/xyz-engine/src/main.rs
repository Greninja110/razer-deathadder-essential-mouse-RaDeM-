//! xyz-engine: the headless background process.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use xyz_api::watch::ConfigWatcher;
use xyz_api::{ApiServer, ApiState};
use xyz_core::anticheat::{self, AntiCheatOverrides};
use xyz_core::settings::Api;
use xyz_engine::hotplug::Hotplug;
use xyz_engine::store::FileStore;
use xyz_engine::{runtime, Engine};

fn data_dir() -> PathBuf {
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--data-dir") {
        if let Some(p) = args.get(i + 1) {
            return PathBuf::from(p);
        }
    }
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join(xyz_brand::SLUG)
}

fn log_dir(data: &std::path::Path) -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(|p| PathBuf::from(p).join(xyz_brand::SLUG).join("logs"))
        .unwrap_or_else(|| data.join("logs"))
}

#[cfg(windows)]
fn single_instance() -> bool {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    let name = HSTRING::from(format!("Local\\{}-engine", xyz_brand::SLUG));
    match unsafe { CreateMutexW(None, true, &name) } {
        // The handle is intentionally leaked: it lives as long as the process.
        Ok(_h) => (unsafe { GetLastError() }) != ERROR_ALREADY_EXISTS,
        Err(_) => false,
    }
}

/// Reads the API token, creating a random one on first run.
fn load_or_create_token(path: &std::path::Path) -> String {
    if let Ok(t) = std::fs::read_to_string(path) {
        let t = t.trim().to_string();
        if t.len() >= 32 {
            return t;
        }
    }
    let t = xyz_api::generate_token();
    if let Err(e) = xyz_engine::store::write_atomic(path, t.as_bytes()) {
        tracing::error!("could not save the API token: {e}");
    }
    t
}

fn sync_firewall(api: &Api) {
    #[cfg(windows)]
    if let Err(e) = xyz_engine::firewall::sync(xyz_brand::NAME, api.lan.enabled, api.port) {
        if api.lan.enabled {
            tracing::warn!("firewall rule not updated (engine not elevated?): {e}");
        }
    }
    #[cfg(not(windows))]
    let _ = api;
}

fn request_quit() {
    tracing::info!("shutdown requested through the API");
    #[cfg(windows)]
    xyz_engine::win::quit();
}

fn main() {
    let data = data_dir();
    let logs = log_dir(&data);
    let appender = tracing_appender::rolling::Builder::new()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix("engine")
        .filename_suffix("log")
        .max_log_files(7)
        .build(&logs)
        .expect("log directory");
    let (writer, _guard) = tracing_appender::non_blocking(appender);
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("XYZ_LOG")
                .unwrap_or_else(|_| "info".into()),
        )
        .with_writer(writer)
        .with_ansi(false)
        .init();

    #[cfg(windows)]
    if !single_instance() {
        tracing::info!("another engine is already running; exiting");
        return;
    }
    tracing::info!(
        "{} engine {} starting, data dir {}",
        xyz_brand::NAME,
        xyz_brand::VERSION,
        data.display()
    );

    let store = FileStore::new(&data);
    let (snap, problems) = store.load();
    for p in &problems {
        tracing::warn!("config problem: {p}");
    }
    let overrides: AntiCheatOverrides = std::fs::read_to_string(data.join("anticheat.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let guard_list = anticheat::builtin().effective(&overrides);

    let engine = Engine::new(snap, Box::new(store), guard_list);
    let (handle, join) = runtime::spawn(engine);

    // Local API (+ optional LAN), following port changes live.
    let token_file = data.join("token");
    let token = load_or_create_token(&token_file);
    let state = ApiState::new(handle.clone(), Arc::from(token.as_str()))
        .with_data_dir(data.clone())
        .with_log_dir(logs.clone())
        .with_token_file(token_file)
        .on_shutdown(request_quit);
    let api_settings = handle
        .call(|e| e.settings().api.clone())
        .expect("engine running");
    let _server = match ApiServer::start(state.clone(), &api_settings) {
        Ok(server) => {
            if api_settings.lan.enabled {
                sync_firewall(&api_settings);
            }
            server.on_applied(sync_firewall);
            Some(server)
        }
        Err(e) => {
            tracing::error!("API could not listen on port {}: {e}", api_settings.port);
            None
        }
    };
    let _watcher = match ConfigWatcher::start(state) {
        Ok(w) => Some(w),
        Err(e) => {
            tracing::error!("config watcher: {e}");
            None
        }
    };

    // Device scans: once now, then (debounced) whenever Windows reports a device change.
    let hotplug = Arc::new(Mutex::new(Hotplug::new(
        xyz_proto::device_def::builtin_devices(),
    )));
    let scan = {
        let handle = handle.clone();
        let hotplug = hotplug.clone();
        move || {
            let hotplug = hotplug.clone();
            handle.post(move |e| hotplug.lock().unwrap_or_else(|p| p.into_inner()).scan(e));
        }
    };
    scan();
    let (kick_tx, kick_rx) = mpsc::channel::<()>();
    std::thread::Builder::new()
        .name("rescan-debounce".into())
        .spawn(move || {
            while kick_rx.recv().is_ok() {
                // Let the device finish enumerating, and swallow bursts of notifications.
                std::thread::sleep(Duration::from_millis(400));
                while kick_rx.try_recv().is_ok() {}
                scan();
            }
        })
        .expect("spawn debounce thread");
    let kick = Mutex::new(kick_tx);

    #[cfg(windows)]
    if let Err(e) = xyz_engine::win::run(handle.clone(), move || {
        let _ = kick.lock().unwrap_or_else(|p| p.into_inner()).send(());
    }) {
        tracing::error!("watchers failed: {e}");
    }

    handle.stop();
    let _ = join.join();
    tracing::info!("engine stopped");
}
