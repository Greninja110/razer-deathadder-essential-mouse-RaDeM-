//! Seam S5: transport security over real HTTP.
mod common;
use reqwest::StatusCode;

#[tokio::test]
async fn health_needs_no_token() {
    let s = common::start().await;
    let r = s.client.get(s.url("/v1/health")).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let body: serde_json::Value = r.json().await.unwrap();
    assert_eq!(body["name"], radem_brand::NAME);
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

#[tokio::test]
async fn studio_webview_passes_cors_preflight_and_gets_cors_headers() {
    let s = common::start().await;
    let studio = "http://tauri.localhost";
    let pre = s
        .client
        .request(reqwest::Method::OPTIONS, s.url("/v1/profiles/work"))
        .header("Origin", studio)
        .header("Access-Control-Request-Method", "PUT")
        .header(
            "Access-Control-Request-Headers",
            "authorization, content-type",
        )
        .send()
        .await
        .unwrap();
    assert_eq!(pre.status(), StatusCode::NO_CONTENT);
    let h = pre.headers();
    assert_eq!(h["access-control-allow-origin"], studio);
    let methods = h["access-control-allow-methods"].to_str().unwrap();
    assert!(methods.contains("PUT") && methods.contains("PATCH") && methods.contains("DELETE"));
    let headers = h["access-control-allow-headers"]
        .to_str()
        .unwrap()
        .to_ascii_lowercase();
    assert!(headers.contains("authorization") && headers.contains("content-type"));

    let r = s
        .get("/v1/status")
        .header("Origin", studio)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(r.headers()["access-control-allow-origin"], studio);
    assert_eq!(r.headers()["vary"], "Origin");

    // Errors carry the header too, so Studio can read the message.
    let e = s
        .get("/v1/profiles/nope")
        .header("Origin", studio)
        .send()
        .await
        .unwrap();
    assert_eq!(e.status(), StatusCode::NOT_FOUND);
    assert_eq!(e.headers()["access-control-allow-origin"], studio);
}

#[tokio::test]
async fn foreign_preflight_gets_no_cors_grant() {
    let s = common::start().await;
    let r = s
        .client
        .request(reqwest::Method::OPTIONS, s.url("/v1/status"))
        .header("Origin", "https://evil.example")
        .header("Access-Control-Request-Method", "GET")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    assert!(r.headers().get("access-control-allow-origin").is_none());
}
