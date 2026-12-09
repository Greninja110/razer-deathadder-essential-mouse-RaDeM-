//! Seam S5: WebSocket events, token rotation, reload, logs, shutdown.
mod common;
use futures_util::{SinkExt, StreamExt};
use reqwest::StatusCode;
use serde_json::{json, Value};
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;

async fn next_json<S>(ws: &mut S) -> Option<Value>
where
    S: futures_util::Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    loop {
        match tokio::time::timeout(Duration::from_millis(500), ws.next()).await {
            Ok(Some(Ok(Message::Text(t)))) => return serde_json::from_str(&t).ok(),
            Ok(Some(Ok(_))) => continue,
            _ => return None,
        }
    }
}

#[tokio::test]
async fn websocket_streams_events_with_topic_filters() {
    let s = common::start().await;
    let url = format!(
        "{}/v1/events?token={}",
        s.base.replace("http", "ws"),
        common::TOKEN
    );
    let (mut ws, _) = tokio_tungstenite::connect_async(url).await.unwrap();
    let hello = next_json(&mut ws).await.unwrap();
    assert_eq!(hello["type"], "hello");
    assert_eq!(hello["status"]["activeProfile"], "work");

    s.post("/v1/dpi/stage/up").send().await.unwrap();
    let ev = next_json(&mut ws).await.unwrap();
    assert_eq!(ev["type"], "stage.changed");
    assert_eq!(ev["index"], 2);

    ws.send(Message::Text(
        json!({ "subscribe": ["profile.*"] }).to_string().into(),
    ))
    .await
    .unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    s.post("/v1/dpi/stage/down").send().await.unwrap();
    s.post("/v1/profiles/game/activate").send().await.unwrap();
    let ev = next_json(&mut ws).await.unwrap();
    assert_eq!(
        ev["type"], "profile.activated",
        "stage event was filtered out"
    );
}

#[tokio::test]
async fn websocket_requires_the_token() {
    let s = common::start().await;
    let url = format!("{}/v1/events", s.base.replace("http", "ws"));
    assert!(tokio_tungstenite::connect_async(url).await.is_err());
}

#[tokio::test]
async fn rotating_the_token_invalidates_the_old_one() {
    let s = common::start().await;
    let r = s.post("/v1/token/rotate").send().await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let new = r.json::<Value>().await.unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(new.len(), 64);
    assert_eq!(
        s.get("/v1/status").send().await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    let ok = s
        .client
        .get(s.url("/v1/status"))
        .bearer_auth(&new)
        .send()
        .await
        .unwrap();
    assert_eq!(ok.status(), StatusCode::OK);
}

#[tokio::test]
async fn reload_reads_the_data_directory() {
    let dir = std::env::temp_dir().join(format!("radem-reload-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("profiles")).unwrap();
    std::fs::write(
        dir.join("profiles").join("disk.json"),
        r#"{ "id": "disk", "name": "From disk" }"#,
    )
    .unwrap();
    std::fs::write(dir.join("profiles").join("broken.json"), "{").unwrap();
    let s = common::start_with(|st| st.with_data_dir(dir.clone())).await;
    let r = s.post("/v1/config/reload").send().await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let body: Value = r.json().await.unwrap();
    assert_eq!(body["problems"].as_array().unwrap().len(), 1);
    let list: Value = s
        .get("/v1/profiles")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(list[0]["id"], "disk");
    std::fs::remove_dir_all(dir).ok();
}

#[tokio::test]
async fn logs_tail() {
    let dir = std::env::temp_dir().join(format!("radem-logs-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let lines: String = (1..=50).map(|i| format!("line {i}\n")).collect();
    std::fs::write(dir.join("engine.2026-12-08.log"), lines).unwrap();
    let s = common::start_with(|st| st.with_log_dir(dir.clone())).await;
    let body: Value = s
        .get("/v1/logs?tail=3")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(body["lines"], json!(["line 48", "line 49", "line 50"]));
    std::fs::remove_dir_all(dir).ok();
}

#[tokio::test]
async fn shutdown_calls_the_hook() {
    let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let f2 = flag.clone();
    let s = common::start_with(move |st| {
        st.on_shutdown(move || f2.store(true, std::sync::atomic::Ordering::SeqCst))
    })
    .await;
    assert_eq!(
        s.post("/v1/engine/shutdown").send().await.unwrap().status(),
        StatusCode::ACCEPTED
    );
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(flag.load(std::sync::atomic::Ordering::SeqCst));
}
