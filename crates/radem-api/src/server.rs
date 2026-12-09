//! Owns the API listener: starts it, switches port / LAN live, stops it.
use crate::{serve, ApiState};
use radem_core::settings::Api;
use radem_engine::Event;
use std::io;
use std::net::{Ipv4Addr, TcpListener};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tokio::runtime::Handle;
use tokio::sync::oneshot;

struct Running {
    port: u16,
    lan: bool,
    stop: oneshot::Sender<()>,
}

type Hook = Box<dyn Fn(&Api) + Send + Sync>;

struct Inner {
    rt: Handle,
    state: ApiState,
    running: Mutex<Option<Running>>,
    on_applied: Mutex<Option<Hook>>,
}

pub struct ApiServer {
    inner: Arc<Inner>,
    rt_stop: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

fn bind(port: u16, lan: bool) -> io::Result<TcpListener> {
    let ip = if lan {
        Ipv4Addr::UNSPECIFIED
    } else {
        Ipv4Addr::LOCALHOST
    };
    let l = TcpListener::bind((ip, port))?;
    l.set_nonblocking(true)?;
    Ok(l)
}

/// Binds, retrying for a moment while a just-stopped listener releases the port.
fn bind_retry(port: u16, lan: bool) -> io::Result<TcpListener> {
    let end = Instant::now() + Duration::from_secs(2);
    loop {
        match bind(port, lan) {
            Ok(l) => return Ok(l),
            Err(e) if Instant::now() >= end => return Err(e),
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

impl Inner {
    fn launch(&self, l: TcpListener, port: u16, lan: bool) -> Running {
        let (tx, rx) = oneshot::channel::<()>();
        let state = self.state.clone();
        self.rt.spawn(async move {
            match tokio::net::TcpListener::from_std(l) {
                Ok(l) => {
                    tracing::info!(
                        "API listening on {}:{port}",
                        if lan { "0.0.0.0" } else { "127.0.0.1" }
                    );
                    serve(l, state, async {
                        let _ = rx.await;
                    })
                    .await
                }
                Err(e) => tracing::error!("API listener: {e}"),
            }
        });
        Running {
            port,
            lan,
            stop: tx,
        }
    }

    fn apply(&self, api: &Api) -> io::Result<()> {
        let (port, lan) = (api.port, api.lan.enabled);
        let mut cur = self.running.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(r) = cur.as_ref() {
            if r.port == port && r.lan == lan {
                return Ok(());
            }
        }
        if cur.as_ref().is_some_and(|r| r.port == port) {
            // Same port, different interface: release first, then rebind.
            let old = cur.take().expect("checked");
            let old_lan = old.lan;
            let _ = old.stop.send(());
            match bind_retry(port, lan) {
                Ok(l) => *cur = Some(self.launch(l, port, lan)),
                Err(e) => {
                    if let Ok(l) = bind_retry(port, old_lan) {
                        *cur = Some(self.launch(l, port, old_lan));
                    }
                    return Err(e);
                }
            }
        } else {
            let l = bind(port, lan)?;
            if let Some(old) = cur.replace(self.launch(l, port, lan)) {
                let _ = old.stop.send(());
            }
        }
        drop(cur);
        if let Some(hook) = self
            .on_applied
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            hook(api);
        }
        Ok(())
    }
}

impl ApiServer {
    /// Starts the API on its own thread. Fails if the port can't be bound.
    pub fn start(state: ApiState, api: &Api) -> io::Result<Self> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let handle = rt.handle().clone();
        let (rt_stop, rt_wait) = oneshot::channel::<()>();
        let thread = std::thread::Builder::new()
            .name("api".into())
            .spawn(move || {
                rt.block_on(async {
                    let _ = rt_wait.await;
                });
                rt.shutdown_timeout(Duration::from_secs(1));
            })?;
        let inner = Arc::new(Inner {
            rt: handle,
            state: state.clone(),
            running: Mutex::new(None),
            on_applied: Mutex::new(None),
        });
        let server = Self {
            inner: inner.clone(),
            rt_stop: Some(rt_stop),
            thread: Some(thread),
        };
        let l = bind(api.port, api.lan.enabled)?;
        *inner.running.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(inner.launch(l, api.port, api.lan.enabled));

        // Follow port/LAN changes saved through the API or hand-edited files.
        let weak = Arc::downgrade(&inner);
        state.engine.subscribe(move |ev| {
            if !matches!(ev, Event::ApiSettingsChanged) {
                return;
            }
            let Some(inner) = weak.upgrade() else { return };
            let rt = inner.rt.clone();
            // Off the engine thread: reading settings needs the engine.
            rt.spawn(async move {
                let Ok(api) = inner.state.call(|e| e.settings().api.clone()).await else { return };
                let i2 = inner.clone();
                let res = tokio::task::spawn_blocking(move || i2.apply(&api)).await;
                if let Ok(Err(e)) = res {
                    tracing::error!("could not switch the API listener: {e}");
                    inner.state.emit(serde_json::json!({ "type": "error", "message": format!("API port change failed: {e}") }));
                }
            });
        });
        Ok(server)
    }

    /// Switches to a new port / LAN setting. On failure the old listener keeps running.
    pub fn apply(&self, api: &Api) -> io::Result<()> {
        self.inner.apply(api)
    }

    /// Called after every successful switch (e.g. to update the firewall rule).
    pub fn on_applied(&self, f: impl Fn(&Api) + Send + Sync + 'static) {
        *self
            .inner
            .on_applied
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(Box::new(f));
    }

    pub fn port(&self) -> u16 {
        self.inner
            .running
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map_or(0, |r| r.port)
    }

    pub fn lan(&self) -> bool {
        self.inner
            .running
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .is_some_and(|r| r.lan)
    }

    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        if let Some(r) = self
            .inner
            .running
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            let _ = r.stop.send(());
        }
        if let Some(tx) = self.rt_stop.take() {
            let _ = tx.send(());
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for ApiServer {
    fn drop(&mut self) {
        self.shutdown();
    }
}
