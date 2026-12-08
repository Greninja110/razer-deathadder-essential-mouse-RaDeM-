//! Seam S5: transport security over real HTTP.
mod common;
use reqwest::StatusCode;

#[tokio::test]
async fn health_needs_no_token() {
    let s = common::start().await;
    let r = s.client.get(s.url("/v1/health")).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let body: serde_json::Value = r.json().await.unwrap();
    assert_eq!(body["name"], "xyz");
    assert!(body["version"].is_string());
}

#[tokio::test]
async fn other_endpoints_need_the_token() {
    let s = common::start().await;
    let r = s.client.get(s.url("/v1/status")).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    let body: serde_json::Value = r.json().await.unwrap();
    assert_eq!(body["error"]["code"], "UNAUTHORIZED");

    let wrong = s
        .client
        .get(s.url("/v1/status"))
        .bearer_auth("nope")
        .send()
        .await
        .unwrap();
    assert_eq!(wrong.status(), StatusCode::UNAUTHORIZED);

    let ok = s.get("/v1/status").send().await.unwrap();
    assert_eq!(ok.status(), StatusCode::OK);
    let body: serde_json::Value = ok.json().await.unwrap();
    assert_eq!(body["activeProfile"], "work");
    assert_eq!(body["connected"], true);
}

#[tokio::test]
async fn foreign_websites_are_rejected_but_studio_is_allowed() {
    let s = common::start().await;
    let evil = s
        .get("/v1/status")
        .header("Origin", "https://evil.example")
        .send()
        .await
        .unwrap();
    assert_eq!(evil.status(), StatusCode::FORBIDDEN);
    for origin in [
        "tauri://localhost",
        "http://tauri.localhost",
        "https://tauri.localhost",
    ] {
        let r = s
            .get("/v1/status")
            .header("Origin", origin)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::OK, "{origin}");
    }
}

#[tokio::test]
async fn dns_rebinding_hosts_are_rejected() {
    let s = common::start().await;
    let r = s
        .get("/v1/status")
        .header("Host", "attacker.example:29821")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    let r = s
        .get("/v1/status")
        .header("Host", "localhost:29821")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
}

#[tokio::test]
async fn unknown_routes_are_404_json() {
    let s = common::start().await;
    let r = s.get("/v1/nope").send().await.unwrap();
    assert_eq!(r.status(), StatusCode::NOT_FOUND);
    let body: serde_json::Value = r.json().await.unwrap();
    assert_eq!(body["error"]["code"], "NOT_FOUND");
}

#[tokio::test]
async fn openapi_and_docs_are_public() {
    let s = common::start().await;
    let spec: serde_json::Value = s
        .client
        .get(s.url("/v1/openapi.json"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(spec["openapi"], "3.1.0");
    assert!(spec["paths"]["/v1/profiles/{id}"]["patch"].is_object());
    let docs = s.client.get(s.url("/docs")).send().await.unwrap();
    assert_eq!(docs.status(), StatusCode::OK);
    assert!(docs.text().await.unwrap().contains("openapi.json"));
}
