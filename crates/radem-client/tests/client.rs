//! Seam S5 (client side): the blocking client against a real server.
use radem_client::{Client, ClientError};
use serde_json::json;
use std::sync::Arc;

fn server(data: &std::path::Path) -> (String, radem_engine::EngineHandle) {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let persist = radem_engine::MemPersist::default();
    let snap = radem_engine::Snapshot {
        profiles: vec![radem_core::profile::Profile::new("work", "Work")],
        ..Default::default()
    };
    let engine = radem_engine::Engine::new(snap, Box::new(persist), Default::default());
    let (handle, _) = radem_engine::runtime::spawn(engine);
    let state = radem_api::ApiState::new(handle.clone(), Arc::from("tok-123"))
        .with_data_dir(data.to_path_buf());
    let listener = rt
        .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
        .unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    rt.spawn(radem_api::serve(listener, state, std::future::pending()));
    std::mem::forget(rt); // keep serving for the whole test
    (base, handle)
}

#[test]
fn requests_and_errors() {
    let dir = std::env::temp_dir().join(format!("radem-client-{}", std::process::id()));
    let (base, _h) = server(&dir);
    let c = Client::new(&base, "tok-123");
    assert_eq!(c.get("/v1/status").unwrap()["activeProfile"], "work");
    c.post(
        "/v1/profiles",
        Some(json!({ "id": "game", "name": "Game" })),
    )
    .unwrap();
    assert_eq!(c.get("/v1/profiles").unwrap().as_array().unwrap().len(), 2);
    match c.get("/v1/profiles/nope") {
        Err(ClientError::Api {
            status: 404, code, ..
        }) => assert_eq!(code, "UNKNOWN_PROFILE"),
        other => panic!("{other:?}"),
    }
    match Client::new(&base, "wrong").get("/v1/status") {
        Err(ClientError::Api { status: 401, .. }) => {}
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        Client::new("http://127.0.0.1:1", "x").get("/v1/health"),
        Err(ClientError::NotRunning(_))
    ));
}

#[test]
fn discovers_port_and_token_from_the_data_directory() {
    let dir = std::env::temp_dir().join(format!("radem-discover-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("token"), "abc\n").unwrap();
    std::fs::write(
        dir.join("settings.json"),
        r#"{ "version": 1, "api": { "port": 31234 } }"#,
    )
    .unwrap();
    let c = Client::discover(Some(&dir)).unwrap();
    assert_eq!(c.base(), "http://127.0.0.1:31234");
    assert_eq!(c.token(), "abc");
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn event_stream() {
    let dir = std::env::temp_dir().join(format!("radem-client-ev-{}", std::process::id()));
    let (base, h) = server(&dir);
    let c = Client::new(&base, "tok-123");
    c.post(
        "/v1/profiles",
        Some(json!({ "id": "game", "name": "Game" })),
    )
    .unwrap();
    let mut seen = Vec::new();
    let h2 = h.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(200));
        h2.input(radem_engine::Input::ActivateProfile { id: "game".into() })
            .unwrap()
            .unwrap();
    });
    // Fail instead of hanging if the event never comes.
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(10));
        eprintln!("event_stream timed out");
        std::process::exit(1);
    });
    c.events(&["profile.*"], |ev| {
        seen.push(ev["type"].as_str().unwrap_or_default().to_string());
        seen.len() < 2 // hello + one event
    })
    .unwrap();
    assert_eq!(seen, ["hello", "profile.activated"]);
}
