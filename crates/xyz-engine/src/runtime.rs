//! Runs the [`Engine`] on its own thread. Everything else talks to it through an
//! [`EngineHandle`] (jobs in, results back) and receives [`Event`]s via subscribers.
use crate::engine::{Engine, EngineError, Event, Input};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

type Job = Box<dyn FnOnce(&mut Engine) + Send>;
type Subscriber = Box<dyn Fn(&Event) + Send>;

enum Msg {
    Job(Job),
    Stop,
}

/// Cloneable handle to the engine thread.
#[derive(Clone)]
pub struct EngineHandle {
    tx: Sender<Msg>,
    subscribers: Arc<Mutex<Vec<Subscriber>>>,
}

#[derive(Debug, thiserror::Error)]
#[error("engine thread is not running")]
pub struct EngineGone;

impl EngineHandle {
    /// Runs `f` on the engine thread and returns its result.
    pub fn call<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Engine) -> T + Send + 'static,
    ) -> Result<T, EngineGone> {
        let (rtx, rrx) = mpsc::sync_channel(1);
        self.tx
            .send(Msg::Job(Box::new(move |e| {
                let _ = rtx.send(f(e));
            })))
            .map_err(|_| EngineGone)?;
        rrx.recv().map_err(|_| EngineGone)
    }

    /// Queues `f` without waiting.
    pub fn post(&self, f: impl FnOnce(&mut Engine) + Send + 'static) {
        let _ = self.tx.send(Msg::Job(Box::new(f)));
    }

    /// Sends an input and waits for the outcome.
    pub fn input(&self, input: Input) -> Result<Result<(), EngineError>, EngineGone> {
        self.call(move |e| e.handle(input))
    }

    /// Sends an input without waiting (watchers). Errors are logged.
    pub fn input_async(&self, input: Input) {
        self.post(move |e| {
            if let Err(err) = e.handle(input) {
                tracing::warn!("input rejected: {err}");
            }
        });
    }

    /// Registers a callback for every event (called on the engine thread; keep it fast).
    pub fn subscribe(&self, f: impl Fn(&Event) + Send + 'static) {
        self.subscribers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(Box::new(f));
    }

    pub fn stop(&self) {
        let _ = self.tx.send(Msg::Stop);
    }
}

/// Starts the engine thread.
pub fn spawn(engine: Engine) -> (EngineHandle, JoinHandle<()>) {
    let (tx, rx): (Sender<Msg>, Receiver<Msg>) = mpsc::channel();
    let subscribers: Arc<Mutex<Vec<Subscriber>>> = Arc::default();
    let subs = subscribers.clone();
    let join = std::thread::Builder::new()
        .name("engine".into())
        .spawn(move || {
            let mut engine = engine;
            while let Ok(Msg::Job(job)) = rx.recv() {
                job(&mut engine);
                let events = engine.drain_events();
                if !events.is_empty() {
                    let subs = subs.lock().unwrap_or_else(|e| e.into_inner());
                    for ev in &events {
                        tracing::debug!(?ev, "event");
                        for s in subs.iter() {
                            s(ev);
                        }
                    }
                }
            }
        })
        .expect("spawn engine thread");
    (EngineHandle { tx, subscribers }, join)
}
