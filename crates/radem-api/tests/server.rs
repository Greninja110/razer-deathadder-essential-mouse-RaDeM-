//! Seam S5: the server manager (live port/LAN switching) and the config-file watcher.
mod common;
use radem_api::{ApiServer, ApiState};
use radem_core::settings::{Api, Lan};
use std::io::{Read, Write};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// Minimal blocking HTTP GET; returns the status code, or None if nothing listens.
fn get(port: u16, path: &str) -> Option<u16> {
    let mut s = std::net::TcpStream::connect_timeout(
        &([127, 0, 0, 1], port).into(),
        Duration::from_millis(300),
    )
    .ok()?;
    s.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    write!(s, "GET {path} HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {}\r\nConnection: close\r\n\r\n", common::TOKEN).ok()?;
    let mut buf = String::new();
    s.read_to_string(&mut buf).ok()?;
    buf.split(' ').nth(1)?.parse().ok()
}

fn wait_until(mut f: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(3);
    while Instant::now() < end {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

fn api(port: u16, lan: bool) -> Api {
    Api {
        port,
        lan: Lan { enabled: lan },
    }
}

fn state() -> (ApiState, radem_engine::EngineHandle) {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let s = rt.block_on(common::start());
    (
        ApiState::new(s.engine.clone(), Arc::from(common::TOKEN)),
        s.engine,
    )
}

#[test]
fn switches_ports_live_and_keeps_the_old_one_on_failure() {
    let (st, _engine) = state();
    let (a, b) = (free_port(), free_port());
    let server = ApiServer::start(st, &api(a, false)).unwrap();
    assert_eq!(get(a, "/v1/status"), Some(200));

    server.apply(&api(b, false)).unwrap();
    assert!(wait_until(|| get(b, "/v1/health") == Some(200)));
    assert!(
        wait_until(|| get(a, "/v1/health").is_none()),
        "old port released"
    );

    let busy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let busy_port = busy.local_addr().unwrap().port();
    assert!(server.apply(&api(busy_port, false)).is_err());
    assert_eq!(get(b, "/v1/health"), Some(200), "still on the old port");
    assert_eq!(server.port(), b);

    // LAN on, same port: rebinds on all interfaces; loopback still works.
    server.apply(&api(b, true)).unwrap();
    assert!(wait_until(|| get(b, "/v1/health") == Some(200)));
    assert!(server.lan());
    server.stop();
    assert!(wait_until(|| get(b, "/v1/health").is_none()));
}

#[test]
fn follows_port_changes_made_through_settings() {
    let (st, engine) = state();
    let (a, b) = (free_port(), free_port());
    let server = ApiServer::start(st, &api(a, false)).unwrap();
    engine
        .call(move |e| {
            let mut s = e.settings().clone();
            s.api.port = b;
            e.update_settings(s)
        })
        .unwrap()
        .unwrap();
    assert!(wait_until(|| get(b, "/v1/health") == Some(200)));
    assert_eq!(server.port(), b);
}

#[test]
fn hand_edited_files_are_picked_up() {
    let dir = std::env::temp_dir().join(format!("radem-watch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("profiles")).unwrap();
    let (st, engine) = state();
    let st = st.with_data_dir(dir.clone());
    let events = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let ev2 = events.clone();
    st.subscribe_json(move |j| ev2.lock().unwrap().push(j.to_string()));
    let _w = radem_api::watch::ConfigWatcher::start(st).unwrap();

    std::fs::write(
        dir.join("profiles").join("hand.json"),
        r#"{ "id": "hand", "name": "Hand made" }"#,
    )
    .unwrap();
    assert!(wait_until(|| engine
        .call(|e| e.profile("hand").is_some())
        .unwrap()));

    std::fs::write(dir.join("profiles").join("bad.json"), "{ nope").unwrap();
    assert!(wait_until(|| events
        .lock()
        .unwrap()
        .iter()
        .any(|e| e.contains("config.invalid"))));

    std::fs::create_dir_all(dir.join("themes")).unwrap();
    let mut t = radem_core::theme::builtin_themes().remove(0);
    t.id = "edited".into();
    std::fs::write(dir.join("themes").join("edited.json"), t.to_json()).unwrap();
    assert!(wait_until(|| events
        .lock()
        .unwrap()
        .iter()
        .any(|e| e.contains("theme.changed"))));
    std::fs::remove_dir_all(dir).ok();
}
