//! Seam S5: every endpoint over real HTTP, checking both the response and the effect
//! on the (mock) mouse / saved files.
mod common;
use reqwest::StatusCode;
use serde_json::{json, Value};

async fn body(r: reqwest::Response) -> Value {
    r.json().await.unwrap()
}

#[tokio::test]
async fn profiles_crud() {
    let s = common::start().await;
    let list = body(s.get("/v1/profiles").send().await.unwrap()).await;
    let ids: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["game", "work"]);

    let r = s
        .post("/v1/profiles")
        .json(&json!({ "id": "movie", "name": "Movie" }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::CREATED);
    assert!(s.persist.profile("movie").is_some());
    let dup = s
        .post("/v1/profiles")
        .json(&json!({ "id": "movie", "name": "Movie" }))
        .send()
        .await
        .unwrap();
    assert_eq!(dup.status(), StatusCode::CONFLICT);
    let bad = s
        .post("/v1/profiles")
        .json(&json!({ "id": "bad", "name": "B", "performance": { "pollingRate": 7 } }))
        .send()
        .await
        .unwrap();
    assert_eq!(bad.status(), StatusCode::BAD_REQUEST);
    assert_eq!(body(bad).await["error"]["code"], "INVALID");

    let got = body(s.get("/v1/profiles/movie").send().await.unwrap()).await;
    assert_eq!(got["name"], "Movie");
    assert_eq!(
        s.get("/v1/profiles/nope").send().await.unwrap().status(),
        StatusCode::NOT_FOUND
    );

    // PATCH = JSON merge patch
    let r = s
        .patch("/v1/profiles/movie")
        .json(&json!({ "name": "Films", "lighting": { "offWhenIdleMinutes": 5 } }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let saved = s.persist.profile("movie").unwrap();
    assert_eq!(saved.name, "Films");
    assert_eq!(saved.lighting.off_when_idle_minutes, Some(5));

    // PUT replaces; id comes from the path
    let mut full = body(s.get("/v1/profiles/movie").send().await.unwrap()).await;
    full["name"] = json!("Cinema");
    full["id"] = json!("ignored");
    assert_eq!(
        s.put("/v1/profiles/movie")
            .json(&full)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(s.persist.profile("movie").unwrap().name, "Cinema");

    let r = s
        .post("/v1/profiles/movie/duplicate")
        .json(&json!({ "id": "movie-2", "name": "Copy" }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::CREATED);
    assert_eq!(
        s.delete("/v1/profiles/movie-2")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NO_CONTENT
    );
    assert!(s.persist.profile("movie-2").is_none());
}

#[tokio::test]
async fn export_and_import() {
    let s = common::start().await;
    let r = s.get("/v1/profiles/work/export").send().await.unwrap();
    assert!(r.headers()["content-disposition"]
        .to_str()
        .unwrap()
        .contains("work.json"));
    let mut exported = body(r).await;
    exported["id"] = json!("imported");
    let r = s
        .post("/v1/profiles/import")
        .json(&exported)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::CREATED);
    let again = s
        .post("/v1/profiles/import")
        .json(&exported)
        .send()
        .await
        .unwrap();
    assert_eq!(again.status(), StatusCode::CONFLICT);
    let over = s
        .post("/v1/profiles/import?overwrite=true")
        .json(&exported)
        .send()
        .await
        .unwrap();
    assert_eq!(over.status(), StatusCode::OK);
}

#[tokio::test]
async fn activating_and_cycling_profiles() {
    let s = common::start().await;
    assert_eq!(
        s.post("/v1/profiles/game/activate")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        body(s.get("/v1/status").send().await.unwrap()).await["activeProfile"],
        "game"
    );
    assert_eq!(
        s.mouse.state().dpi,
        (800, 800),
        "game = default stages, stage 2"
    );
    s.post("/v1/profiles/next").send().await.unwrap();
    assert_eq!(
        body(s.get("/v1/status").send().await.unwrap()).await["activeProfile"],
        "work"
    );
    s.post("/v1/profiles/next").send().await.unwrap();
    assert_eq!(
        body(s.get("/v1/status").send().await.unwrap()).await["activeProfile"],
        "game",
        "wraps"
    );
    s.post("/v1/profiles/previous").send().await.unwrap();
    assert_eq!(
        body(s.get("/v1/status").send().await.unwrap()).await["activeProfile"],
        "work"
    );
}

#[tokio::test]
async fn dpi_and_stages() {
    let s = common::start().await;
    let d = body(s.get("/v1/dpi").send().await.unwrap()).await;
    assert_eq!(
        (d["x"].as_u64(), d["stage"].as_u64()),
        (Some(1600), Some(1))
    );

    let r = s
        .put("/v1/dpi?persist=false")
        .json(&json!({ "x": 1234 }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(s.mouse.state().dpi, (1234, 1234));
    assert_eq!(s.persist.saves(), 0, "transient");

    assert_eq!(
        s.put("/v1/dpi")
            .json(&json!({ "x": 9999 }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );

    s.post("/v1/dpi/stage/up").send().await.unwrap();
    assert_eq!(s.mouse.state().dpi, (3200, 3200));
    s.put("/v1/dpi/stage")
        .json(&json!({ "index": 0 }))
        .send()
        .await
        .unwrap();
    assert_eq!(s.mouse.state().dpi, (800, 800));
    assert_eq!(
        s.put("/v1/dpi/stage")
            .json(&json!({ "index": 9 }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );

    let r = s
        .put("/v1/profiles/work/stages")
        .json(&json!({ "stages": [ { "x": 500 }, { "x": 1000, "y": 900 } ], "activeStage": 1 }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(s.mouse.state().dpi, (1000, 900));
}

#[tokio::test]
async fn polling_and_lighting() {
    let s = common::start().await;
    assert_eq!(
        body(s.get("/v1/polling").send().await.unwrap()).await["hz"],
        1000
    );
    s.put("/v1/polling")
        .json(&json!({ "hz": 500 }))
        .send()
        .await
        .unwrap();
    assert_eq!(s.mouse.state().poll_code, 0x02);
    assert_eq!(
        s.persist.profile("work").unwrap().performance.polling_rate,
        500
    );
    assert_eq!(
        s.put("/v1/polling")
            .json(&json!({ "hz": 250 }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );

    let l = body(s.get("/v1/lighting").send().await.unwrap()).await;
    assert_eq!(l["zones"][0]["id"], "logo");
    assert_eq!(l["zones"][0]["label"], "Logo + scroll wheel");
    assert_eq!(l["zones"][0]["brightness"], 40);

    s.put("/v1/lighting/logo?persist=false")
        .json(&json!({ "brightness": 100, "effect": "breathing" }))
        .send()
        .await
        .unwrap();
    assert_eq!(
        (
            s.mouse.state().brightness(0x04),
            s.mouse.state().effect(0x04)
        ),
        (255, Some(0x02))
    );
    assert_eq!(
        s.put("/v1/lighting/scroll")
            .json(&json!({ "brightness": 1 }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );

    s.post("/v1/lighting/off").send().await.unwrap();
    assert_eq!(s.mouse.state().effect(0x04), Some(0x00));
    s.post("/v1/lighting/on").send().await.unwrap();
    assert_eq!(
        s.mouse.state().effect(0x04),
        Some(0x01),
        "back to the saved profile lighting"
    );
    assert_eq!(s.mouse.state().brightness(0x04), 102);
}

#[tokio::test]
async fn bindings() {
    let s = common::start().await;
    let r = s
        .put("/v1/profiles/work/bindings/standard/back")
        .json(&json!({ "type": "keys", "keys": ["Ctrl", "V"] }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let b = body(s.get("/v1/profiles/work/bindings").send().await.unwrap()).await;
    assert_eq!(b["standard"]["back"]["keys"], json!(["Ctrl", "V"]));
    let locked = s
        .put("/v1/profiles/work/bindings/standard/left")
        .json(&json!({ "type": "disable" }))
        .send()
        .await
        .unwrap();
    assert_eq!(locked.status(), StatusCode::BAD_REQUEST);
    let bad_button = s
        .put("/v1/profiles/work/bindings/standard/thumb")
        .json(&json!({ "type": "disable" }))
        .send()
        .await
        .unwrap();
    assert_eq!(bad_button.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        s.delete("/v1/profiles/work/bindings/standard/back")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NO_CONTENT
    );
    assert!(s.persist.profile("work").unwrap().bindings.is_empty());
}

#[tokio::test]
async fn macros_crud() {
    let s = common::start().await;
    let m = json!({ "id": "hi", "name": "Hi", "steps": [ { "text": "hello" } ] });
    assert_eq!(
        s.post("/v1/macros").json(&m).send().await.unwrap().status(),
        StatusCode::CREATED
    );
    assert_eq!(
        s.post("/v1/macros").json(&m).send().await.unwrap().status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        body(s.get("/v1/macros").send().await.unwrap())
            .await
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let mut m2 = m.clone();
    m2["name"] = json!("Hello");
    assert_eq!(
        s.put("/v1/macros/hi")
            .json(&m2)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(s.persist.macro_("hi").unwrap().name, "Hello");
    assert_eq!(
        s.delete("/v1/macros/hi").send().await.unwrap().status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        s.get("/v1/macros/hi").send().await.unwrap().status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn settings_and_app_links() {
    let s = common::start().await;
    let r = s
        .patch("/v1/settings")
        .json(&json!({ "stats": { "perApp": false } }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert!(!s.persist.settings().unwrap().stats.per_app);
    assert_eq!(
        s.patch("/v1/settings")
            .json(&json!({ "api": { "port": 5 } }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );

    let r = s
        .post("/v1/app-links")
        .json(&json!({ "exe": "game.exe", "profile": "game" }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::CREATED);
    let links = body(s.get("/v1/app-links").send().await.unwrap()).await;
    assert_eq!(links[0]["exe"], "game.exe");
    let r = s
        .put("/v1/app-links/game.exe")
        .json(&json!({ "exe": "game.exe", "profile": "game", "disableRemap": true }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert!(s.persist.settings().unwrap().app_links[0].disable_remap);
    assert_eq!(
        s.delete("/v1/app-links/GAME.EXE")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NO_CONTENT
    );
    assert!(s.persist.settings().unwrap().app_links.is_empty());
}

#[tokio::test]
async fn port_change_is_rejected_when_the_port_is_busy() {
    let s = common::start().await;
    let busy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = busy.local_addr().unwrap().port();
    let r = s
        .put("/v1/settings/api")
        .json(&json!({ "port": port, "lan": { "enabled": false } }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::CONFLICT);
    assert_eq!(body(r).await["error"]["code"], "PORT_IN_USE");
}

#[tokio::test]
async fn device_info() {
    let s = common::start().await;
    let d = body(s.get("/v1/device").send().await.unwrap()).await;
    assert_eq!(d["connected"], true);
    assert_eq!(d["definition"]["pid"], "0x0098");
    let defs = body(s.get("/v1/devices/definitions").send().await.unwrap()).await;
    assert!(defs.as_array().unwrap().len() >= 3);
    s.mouse.replug();
    assert_eq!(
        s.post("/v1/device/reapply").send().await.unwrap().status(),
        StatusCode::OK
    );
    assert_eq!(s.mouse.state().dpi, (1600, 1600));
}

#[tokio::test]
async fn full_config_snapshot() {
    let s = common::start().await;
    let c = body(s.get("/v1/config").send().await.unwrap()).await;
    assert_eq!(c["profiles"].as_array().unwrap().len(), 2);
    assert!(c["settings"]["api"]["port"].is_number());
    assert!(c["macros"].is_array());
}
