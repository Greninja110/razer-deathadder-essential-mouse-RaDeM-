//! Request guard: Host check (DNS rebinding), Origin check (browser CSRF), bearer token.
use crate::error::ApiError;
use crate::ApiState;
use axum::extract::{Request, State};
use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

/// Origins allowed to call the API from a browser context (the Studio webview).
const ALLOWED_ORIGINS: &[&str] = &[
    "tauri://localhost",
    "http://tauri.localhost",
    "https://tauri.localhost",
];

/// Paths that work without a token.
const PUBLIC: &[&str] = &["/v1/health", "/v1/openapi.json", "/docs"];

fn host_allowed(host: &str, machine: &str) -> bool {
    let name = if let Some(rest) = host.strip_prefix('[') {
        // [v6]:port
        return rest
            .split(']')
            .next()
            .is_some_and(|ip| ip.parse::<std::net::Ipv6Addr>().is_ok());
    } else {
        host.rsplit_once(':').map_or(host, |(h, p)| {
            if p.chars().all(|c| c.is_ascii_digit()) {
                h
            } else {
                host
            }
        })
    };
    let name = name.to_ascii_lowercase();
    name == "localhost"
        || name.parse::<std::net::Ipv4Addr>().is_ok()
        || (!machine.is_empty() && (name == machine || name == format!("{machine}.local")))
}

fn forbidden(msg: &str) -> Response {
    ApiError::new(StatusCode::FORBIDDEN, "FORBIDDEN", msg).into_response()
}

pub async fn guard(State(state): State<ApiState>, req: Request, next: Next) -> Response {
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    if !host_allowed(host, &state.machine_name) {
        return forbidden("host not allowed");
    }
    let origin = req.headers().get(header::ORIGIN).cloned();
    if let Some(origin) = &origin {
        let ok = origin.to_str().is_ok_and(|o| {
            ALLOWED_ORIGINS.contains(&o) || state.extra_origins.iter().any(|x| x == o)
        });
        if !ok {
            return forbidden("origin not allowed");
        }
        // CORS preflight from an allowed origin: browsers send it without the token.
        if req.method() == Method::OPTIONS
            && req
                .headers()
                .contains_key(header::ACCESS_CONTROL_REQUEST_METHOD)
        {
            let mut res = StatusCode::NO_CONTENT.into_response();
            let h = res.headers_mut();
            h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin.clone());
            h.insert(
                header::ACCESS_CONTROL_ALLOW_METHODS,
                HeaderValue::from_static("GET, POST, PUT, PATCH, DELETE"),
            );
            h.insert(
                header::ACCESS_CONTROL_ALLOW_HEADERS,
                HeaderValue::from_static("authorization, content-type"),
            );
            h.insert(
                header::ACCESS_CONTROL_MAX_AGE,
                HeaderValue::from_static("600"),
            );
            h.insert(header::VARY, HeaderValue::from_static("Origin"));
            return res;
        }
    }
    let mut res = authorize(&state, req, next).await;
    if let Some(origin) = origin {
        let h = res.headers_mut();
        h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
        h.insert(header::VARY, HeaderValue::from_static("Origin"));
    }
    res
}

async fn authorize(state: &ApiState, req: Request, next: Next) -> Response {
    let path = req.uri().path();
    if !PUBLIC.contains(&path) {
        let bearer = req
            .headers()
            .get(header::AUTHORIZATION)
            .and_then(|h| h.to_str().ok())
            .and_then(|h| h.strip_prefix("Bearer "))
            .map(str::to_string);
        // Browsers can't set headers on WebSockets: allow ?token= there.
        let query_token = (path == "/v1/events")
            .then(|| req.uri().query())
            .flatten()
            .and_then(|q| q.split('&').find_map(|kv| kv.strip_prefix("token=")))
            .map(str::to_string);
        let supplied = bearer.or(query_token);
        if !supplied.is_some_and(|t| state.token_matches(&t)) {
            return ApiError::new(
                StatusCode::UNAUTHORIZED,
                "UNAUTHORIZED",
                "missing or wrong API token",
            )
            .into_response();
        }
    }
    next.run(req).await
}

#[cfg(test)]
mod tests {
    use super::host_allowed;

    #[test]
    fn hosts() {
        assert!(host_allowed("localhost:29821", "pc"));
        assert!(host_allowed("127.0.0.1:29821", "pc"));
        assert!(host_allowed("192.168.1.20:29821", "pc"));
        assert!(host_allowed("[::1]:29821", "pc"));
        assert!(host_allowed("PC:29821", "pc"));
        assert!(host_allowed("pc.local", "pc"));
        assert!(!host_allowed("attacker.example:29821", "pc"));
        assert!(!host_allowed("", "pc"));
        assert!(!host_allowed("localhost.attacker.example", "pc"));
    }
}
