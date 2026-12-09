//! Blocking client for the engine's local API.
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("the engine is not running or not reachable ({0})")]
    NotRunning(String),
    #[error("{message} ({code}, HTTP {status})")]
    Api {
        status: u16,
        code: String,
        message: String,
    },
    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, ClientError>;

pub struct Client {
    base: String,
    token: String,
    agent: ureq::Agent,
}

/// The default data directory: `%APPDATA%\<slug>`.
pub fn default_data_dir() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join(radem_brand::SLUG)
}

impl Client {
    pub fn new(base: &str, token: &str) -> Self {
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(10)))
            .build()
            .into();
        Self {
            base: base.trim_end_matches('/').to_string(),
            token: token.to_string(),
            agent,
        }
    }

    /// Reads the port from `settings.json` and the token from `token` in the data directory.
    pub fn discover(data_dir: Option<&Path>) -> Result<Self> {
        let dir = data_dir
            .map(Path::to_path_buf)
            .unwrap_or_else(default_data_dir);
        let token = std::fs::read_to_string(dir.join("token")).map_err(|e| {
            ClientError::Other(format!(
                "cannot read the API token in {}: {e}",
                dir.display()
            ))
        })?;
        let port = std::fs::read_to_string(dir.join("settings.json"))
            .ok()
            .and_then(|t| radem_core::settings::Settings::from_json(&t).ok())
            .map_or(radem_core::settings::DEFAULT_PORT, |s| s.api.port);
        Ok(Self::new(&format!("http://127.0.0.1:{port}"), token.trim()))
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    /// Sends a request; `body` is JSON. Returns the JSON reply (`null` for empty replies).
    pub fn request(&self, method: &str, path: &str, body: Option<Value>) -> Result<Value> {
        let url = format!("{}{}", self.base, path);
        let auth = format!("Bearer {}", self.token);
        let res = match (method.to_ascii_uppercase().as_str(), body) {
            ("GET", _) => self.agent.get(&url).header("Authorization", &auth).call(),
            ("DELETE", _) => self
                .agent
                .delete(&url)
                .header("Authorization", &auth)
                .call(),
            (m, body) => {
                let req = match m {
                    "POST" => self.agent.post(&url),
                    "PUT" => self.agent.put(&url),
                    "PATCH" => self.agent.patch(&url),
                    other => return Err(ClientError::Other(format!("unsupported method {other}"))),
                }
                .header("Authorization", &auth);
                match body {
                    Some(b) => req.send_json(b),
                    None => req.send_empty(),
                }
            }
        };
        let mut res = res.map_err(|e| ClientError::NotRunning(e.to_string()))?;
        let status = res.status().as_u16();
        let text = res
            .body_mut()
            .read_to_string()
            .map_err(|e| ClientError::Other(e.to_string()))?;
        let json: Value = if text.trim().is_empty() {
            Value::Null
        } else {
            serde_json::from_str(&text).unwrap_or(Value::String(text))
        };
        if status >= 400 {
            let code = json["error"]["code"].as_str().unwrap_or("HTTP").to_string();
            let message = json["error"]["message"]
                .as_str()
                .unwrap_or("request failed")
                .to_string();
            return Err(ClientError::Api {
                status,
                code,
                message,
            });
        }
        Ok(json)
    }

    pub fn get(&self, path: &str) -> Result<Value> {
        self.request("GET", path, None)
    }
    pub fn post(&self, path: &str, body: Option<Value>) -> Result<Value> {
        self.request("POST", path, body)
    }
    pub fn put(&self, path: &str, body: Value) -> Result<Value> {
        self.request("PUT", path, Some(body))
    }
    pub fn patch(&self, path: &str, body: Value) -> Result<Value> {
        self.request("PATCH", path, Some(body))
    }
    pub fn delete(&self, path: &str) -> Result<Value> {
        self.request("DELETE", path, None)
    }

    /// Streams events (the first is `hello`). `f` returns `false` to stop.
    pub fn events(&self, filters: &[&str], mut f: impl FnMut(&Value) -> bool) -> Result<()> {
        let url = format!(
            "{}/v1/events?token={}",
            self.base.replacen("http", "ws", 1),
            self.token
        );
        let (mut ws, _) =
            tungstenite::connect(url).map_err(|e| ClientError::NotRunning(e.to_string()))?;
        if !filters.is_empty() {
            let sub = serde_json::json!({ "subscribe": filters }).to_string();
            ws.send(tungstenite::Message::Text(sub.into()))
                .map_err(|e| ClientError::Other(e.to_string()))?;
        }
        loop {
            match ws.read() {
                Ok(tungstenite::Message::Text(t)) => {
                    if let Ok(v) = serde_json::from_str::<Value>(&t) {
                        if !f(&v) {
                            let _ = ws.close(None);
                            return Ok(());
                        }
                    }
                }
                Ok(_) => {}
                Err(tungstenite::Error::ConnectionClosed) => return Ok(()),
                Err(e) => return Err(ClientError::Other(e.to_string())),
            }
        }
    }
}
