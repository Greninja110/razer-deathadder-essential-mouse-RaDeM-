//! A full API server over a simulated DeathAdder Essential, for working on Studio without
//! touching the real mouse. Data lives in `target/mock-engine`; nothing is injected.
//!
//!     cargo run -p radem-api --example mock_engine
//!     (then in apps/radem-studio: set RADEM_DATA_DIR=<repo>\target\mock-engine && npm run tauri dev)
use radem_api::{serve, ApiState};
use radem_core::anticheat::AntiCheatSet;
use radem_core::profile::{Effect, Profile, Stage, ZoneLighting};
use radem_core::settings::{AppLink, Settings};
use radem_engine::input::{FakeInjector, InputSystem};
use radem_engine::{runtime, Engine, Input, MemPersist, Snapshot};
use radem_proto::device_def::builtin_devices;
use radem_proto::mock::MockMouse;
use radem_stats::{Row, StatsService, StatsStore};
use std::sync::Arc;

const PORT: u16 = 29822;
const TOKEN: &str = "mock-token-0123456789abcdef";

fn profiles() -> Vec<Profile> {
    let mut work = Profile::new("work", "Work");
    work.performance.stages = vec![Stage::new(800), Stage::new(1600), Stage::new(3200)];
    work.performance.active_stage = 1;
    work.lighting.zones.insert(
        "logo".into(),
        ZoneLighting {
            effect: Effect::Static,
            brightness: 70,
        },
    );
    work.bindings = serde_json::from_value(serde_json::json!({
        "standard": {
            "back": {"type": "keys", "keys": ["Ctrl", "C"], "mode": "tap"},
            "forward": {"type": "keys", "keys": ["Ctrl", "V"], "mode": "tap"},
            "middle": {"type": "hypershift"}
        },
        "hypershift": { "wheelUp": {"type": "media", "key": "volumeUp"} }
    }))
    .unwrap();

    let mut game = Profile::new("game", "Game");
    game.performance.stages = vec![Stage::new(400), Stage::new(800), Stage::new(1600)];
    game.lighting.zones.insert(
        "logo".into(),
        ZoneLighting {
            effect: Effect::Breathing,
            brightness: 100,
        },
    );
    let mut night = Profile::new("night", "Night reading");
    night.lighting.zones.insert(
        "logo".into(),
        ZoneLighting {
            effect: Effect::Off,
            brightness: 0,
        },
    );
    vec![work, game, night]
}

fn seed_stats(store: &StatsStore) {
    let now_h = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        / 3600;
    let mut rows = vec![];
    for d in 0..40u64 {
        for h in [10u64, 14, 21] {
            let hour = now_h - d * 24 - (now_h % 24) + h;
            if hour > now_h {
                continue;
            }
            let k = ((d * 7 + h) % 11) as f64;
            let row = |profile: &str, app: &str, metric: &str, key: &str, value: f64| Row {
                hour,
                profile: profile.into(),
                app: app.into(),
                metric: metric.into(),
                key: key.into(),
                value,
            };
            let (p, app) = if h == 21 {
                ("game", "cs2.exe")
            } else {
                ("work", if h == 10 { "code.exe" } else { "chrome.exe" })
            };
            rows.push(row(p, app, "click", "left", 300.0 + k * 90.0));
            rows.push(row(p, app, "click", "right", 60.0 + k * 12.0));
            rows.push(row(p, app, "click", "back", 10.0 + k * 3.0));
            rows.push(row(p, app, "wheel", "down", 200.0 + k * 20.0));
            rows.push(row(p, app, "distance", "", 18.0 + k * 2.5));
            rows.push(row(p, app, "activeMinutes", "", 35.0 + k));
            rows.push(row(p, app, "profileSecs", "", 2100.0 + k * 60.0));
            rows.push(row(p, app, "peakCps", "", 6.0 + k));
        }
    }
    store.add(&rows).unwrap();
}

#[tokio::main]
async fn main() {
    let dir = std::env::current_dir()
        .unwrap()
        .join("target")
        .join("mock-engine");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("token"), TOKEN).unwrap();

    let mut settings = Settings {
        active_profile: Some("work".into()),
        ..Default::default()
    };
    settings.api.port = PORT;
    settings.app_links = vec![AppLink {
        exe: "cs2.exe".into(),
        profile: "game".into(),
        disable_remap: false,
    }];
    std::fs::write(
        dir.join("settings.json"),
        serde_json::to_string_pretty(&settings).unwrap(),
    )
    .unwrap();

    let snap = Snapshot {
        settings,
        profiles: profiles(),
        macros: vec![],
    };
    let mut engine = Engine::new(
        snap,
        Box::new(MemPersist::default()),
        AntiCheatSet::default(),
    );
    engine.set_timing(radem_proto::device::Timing::instant());
    let (handle, _join) = runtime::spawn(engine);
    let def = builtin_devices()
        .into_iter()
        .find(|d| d.pid == 0x0098)
        .unwrap();
    let mouse = MockMouse::new(&def);
    handle
        .input(Input::DeviceConnected {
            def: Box::new(def),
            transport: Box::new(mouse),
        })
        .unwrap()
        .unwrap();

    let db = dir.join("stats.db");
    let _ = std::fs::remove_file(&db);
    let store = StatsStore::open(&db).unwrap();
    seed_stats(&store);
    let stats = Arc::new(StatsService::new(store, true));

    // Input system over a fake injector (nothing reaches the real PC). For UI work,
    // RADEM_MOCK_HOLD=back,middle keeps those buttons "pressed" (button.pressed events).
    let e2 = handle.clone();
    let input = InputSystem::new(Box::new(FakeInjector::default()), move |i| {
        e2.input_async(i)
    });
    if let Ok(list) = std::env::var("RADEM_MOCK_HOLD") {
        let input = input.clone();
        std::thread::spawn(move || loop {
            for name in list.split(',') {
                if let Ok(b) = serde_json::from_value(serde_json::json!(name.trim())) {
                    input.on_button(b, true);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        });
    }

    let state = ApiState::new(handle, Arc::from(TOKEN))
        .with_input(input)
        .with_data_dir(dir.clone())
        .with_stats(stats)
        .allow_origin("http://localhost:1420");
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", PORT))
        .await
        .unwrap();
    println!(
        "mock engine on http://127.0.0.1:{PORT}  data {}",
        dir.display()
    );
    serve(listener, state, std::future::pending()).await;
}
