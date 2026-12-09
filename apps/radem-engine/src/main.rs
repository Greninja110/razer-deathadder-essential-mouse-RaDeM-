//! radem-engine: the headless background process.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cli;

use radem_api::watch::ConfigWatcher;
use radem_api::{ApiServer, ApiState};
use radem_core::anticheat::{self, AntiCheatOverrides};
use radem_core::settings::Api;
use radem_engine::hotplug::Hotplug;
use radem_engine::input::{InputSystem, Trigger};
use radem_engine::store::FileStore;
use radem_engine::{runtime, Engine};
use radem_stats::{StatsService, StatsStore};
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn data_dir(arg: Option<PathBuf>) -> PathBuf {
    if let Some(p) = arg {
        return p;
    }
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join(radem_brand::SLUG);
    // The project was called "xyz" before it became RaDeM: bring that data along once.
    match radem_engine::store::migrate_from(&dir, &base.join(LEGACY_SLUG)) {
        Ok(true) => eprintln!("copied settings from %APPDATA%\\{LEGACY_SLUG}"),
        Ok(false) => {}
        Err(e) => eprintln!("could not copy old settings: {e}"),
    }
    dir
}

/// The app's earlier name; its data folder is migrated once.
const LEGACY_SLUG: &str = "xyz";

/// Asks a running engine (found through `data`'s settings and token) to exit, and waits
/// up to 5 s for it to stop listening. Ok(false) if none was running.
fn quit_running(data: &std::path::Path) -> std::io::Result<bool> {
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpStream};
    let port = std::fs::read_to_string(data.join("settings.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<radem_core::settings::Settings>(&t).ok())
        .map(|s| s.api.port)
        .unwrap_or_else(|| radem_core::settings::Settings::default().api.port);
    let token = std::fs::read_to_string(data.join("token")).unwrap_or_default();
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut c) = TcpStream::connect_timeout(&addr, Duration::from_secs(2)) else {
        return Ok(false);
    };
    c.set_read_timeout(Some(Duration::from_secs(3)))?;
    c.write_all(cli::shutdown_request(port, token.trim()).as_bytes())?;
    let mut reply = String::new();
    let _ = c.read_to_string(&mut reply);
    if !reply.starts_with("HTTP/1.1 2") {
        return Err(std::io::Error::other(format!(
            "engine refused to stop: {}",
            reply.lines().next().unwrap_or("no reply")
        )));
    }
    for _ in 0..50 {
        std::thread::sleep(Duration::from_millis(100));
        if TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_err() {
            return Ok(true);
        }
    }
    Ok(true)
}

/// `--install`, `--uninstall`, `--quit`. Returns the process exit code.
#[cfg(windows)]
fn run_command(cmd: cli::Command, data: &std::path::Path) -> i32 {
    use radem_engine::autostart;
    let task = autostart::task_name(radem_brand::SLUG);
    let report = |what: &str, r: std::io::Result<()>| match r {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{what}: {e}");
            1
        }
    };
    match cmd {
        cli::Command::Run => 0,
        cli::Command::Quit => report("quit", quit_running(data).map(|_| ())),
        cli::Command::Install => {
            let exe = match std::env::current_exe() {
                Ok(e) => e,
                Err(e) => return report("install", Err(e)),
            };
            let desc = format!("Starts the {} mouse engine at sign-in.", radem_brand::NAME);
            if report("register task", autostart::register(&task, &exe, &desc)) != 0 {
                return 1;
            }
            // Replace a non-elevated engine (if any) with the elevated one from the task.
            let _ = quit_running(data);
            report("start task", autostart::run_now(&task))
        }
        cli::Command::Uninstall => {
            let _ = quit_running(data);
            if autostart::is_registered(&task) {
                let _ = report("remove task", autostart::unregister(&task));
            }
            let _ = radem_engine::firewall::sync(radem_brand::NAME, false, 0);
            0
        }
    }
}

