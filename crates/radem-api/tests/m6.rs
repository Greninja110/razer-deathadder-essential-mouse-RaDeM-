//! M6: update notice.
mod common;
use radem_engine::update::{Release, UpdateStatus};
use std::sync::{Arc, Mutex};

#[tokio::test]
async fn update_status_starts_unchecked() {
    let s = common::start().await;
    let v: serde_json::Value = s
        .get("/v1/update")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(v["current"], radem_brand::VERSION);
    assert_eq!(v["available"], false);
    assert!(v["latest"].is_null());
}

#[tokio::test]
async fn a_newer_release_is_reported_and_announced() {
    let mut keep = None;
    let s = common::start_with(|st| {
        keep = Some(st.clone());
        st
    })
    .await;
    let state = keep.unwrap();
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = seen.clone();
    state.subscribe_json(move |j| sink.lock().unwrap().push(j.to_string()));

    let release = Release {
        version: "99.0.0".into(),
        url: "https://example.invalid/r".into(),
    };
    state.set_update(UpdateStatus::checked(radem_brand::VERSION, release, 1234));

    let v: serde_json::Value = s
        .get("/v1/update")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(v["available"], true);
    assert_eq!(v["latest"], "99.0.0");
    assert_eq!(v["url"], "https://example.invalid/r");
    assert_eq!(v["checkedAt"], 1234);

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        if seen
            .lock()
            .unwrap()
            .iter()
            .any(|e| e.contains("\"update.available\"") && e.contains("99.0.0"))
        {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "no update.available event"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn same_version_is_not_announced() {
    let mut keep = None;
    let s = common::start_with(|st| {
        keep = Some(st.clone());
        st
    })
    .await;
    let state = keep.unwrap();
    let release = Release {
        version: radem_brand::VERSION.into(),
        url: "u".into(),
    };
    state.set_update(UpdateStatus::checked(radem_brand::VERSION, release, 1));
    let v: serde_json::Value = s
        .get("/v1/update")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(v["available"], false);
}
