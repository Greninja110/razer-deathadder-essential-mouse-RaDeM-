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
use xyz_engine::input::{InputSystem, Trigger};
use xyz_engine::store::FileStore;
use xyz_engine::{runtime, Engine};
use xyz_stats::{StatsService, StatsStore};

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

fn start_input(handle: &xyz_engine::EngineHandle) -> Arc<InputSystem> {
    #[cfg(windows)]
    let injector: Box<dyn xyz_engine::input::Injector> =
        Box::new(xyz_engine::input::win::SendInputInjector);
    #[cfg(not(windows))]
    let injector: Box<dyn xyz_engine::input::Injector> =
        Box::new(xyz_engine::input::FakeInjector::default());
    let h = handle.clone();
    let input = InputSystem::new(injector, move |i| h.input_async(i));
    handle.set_remap_sink({
        let input = input.clone();
        move |view| input.set_view(view)
    });
    #[cfg(windows)]
    {
        if let Err(e) = xyz_engine::input::win::start(input.clone()) {
            tracing::error!("input hook: {e}");
        }
        let i2 = input.clone();
        xyz_engine::win::set_panic_handler(move || {
            tracing::warn!("panic combo pressed: releasing keys, pausing remapping");
            i2.panic();
        });
    }
    input
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn start_stats(
    data: &std::path::Path,
    handle: &xyz_engine::EngineHandle,
    input: &Arc<InputSystem>,
) -> Arc<StatsService> {
    let store = match StatsStore::open(&data.join("stats.db")) {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("stats database: {e}; using a temporary one");
            StatsStore::open(&std::env::temp_dir().join(format!("{}-stats.db", xyz_brand::SLUG)))
                .expect("temporary stats database")
        }
    };
    let enabled = handle.call(|e| e.settings().stats.enabled).unwrap_or(true);
    let stats = Arc::new(StatsService::new(store, enabled));
    {
        let s = stats.clone();
        input.set_trigger_sink(move |t| {
            let now = now_ms();
            s.with(|c| match t {
                Trigger::Remap(b) => c.remap(b.name(), now),
                Trigger::Macro(id) => c.macro_run(&id, now),
            })
        });
    }
    #[cfg(windows)]
    {
        let s = stats.clone();
        xyz_engine::win::set_raw_mouse_handler(move |m| {
            let now = now_ms();
            s.with(|c| {
                const DOWN: [(u16, &str); 5] = [
                    (0x0001, "left"),
                    (0x0004, "right"),
                    (0x0010, "middle"),
                    (0x0040, "back"),
                    (0x0100, "forward"),
                ];
                for (flag, name) in DOWN {
                    if m.buttons & flag != 0 {
                        c.click(name, now);
                    }
                }
                if m.buttons & 0x0400 != 0 && m.wheel != 0 {
                    let notches = (m.wheel.unsigned_abs() as u32 / 120).max(1);
                    c.wheel(m.wheel > 0, notches, now);
                }
                if m.dx != 0 || m.dy != 0 {
                    c.movement(m.dx, m.dy, now);
                }
            })
        });
    }
    stats
}

/// Every second: update the stats context, count in-use time, send `stats.tick`;
/// every 5 minutes: write counters to the database.
fn start_stats_ticker(stats: Arc<StatsService>, handle: xyz_engine::EngineHandle, state: ApiState) {
    std::thread::Builder::new()
        .name("stats-tick".into())
        .spawn(move || {
            let mut since_flush = 0u32;
            loop {
                std::thread::sleep(std::time::Duration::from_secs(1));
                let Ok((status, cfg)) = handle.call(|e| (e.status(), e.settings().stats.clone()))
                else {
                    return;
                };
                let now = now_ms();
                stats.with(|c| {
                    c.set_enabled(cfg.enabled);
                    c.set_per_app(cfg.per_app);
                    c.set_context(xyz_stats::Context {
                        profile: status.active_profile.clone(),
                        app: status.foreground.clone(),
                        dpi: status.dpi.0,
                        stage: Some(status.stage),
                    });
                    c.tick(now);
                });
                if cfg.enabled {
                    state.emit(stats.live(now, local_offset_minutes()));
                }
                since_flush += 1;
                if since_flush >= 300 {
                    since_flush = 0;
                    if let Err(e) = stats.flush() {
                        tracing::warn!("stats flush: {e}");
                    }
                }
            }
        })
        .expect("spawn stats ticker");
}

/// Local time-zone offset from UTC in minutes.
fn local_offset_minutes() -> i32 {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
        let mut tz = TIME_ZONE_INFORMATION::default();
        let id = GetTimeZoneInformation(&mut tz);
        // 2 = daylight time in effect
        let bias = tz.Bias
            + if id == 2 {
                tz.DaylightBias
            } else {
                tz.StandardBias
            };
        -bias
    }
    #[cfg(not(windows))]
    0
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
    // Input remapping (hook + SendInput) and usage statistics.
    let input = start_input(&handle);
    let stats = start_stats(&data, &handle, &input);
    let mut state = ApiState::new(handle.clone(), Arc::from(token.as_str()));
    if let Ok(origin) = std::env::var("XYZ_DEV_ORIGIN") {
        tracing::warn!("development: also allowing browser origin {origin}");
        state = state.allow_origin(&origin);
    }
    let state = state
        .with_input(input.clone())
        .with_stats(stats.clone())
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
    start_stats_ticker(stats.clone(), handle.clone(), state.clone());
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

    input.panic(); // release anything still held before exiting
    if let Err(e) = stats.flush() {
        tracing::warn!("stats flush: {e}");
    }
    handle.stop();
    let _ = join.join();
    tracing::info!("engine stopped");
}
