//! Seam S5: themes and the anti-cheat list (both stored in the data directory).
mod common;
use reqwest::StatusCode;
use serde_json::{json, Value};

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!(
        "radem-{tag}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[tokio::test]
async fn themes_builtin_custom_and_active() {
    let dir = temp_dir("themes");
    let s = common::start_with(|st| st.with_data_dir(dir.clone())).await;
    let list: Value = s
        .get("/v1/themes")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(list.as_array().unwrap().len(), 7);
    assert_eq!(list[0]["builtIn"], true);

    let mut mine: Value = s
        .get("/v1/themes/graphite-ice")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    mine["id"] = json!("mine");
    mine["name"] = json!("Mine");
    mine["colors"]["text"] = json!("#20242a"); // unreadable on the dark bg
    let r = s.post("/v1/themes").json(&mine).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::CREATED);
    let body: Value = r.json().await.unwrap();
    assert!(
        !body["warnings"].as_array().unwrap().is_empty(),
        "contrast warning reported"
    );
    assert!(dir.join("themes").join("mine.json").exists());

    // built-ins are read-only
    assert_eq!(
        s.put("/v1/themes/porcelain")
            .json(&mine)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        s.delete("/v1/themes/porcelain")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::CONFLICT
    );
    // invalid colour
    let mut bad = mine.clone();
    bad["colors"]["bg"] = json!("blue");
    assert_eq!(
        s.put("/v1/themes/mine")
            .json(&bad)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );

    assert_eq!(
        s.put("/v1/themes/active")
            .json(&json!({ "id": "mine" }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(s.persist.settings().unwrap().active_theme, "mine");
    assert_eq!(
        s.put("/v1/themes/active")
            .json(&json!({ "id": "nope" }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );

    // deleting the active theme falls back to the default
    assert_eq!(
        s.delete("/v1/themes/mine").send().await.unwrap().status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(s.persist.settings().unwrap().active_theme, "graphite-ice");
    std::fs::remove_dir_all(dir).ok();
}

#[tokio::test]
async fn anticheat_list_and_overrides() {
    let dir = temp_dir("ac");
    let s = common::start_with(|st| st.with_data_dir(dir.clone())).await;
    let ac: Value = s
        .get("/v1/anticheat")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(ac["builtin"].as_array().unwrap().len() >= 10);
    assert!(ac["effective"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e == "cs2.exe"));

    let r = s
        .put("/v1/anticheat")
        .json(&json!({ "added": ["mygame.exe"], "removed": ["cs2.exe"] }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert!(dir.join("anticheat.json").exists());

    // the engine uses the new set right away
    s.engine
        .input(radem_engine::Input::Foreground {
            exe: "MyGame.exe".into(),
        })
        .unwrap()
        .unwrap();
    let st: Value = s
        .get("/v1/status")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(st["inputGuard"], true);
    s.engine
        .input(radem_engine::Input::Foreground {
            exe: "cs2.exe".into(),
        })
        .unwrap()
        .unwrap();
    let st: Value = s
        .get("/v1/status")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(st["inputGuard"], false);
    std::fs::remove_dir_all(dir).ok();
}

#[tokio::test]
async fn running_apps_lists_executables() {
    let s = common::start().await;
    let r = s.get("/v1/apps/running").send().await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let apps: Value = r.json().await.unwrap();
    assert!(apps.is_array());
}
