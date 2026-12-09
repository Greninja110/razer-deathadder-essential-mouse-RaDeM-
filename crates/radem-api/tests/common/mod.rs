//! Test harness: a real API server on 127.0.0.1:<random> over an engine with a MockMouse.
#![allow(dead_code)]
use radem_api::{serve, ApiState};
use radem_core::anticheat::AntiCheatSet;
use radem_core::profile::{Effect, Profile, Stage, ZoneLighting};
use radem_core::settings::Settings;
use radem_engine::{runtime, Engine, EngineHandle, Input, MemPersist, Snapshot};
use radem_proto::device_def::builtin_devices;
use radem_proto::mock::MockMouse;
use std::sync::Arc;

pub const TOKEN: &str = "test-token-0123456789";

pub struct TestServer {
    pub base: String,
    pub engine: EngineHandle,
    pub mouse: MockMouse,
    pub persist: MemPersist,
    pub client: reqwest::Client,
}

impl TestServer {
    pub fn url(&self, path: &str) -> String {
        format!("{}{}", self.base, path)
    }
    pub fn get(&self, path: &str) -> reqwest::RequestBuilder {
        self.client.get(self.url(path)).bearer_auth(TOKEN)
    }
    pub fn post(&self, path: &str) -> reqwest::RequestBuilder {
        self.client.post(self.url(path)).bearer_auth(TOKEN)
    }
    pub fn put(&self, path: &str) -> reqwest::RequestBuilder {
        self.client.put(self.url(path)).bearer_auth(TOKEN)
    }
    pub fn patch(&self, path: &str) -> reqwest::RequestBuilder {
        self.client.patch(self.url(path)).bearer_auth(TOKEN)
    }
    pub fn delete(&self, path: &str) -> reqwest::RequestBuilder {
        self.client.delete(self.url(path)).bearer_auth(TOKEN)
    }
}

pub fn work_profile() -> Profile {
    let mut p = Profile::new("work", "Work");
    p.performance.stages = vec![Stage::new(800), Stage::new(1600), Stage::new(3200)];
    p.performance.active_stage = 1;
    p.lighting.zones.insert(
        "logo".into(),
        ZoneLighting {
            effect: Effect::Static,
            brightness: 40,
        },
    );
    p
}

pub async fn start() -> TestServer {
    start_with(|s| s).await
}

pub async fn start_with(configure: impl FnOnce(ApiState) -> ApiState) -> TestServer {
    let settings = Settings {
        active_profile: Some("work".into()),
        ..Default::default()
    };
    let persist = MemPersist::default();
    let snap = Snapshot {
        settings,
        profiles: vec![work_profile(), Profile::new("game", "Game")],
        macros: vec![],
    };
    let mut engine = Engine::new(snap, Box::new(persist.clone()), AntiCheatSet::default());
    engine.set_timing(radem_proto::device::Timing::instant());
    let (handle, _join) = runtime::spawn(engine);
    let def = builtin_devices()
        .into_iter()
        .find(|d| d.pid == 0x0098)
        .unwrap();
    let mouse = MockMouse::new(&def);
    handle
        .input(Input::DeviceConnected {
            def: Box::new(def),
            transport: Box::new(mouse.clone()),
        })
        .unwrap()
        .unwrap();

    let state = configure(ApiState::new(handle.clone(), Arc::from(TOKEN)));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(serve(listener, state, std::future::pending()));
    TestServer {
        base: format!("http://{addr}"),
        engine: handle,
        mouse,
        persist,
        client: reqwest::Client::new(),
    }
}
