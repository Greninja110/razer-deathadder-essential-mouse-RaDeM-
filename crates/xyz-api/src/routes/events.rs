//! `GET /v1/events`: WebSocket stream of engine events.
//! Clients may send `{"subscribe": ["dpi.*", "profile.activated"]}` to filter.
use crate::ApiState;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::response::Response;
use serde_json::{json, Value};
use tokio::sync::broadcast::error::RecvError;

pub async fn ws(State(s): State<ApiState>, up: WebSocketUpgrade) -> Response {
    up.on_upgrade(move |socket| session(s, socket))
}

fn matches(filters: &[String], event_type: &str) -> bool {
    filters.is_empty()
        || filters.iter().any(|f| {
            f == "*"
                || f == event_type
                || f.strip_suffix('*')
                    .is_some_and(|prefix| event_type.starts_with(prefix))
        })
}

async fn session(s: ApiState, mut socket: WebSocket) {
    let mut rx = s.events.subscribe();
    let status = s.call(|e| e.status()).await.ok();
    let hello = json!({ "type": "hello", "status": status }).to_string();
    if socket.send(Message::Text(hello.into())).await.is_err() {
        return;
    }
    let mut filters: Vec<String> = Vec::new();
    loop {
        tokio::select! {
            ev = rx.recv() => match ev {
                Ok(json) => {
                    let ty = serde_json::from_str::<Value>(&json).ok()
                        .and_then(|v| v.get("type").and_then(|t| t.as_str()).map(str::to_string))
                        .unwrap_or_default();
                    if matches(&filters, &ty) && socket.send(Message::Text(json.to_string().into())).await.is_err() {
                        return;
                    }
                }
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => return,
            },
            msg = socket.recv() => match msg {
                Some(Ok(Message::Text(t))) => {
                    if let Ok(v) = serde_json::from_str::<Value>(&t) {
                        if let Some(list) = v.get("subscribe").and_then(|l| l.as_array()) {
                            filters = list.iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
                        }
                    }
                }
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => return,
                Some(Ok(_)) => {}
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn filters() {
        let f = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(matches(&[], "dpi.changed"));
        assert!(matches(&f(&["dpi.*"]), "dpi.changed"));
        assert!(!matches(&f(&["dpi.*"]), "profile.activated"));
        assert!(matches(&f(&["profile.activated"]), "profile.activated"));
        assert!(matches(&f(&["*"]), "anything"));
    }
}