/// Once a day (if enabled and a repository is configured), checks GitHub for a newer
/// release and records the result; the last result is kept in `update.json`.
fn start_update_checker(data: PathBuf, handle: radem_engine::EngineHandle, state: ApiState) {
    use radem_engine::update::{self, UpdateStatus};
    let Some(url) = update::api_url(radem_brand::REPOSITORY) else {
        return;
    };
    let file = data.join("update.json");
    let saved: Option<(u64, update::Release)> = std::fs::read_to_string(&file)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| {
            Some((
                v.get("checkedAt")?.as_u64()?,
                update::Release {
                    version: v.get("latest")?.as_str()?.into(),
                    url: v.get("url")?.as_str()?.into(),
                },
            ))
        });
    let mut last = saved.as_ref().map(|(t, _)| *t);
    if let Some((t, r)) = saved {
        state.set_update(UpdateStatus::checked(radem_brand::VERSION, r, t));
    }
    let _ = std::thread::Builder::new()
        .name("update-check".into())
        .spawn(move || {
            std::thread::sleep(Duration::from_secs(60)); // don't slow down sign-in
            loop {
                let enabled = handle
                    .call(|e| e.settings().updates.check_daily)
                    .unwrap_or(false);
                if enabled && update::due(last, now_ms()) {
                    #[cfg(windows)]
                    {
                        let ua = format!("{}/{}", radem_brand::SLUG, radem_brand::VERSION);
                        match update::fetch(&url, &ua).map(|b| update::parse_release(&b)) {
                            Ok(Some(r)) => {
                                let st = UpdateStatus::checked(radem_brand::VERSION, r, now_ms());
                                let _ = radem_engine::store::write_atomic(
                                    &file,
                                    serde_json::to_string(&st).unwrap_or_default().as_bytes(),
                                );
                                tracing::info!("update check: latest {:?}", st.latest);
                                state.set_update(st);
                            }
                            Ok(None) => tracing::warn!("update check: unexpected reply"),
                            Err(e) => tracing::info!("update check failed: {e}"),
                        }
                    }
                    last = Some(now_ms()); // also after failures: retry tomorrow
                }
                std::thread::sleep(Duration::from_secs(3600));
            }
        });
}

fn log_dir(data: &std::path::Path) -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(|p| PathBuf::from(p).join(radem_brand::SLUG).join("logs"))
        .unwrap_or_else(|| data.join("logs"))
}

#[cfg(windows)]
fn single_instance() -> bool {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    let name = HSTRING::from(format!("Local\\{}-engine", radem_brand::SLUG));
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
    let t = radem_api::generate_token();
    if let Err(e) = radem_engine::store::write_atomic(path, t.as_bytes()) {
        tracing::error!("could not save the API token: {e}");
    }
    t
}

fn sync_firewall(api: &Api) {
    #[cfg(windows)]
    if let Err(e) = radem_engine::firewall::sync(radem_brand::NAME, api.lan.enabled, api.port) {
        if api.lan.enabled {
            tracing::warn!("firewall rule not updated (engine not elevated?): {e}");
        }
    }
    #[cfg(not(windows))]
    let _ = api;
}

fn start_input(handle: &radem_engine::EngineHandle) -> Arc<InputSystem> {
    #[cfg(windows)]
    let injector: Box<dyn radem_engine::input::Injector> =
        Box::new(radem_engine::input::win::SendInputInjector);
    #[cfg(not(windows))]
    let injector: Box<dyn radem_engine::input::Injector> =
        Box::new(radem_engine::input::FakeInjector::default());
    let h = handle.clone();
    let input = InputSystem::new(injector, move |i| h.input_async(i));
    handle.set_remap_sink({
        let input = input.clone();
        move |view| input.set_view(view)
    });
    #[cfg(windows)]
    {
        if let Err(e) = radem_engine::input::win::start(input.clone()) {
            tracing::error!("input hook: {e}");
        }
        let i2 = input.clone();
        radem_engine::win::set_panic_handler(move || {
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
    handle: &radem_engine::EngineHandle,
    input: &Arc<InputSystem>,
) -> Arc<StatsService> {
    let store = match StatsStore::open(&data.join("stats.db")) {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("stats database: {e}; using a temporary one");
            StatsStore::open(&std::env::temp_dir().join(format!("{}-stats.db", radem_brand::SLUG)))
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
        radem_engine::win::set_raw_mouse_handler(move |m| {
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
fn start_stats_ticker(
    stats: Arc<StatsService>,
    handle: radem_engine::EngineHandle,
    state: ApiState,
) {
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
                    c.set_context(radem_stats::Context {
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
    radem_engine::win::quit();
}

fn main() {
    let args = match cli::parse(&std::env::args().collect::<Vec<_>>()) {
        Ok(a) => a,
        Err(e) => {
            eprintln!(
                "{e}\nusage: {} [--data-dir <folder>] [--install | --uninstall | --quit]",
                radem_brand::exe("engine")
            );
            std::process::exit(2);
        }
    };
    let data = data_dir(args.data_dir);
    #[cfg(windows)]
    if args.command != cli::Command::Run {
        std::process::exit(run_command(args.command, &data));
    }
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
            tracing_subscriber::EnvFilter::try_from_env("RADEM_LOG")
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
        radem_brand::NAME,
        radem_brand::VERSION,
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
    if let Ok(origin) = std::env::var("RADEM_DEV_ORIGIN") {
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
    start_update_checker(data.clone(), handle.clone(), state.clone());
    let _watcher = match ConfigWatcher::start(state) {
        Ok(w) => Some(w),
        Err(e) => {
            tracing::error!("config watcher: {e}");
            None
        }
    };

    // Device scans: once now, then (debounced) whenever Windows reports a device change.
    let hotplug = Arc::new(Mutex::new(Hotplug::new(
        radem_proto::device_def::builtin_devices(),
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
    if let Err(e) = radem_engine::win::run(handle.clone(), move || {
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
