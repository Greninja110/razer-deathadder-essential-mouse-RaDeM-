//! Seam S5: input control (actions, macros, recording, pause/panic) and statistics endpoints.
mod common;
use radem_engine::input::{FakeInjector, InputSystem, Out};
use radem_stats::{StatsService, StatsStore};
use reqwest::StatusCode;
use serde_json::{json, Value};
use std::sync::Arc;

struct Rig {
    s: common::TestServer,
    out: FakeInjector,
    input: Arc<InputSystem>,
    stats: Arc<StatsService>,
}

async fn rig() -> Rig {
    let out = FakeInjector::default();
    let o2 = out.clone();
    let input_slot: Arc<std::sync::Mutex<Option<Arc<InputSystem>>>> = Arc::default();
    let dir = std::env::temp_dir().join(format!(
        "radem-m4-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let stats = Arc::new(StatsService::new(
        StatsStore::open(&dir.join("stats.db")).unwrap(),
        true,
    ));
    let st2 = stats.clone();
    let slot2 = input_slot.clone();
    let s = common::start_with(move |state| {
        let engine = state.engine_handle();
        let e2 = engine.clone();
        let input = InputSystem::new(Box::new(o2), move |i| e2.input_async(i));
        engine.set_remap_sink({
            let input = input.clone();
            move |v| input.set_view(v)
        });
        *slot2.lock().unwrap() = Some(input.clone());
        state.with_input(input).with_stats(st2)
    })
    .await;
    let input = input_slot.lock().unwrap().clone().unwrap();
    Rig {
        s,
        out,
        input,
        stats,
    }
}

#[tokio::test]
async fn execute_action_now() {
    let r = rig().await;
    let res =
        r.s.post("/v1/actions/execute")
            .json(&json!({ "type": "keys", "keys": ["Ctrl", "V"] }))
            .send()
            .await
            .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    r.input.flush();
    assert_eq!(r.out.take().len(), 4);
    // Engine-level action through the same endpoint
    r.s.post("/v1/actions/execute")
        .json(&json!({ "type": "sensitivity", "op": "stageUp" }))
        .send()
        .await
        .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    assert_eq!(r.s.mouse.state().dpi, (3200, 3200));
    let bad =
        r.s.post("/v1/actions/execute")
            .json(&json!({ "type": "nope" }))
            .send()
            .await
            .unwrap();
    assert_eq!(bad.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn macros_run_stop_and_record() {
    let r = rig().await;
    let m = json!({ "id": "long", "name": "Long", "steps": [ { "keyDown": "Shift" }, { "delay": 5000 }, { "keyUp": "Shift" } ] });
    r.s.post("/v1/macros").json(&m).send().await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    assert_eq!(
        r.s.post("/v1/macros/long/run")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    let st: Value =
        r.s.get("/v1/input")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
    assert_eq!(st["runningMacros"], json!(["long"]));
    r.s.post("/v1/macros/long/stop").send().await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert_eq!(
        r.out.take(),
        vec![
            Out::Key {
                key: "Shift".into(),
                down: true
            },
            Out::Key {
                key: "Shift".into(),
                down: false
            }
        ]
    );
    assert_eq!(
        r.s.post("/v1/macros/nope/run")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );

    assert_eq!(
        r.s.post("/v1/macros/record/start")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    r.input.record_key("A", true, 100);
    r.input.record_key("A", false, 150);
    let rec: Value =
        r.s.post("/v1/macros/record/stop")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
    assert_eq!(
        rec["steps"],
        json!([ { "keyDown": "A" }, { "delay": 50 }, { "keyUp": "A" } ])
    );
}

#[tokio::test]
async fn pause_resume_and_panic() {
    let r = rig().await;
    r.s.post("/v1/remap/pause").send().await.unwrap();
    let res =
        r.s.post("/v1/actions/execute")
            .json(&json!({ "type": "text", "text": "x" }))
            .send()
            .await
            .unwrap();
    assert_eq!(res.status(), StatusCode::CONFLICT);
    assert_eq!(
        res.json::<Value>().await.unwrap()["error"]["code"],
        "INPUT_PAUSED"
    );
    r.s.post("/v1/remap/resume").send().await.unwrap();
    assert_eq!(
        r.s.post("/v1/actions/execute")
            .json(&json!({ "type": "text", "text": "x" }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    r.s.post("/v1/panic").send().await.unwrap();
    let st: Value =
        r.s.get("/v1/input")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
    assert_eq!(st["paused"], true);
}

#[tokio::test]
async fn statistics() {
    let r = rig().await;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    r.stats.with(|c| {
        c.set_context(radem_stats::Context {
            profile: "work".into(),
            app: Some("a.exe".into()),
            dpi: 800,
            stage: Some(1),
        });
        c.click("left", now);
        c.click("left", now);
        c.movement(800, 0, now);
    });
    let s: Value =
        r.s.get("/v1/stats/summary")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
    assert_eq!(s["today"]["clicks"], 2.0);
    let q: Value =
        r.s.get("/v1/stats?groupBy=button")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
    assert_eq!(q[0]["group"], "left");
    let csv = r.s.get("/v1/stats/export?format=csv").send().await.unwrap();
    assert!(csv.headers()["content-type"]
        .to_str()
        .unwrap()
        .starts_with("text/csv"));
    assert!(csv.text().await.unwrap().contains("click,left"));
    assert_eq!(
        r.s.delete("/v1/stats").send().await.unwrap().status(),
        StatusCode::BAD_REQUEST,
        "needs confirm"
    );
    assert_eq!(
        r.s.delete("/v1/stats?confirm=true")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NO_CONTENT
    );
    let s: Value =
        r.s.get("/v1/stats/summary")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
    assert_eq!(s["allTime"]["clicks"], 0.0);
}

#[tokio::test]
async fn without_input_system_endpoints_report_unavailable() {
    let s = common::start().await;
    let r = s.post("/v1/panic").send().await.unwrap();
    assert_eq!(r.status(), StatusCode::SERVICE_UNAVAILABLE);
}

async fn next_of<S>(ws: &mut S, ty: &str) -> Option<Value>
where
    S: futures_util::Stream<
            Item = Result<
                tokio_tungstenite::tungstenite::Message,
                tokio_tungstenite::tungstenite::Error,
            >,
        > + Unpin,
{
    use futures_util::StreamExt;
    loop {
        match tokio::time::timeout(std::time::Duration::from_millis(500), ws.next()).await {
            Ok(Some(Ok(tokio_tungstenite::tungstenite::Message::Text(t)))) => {
                let v: Value = serde_json::from_str(&t).ok()?;
                if v["type"] == ty {
                    return Some(v);
                }
            }
            Ok(Some(Ok(_))) => continue,
            _ => return None,
        }
    }
}

#[tokio::test]
async fn button_presses_stream_only_to_clients_that_opt_in() {
    use futures_util::SinkExt;
    use tokio_tungstenite::tungstenite::Message;
    let r = rig().await;
    let url = format!(
        "{}/v1/events?token={}",
        r.s.base.replace("http", "ws"),
        common::TOKEN
    );
    let (mut plain, _) = tokio_tungstenite::connect_async(&url).await.unwrap();
    let (mut studio, _) = tokio_tungstenite::connect_async(&url).await.unwrap();
    studio
        .send(Message::Text(
            json!({ "subscribe": ["*", "button.pressed"] })
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;

    r.input
        .on_button(radem_core::profile::Button::Forward, true);
    let ev = next_of(&mut studio, "button.pressed")
        .await
        .expect("opted-in client gets presses");
    assert_eq!(ev["button"], "forward");
    assert_eq!(ev["down"], true);
    assert!(
        next_of(&mut plain, "button.pressed").await.is_none(),
        "others don't"
    );

    // Unsubscribing (or disconnecting) stops the stream at the source.
    studio
        .send(Message::Text(
            json!({ "subscribe": ["*"] }).to_string().into(),
        ))
        .await
        .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    r.input
        .on_button(radem_core::profile::Button::Forward, false);
    assert!(next_of(&mut studio, "button.pressed").await.is_none());
}
