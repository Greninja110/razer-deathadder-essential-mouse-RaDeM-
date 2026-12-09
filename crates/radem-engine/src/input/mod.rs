//! Input remapping: routing physical button events to actions, executing them,
//! macros, recording, and the panic switch. Platform-free; the Windows hook and
//! SendInput injector live in `input::win`.
mod actions;
mod out;
mod record;
#[cfg(windows)]
pub mod win;

pub use out::{FakeInjector, Injector, Out};

use crate::engine::Input;
use radem_core::action::{Action, KeyMode, ProfileOp, SensitivityOp};
use radem_core::macros::{Macro, Playback, Step};
use radem_core::profile::{Bindings, Button, Layer};
use record::Recorder;
use serde_json::json;
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What the router needs from the engine: the active profile's bindings and the guard.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RemapView {
    pub bindings: Bindings,
    /// Anti-cheat guard (or an app link with remapping disabled).
    pub guard: bool,
    pub macros: Arc<BTreeMap<String, Macro>>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum InputError {
    #[error("input injection is paused (anti-cheat guard or remapping paused)")]
    Paused,
    #[error("no such macro: {0}")]
    UnknownMacro(String),
    #[error("too many macros running")]
    TooMany,
}

/// Counted for usage statistics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trigger {
    Remap(Button),
    Macro(String),
}

const MAX_MACROS: usize = 8;

/// What a held physical button did on its way down, so the release undoes exactly that.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Held {
    Pass,
    Swallow,
    Hypershift,
    Job(u64),
}

enum Job {
    Begin { id: u64, action: Action },
    End { id: u64 },
    Flush(mpsc::Sender<()>),
}

type EngineSink = Box<dyn Fn(Input) + Send + Sync>;
type EventSink = Box<dyn Fn(serde_json::Value) + Send + Sync>;
type TriggerSink = Box<dyn Fn(Trigger) + Send + Sync>;
type RecordHook = Box<dyn Fn(bool) + Send + Sync>;

struct RouterState {
    view: Arc<RemapView>,
    guard_override: Option<bool>,
    held: HashMap<Button, Held>,
    hypershift: u32,
}

struct ExecState {
    /// Releases owed for each held job.
    owed: HashMap<u64, Vec<Out>>,
    /// Macro ids started by a held job (for whileHeld).
    macro_jobs: HashMap<u64, String>,
}

struct MacroRun {
    generation: u64,
    cancel: Arc<AtomicBool>,
}

pub struct InputSystem {
    router: Mutex<RouterState>,
    paused: AtomicBool,
    next_id: AtomicU64,
    jobs: Mutex<mpsc::Sender<Job>>,
    injector: Arc<Mutex<Box<dyn Injector>>>,
    exec: Mutex<ExecState>,
    engine: EngineSink,
    running: Mutex<HashMap<String, MacroRun>>,
    generation: AtomicU64,
    recorder: Mutex<Recorder>,
    events: Mutex<Option<EventSink>>,
    triggers: Mutex<Option<TriggerSink>>,
    record_hook: Mutex<Option<RecordHook>>,
    /// Clients that want `button.pressed` events (e.g. Studio's Buttons tab).
    press_listeners: AtomicUsize,
    me: std::sync::Weak<InputSystem>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl InputSystem {
    /// `engine` receives engine-level actions (DPI stages, clutch, profile switches).
    pub fn new(
        injector: Box<dyn Injector>,
        engine: impl Fn(Input) + Send + Sync + 'static,
    ) -> Arc<Self> {
        let (tx, rx) = mpsc::channel::<Job>();
        let sys = Arc::new_cyclic(|me| Self {
            router: Mutex::new(RouterState {
                view: Arc::default(),
                guard_override: None,
                held: HashMap::new(),
                hypershift: 0,
            }),
            paused: AtomicBool::new(false),
            next_id: AtomicU64::new(1),
            jobs: Mutex::new(tx),
            injector: Arc::new(Mutex::new(injector)),
            exec: Mutex::new(ExecState {
                owed: HashMap::new(),
                macro_jobs: HashMap::new(),
            }),
            engine: Box::new(engine),
            running: Mutex::new(HashMap::new()),
            generation: AtomicU64::new(0),
            recorder: Mutex::new(Recorder::default()),
            events: Mutex::new(None),
            triggers: Mutex::new(None),
            press_listeners: AtomicUsize::new(0),
            record_hook: Mutex::new(None),
            me: me.clone(),
        });
        let weak = Arc::downgrade(&sys);
        std::thread::Builder::new()
            .name("input-exec".into())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    let Some(sys) = weak.upgrade() else { return };
                    sys.run_job(job);
                }
            })
            .expect("spawn executor");
        sys
    }

    pub fn set_event_sink(&self, f: impl Fn(serde_json::Value) + Send + Sync + 'static) {
        *lock(&self.events) = Some(Box::new(f));
    }

    pub fn set_trigger_sink(&self, f: impl Fn(Trigger) + Send + Sync + 'static) {
        *lock(&self.triggers) = Some(Box::new(f));
    }

    /// Called with `true`/`false` when recording starts/stops (to install the keyboard hook).
    pub fn set_record_hook(&self, f: impl Fn(bool) + Send + Sync + 'static) {
        *lock(&self.record_hook) = Some(Box::new(f));
    }

    /// Starts reporting physical presses as `button.pressed` events (counted: call
    /// `remove_press_listener` once for each call). Nothing is sent while the count is 0.
    pub fn add_press_listener(&self) {
        self.press_listeners.fetch_add(1, Ordering::Relaxed);
    }

    pub fn remove_press_listener(&self) {
        let mut n = self.press_listeners.load(Ordering::Relaxed);
        while n > 0 {
            match self.press_listeners.compare_exchange_weak(
                n,
                n - 1,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => return,
                Err(actual) => n = actual,
            }
        }
    }

    fn emit(&self, v: serde_json::Value) {
        if let Some(f) = lock(&self.events).as_ref() {
            f(v);
        }
    }

    fn trigger(&self, t: Trigger) {
        if let Some(f) = lock(&self.triggers).as_ref() {
            f(t);
        }
    }

    pub fn set_view(&self, view: RemapView) {
        lock(&self.router).view = Arc::new(view);
    }

    /// Forces the guard on/off regardless of the view (tests, API).
    pub fn set_guard(&self, on: bool) {
        lock(&self.router).guard_override = Some(on);
    }

    fn guard(r: &RouterState) -> bool {
        r.guard_override.unwrap_or(r.view.guard)
    }

    fn send(&self, job: Job) {
        let _ = lock(&self.jobs).send(job);
    }

    // ---------------------------------------------------------------- routing

    /// A physical button went down/up. Returns `true` if the event must be swallowed.
    /// Constant-time: never blocks on I/O (safe inside a low-level hook).
    pub fn on_button(&self, button: Button, down: bool) -> bool {
        if self.press_listeners.load(Ordering::Relaxed) > 0 {
            self.emit(
                serde_json::json!({ "type": "button.pressed", "button": button, "down": down }),
            );
        }
        if self.paused.load(Ordering::Relaxed) {
            return false;
        }
        let mut r = lock(&self.router);
        if !down {
            return match r.held.remove(&button) {
                None | Some(Held::Pass) => false,
                Some(Held::Swallow) => true,
                Some(Held::Hypershift) => {
                    r.hypershift = r.hypershift.saturating_sub(1);
                    true
                }
                Some(Held::Job(id)) => {
                    drop(r);
                    self.send(Job::End { id });
                    true
                }
            };
        }
        let layer = if r.hypershift > 0 {
            Layer::Hypershift
        } else {
            Layer::Standard
        };
        let action = r
            .view
            .bindings
            .get(layer, button)
            .or_else(|| r.view.bindings.get(Layer::Standard, button))
            .cloned()
            .unwrap_or(Action::Default);
        let action = if Self::guard(&r) && action.injects_input() {
            Action::Default
        } else {
            action
        };
        // A repeated "down" without an "up" (shouldn't happen): release the old one first.
        if let Some(Held::Job(old)) = r.held.remove(&button) {
            self.send(Job::End { id: old });
        }
        let held = match action {
            Action::Default => Held::Pass,
            Action::Disable => Held::Swallow,
            Action::Hypershift => {
                r.hypershift += 1;
                Held::Hypershift
            }
            action => {
                let id = self.next_id.fetch_add(1, Ordering::Relaxed);
                r.held.insert(button, Held::Job(id));
                drop(r);
                self.send(Job::Begin { id, action });
                self.trigger(Trigger::Remap(button));
                return true;
            }
        };
        r.held.insert(button, held);
        held != Held::Pass
    }

    /// One wheel notch (`WheelUp`/`WheelDown`). Returns `true` if swallowed.
    pub fn on_wheel(&self, button: Button) -> bool {
        let swallow = self.on_button(button, true);
        self.on_button(button, false);
        swallow
    }

    // ---------------------------------------------------------------- execution

    fn inject(&self, outs: &[Out]) {
        let mut inj = lock(&self.injector);
        for o in outs {
            inj.send(o);
        }
    }

    fn run_job(self: &Arc<Self>, job: Job) {
        match job {
            Job::Flush(done) => {
                let _ = done.send(());
            }
            Job::Begin { id, action } => self.begin(id, action),
            Job::End { id } => {
                let owed = lock(&self.exec).owed.remove(&id);
                if let Some(outs) = owed {
                    self.inject(&outs);
                }
                let mac = lock(&self.exec).macro_jobs.remove(&id);
                if let Some(m) = mac {
                    self.macro_released(&m);
                }
            }
        }
    }

    fn hold(&self, id: u64, press: Vec<Out>, release: Vec<Out>) {
        self.inject(&press);
        if !release.is_empty() {
            lock(&self.exec).owed.insert(id, release);
        }
    }

    fn begin(self: &Arc<Self>, id: u64, action: Action) {
        match action {
            Action::Keys { keys, mode } => {
                let refs: Vec<&str> = keys.iter().map(String::as_str).collect();
                match mode {
                    KeyMode::Tap => self.inject(&actions::combo_tap(&refs)),
                    KeyMode::Hold => {
                        let press = refs.iter().map(|k| actions::key(k, true)).collect();
                        let release = refs.iter().rev().map(|k| actions::key(k, false)).collect();
                        self.hold(id, press, release);
                    }
                }
            }
            Action::Mouse { button } => {
                let (press, release) = actions::mouse(button);
                self.hold(id, press, release);
            }
            Action::Media { key } => self.inject(&actions::media(key)),
            Action::Shortcut { id: s } => self.inject(&actions::shortcut(s)),
            Action::Text { text } => self.inject(&[Out::Text(text)]),
            Action::Launch { target, args } => self.inject(&[Out::Launch { target, args }]),
            Action::Sensitivity(SensitivityOp::Clutch { dpi }) => {
                (self.engine)(Input::ClutchDown { dpi });
                // The release is an engine input (ClutchUp), tracked like a held macro.
                lock(&self.exec).macro_jobs.insert(id, CLUTCH.into());
            }
            Action::Sensitivity(op) => (self.engine)(Input::Sensitivity(op)),
            Action::Profile(op) => (self.engine)(match op {
                ProfileOp::Next => Input::ProfileStep { forward: true },
                ProfileOp::Previous => Input::ProfileStep { forward: false },
                ProfileOp::Switch { id } => Input::ActivateProfile { id },
            }),
            Action::Macro { id: m } => {
                lock(&self.exec).macro_jobs.insert(id, m.clone());
                self.macro_pressed(&m);
            }
            Action::Default | Action::Disable | Action::Hypershift => {}
        }
    }

    /// Waits until every queued job has run.
    pub fn flush(&self) {
        let (tx, rx) = mpsc::channel();
        self.send(Job::Flush(tx));
        let _ = rx.recv_timeout(Duration::from_secs(5));
    }

    /// Runs an action now (press and release), e.g. from the API.
    pub fn execute(&self, action: Action) -> Result<(), InputError> {
        if action.injects_input() && (self.is_paused() || Self::guard(&lock(&self.router))) {
            return Err(InputError::Paused);
        }
        if let Action::Macro { id } = &action {
            return self.run_macro(id);
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        self.send(Job::Begin { id, action });
        self.send(Job::End { id });
        Ok(())
    }

    /// Releases still owed by held jobs (for tests and diagnostics).
    pub fn held_outputs(&self) -> Vec<Out> {
        lock(&self.exec).owed.values().flatten().cloned().collect()
    }

    // ---------------------------------------------------------------- panic / pause

    /// Releases everything we hold, stops all macros and pauses remapping.
    pub fn panic(&self) {
        self.pause();
        let owed: Vec<Out> = {
            let mut ex = lock(&self.exec);
            ex.macro_jobs.retain(|_, m| m == CLUTCH);
            let clutch = !ex.macro_jobs.is_empty();
            ex.macro_jobs.clear();
            if clutch {
                (self.engine)(Input::ClutchUp);
            }
            ex.owed.drain().flat_map(|(_, v)| v).collect()
        };
        self.inject(&owed);
        self.stop_all_macros();
        self.emit(json!({ "type": "remap.paused", "paused": true, "panic": true }));
    }

    pub fn pause(&self) {
        self.paused.store(true, Ordering::SeqCst);
        let mut r = lock(&self.router);
        r.held.clear();
        r.hypershift = 0;
        drop(r);
        self.emit(json!({ "type": "remap.paused", "paused": true }));
    }

    pub fn resume(&self) {
        self.paused.store(false, Ordering::SeqCst);
        self.emit(json!({ "type": "remap.paused", "paused": false }));
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst)
    }

    // ---------------------------------------------------------------- macros

    fn macro_pressed(&self, id: &str) {
        if id == CLUTCH {
            return;
        }
        let playback = lock(&self.router).view.macros.get(id).map(|m| m.playback);
        match playback {
            Some(Playback::Toggle) if self.running_macros().iter().any(|r| r == id) => {
                self.stop_macro(id)
            }
            Some(_) => {
                let _ = self.run_macro(id);
            }
            None => {}
        }
    }

    fn macro_released(&self, id: &str) {
        if id == CLUTCH {
            (self.engine)(Input::ClutchUp);
            return;
        }
        let playback = lock(&self.router).view.macros.get(id).map(|m| m.playback);
        if playback == Some(Playback::WhileHeld) {
            self.stop_macro(id);
        }
    }

    /// Starts a macro (no-op if it is already running).
    pub fn run_macro(&self, id: &str) -> Result<(), InputError> {
        if self.is_paused() || Self::guard(&lock(&self.router)) {
            return Err(InputError::Paused);
        }
        let mac = lock(&self.router)
            .view
            .macros
            .get(id)
            .cloned()
            .ok_or_else(|| InputError::UnknownMacro(id.into()))?;
        let mut running = lock(&self.running);
        if running.contains_key(id) {
            return Ok(());
        }
        if running.len() >= MAX_MACROS {
            return Err(InputError::TooMany);
        }
        let generation = self.generation.fetch_add(1, Ordering::Relaxed);
        let cancel = Arc::new(AtomicBool::new(false));
        running.insert(
            id.to_string(),
            MacroRun {
                generation,
                cancel: cancel.clone(),
            },
        );
        drop(running);
        self.trigger(Trigger::Macro(id.to_string()));
        self.emit(json!({ "type": "macro.started", "id": id }));
        let injector = self.injector.clone();
        let done = self.done_callback();
        std::thread::Builder::new()
            .name(format!("macro-{id}"))
            .spawn(move || {
                play(&mac, &injector, &cancel);
                done(mac.id.clone(), generation);
            })
            .map_err(|_| InputError::TooMany)?;
        Ok(())
    }

    fn done_callback(&self) -> impl FnOnce(String, u64) + Send + 'static {
        let weak = self.me.clone();
        move |id, generation| {
            if let Some(sys) = weak.upgrade() {
                let mut running = lock(&sys.running);
                if running.get(&id).is_some_and(|r| r.generation == generation) {
                    running.remove(&id);
                }
                drop(running);
                sys.emit(json!({ "type": "macro.stopped", "id": id }));
            }
        }
    }

    pub fn stop_macro(&self, id: &str) {
        if let Some(r) = lock(&self.running).get(id) {
            r.cancel.store(true, Ordering::SeqCst);
        }
    }

    pub fn stop_all_macros(&self) {
        for r in lock(&self.running).values() {
            r.cancel.store(true, Ordering::SeqCst);
        }
    }

    pub fn running_macros(&self) -> Vec<String> {
        let mut v: Vec<String> = lock(&self.running).keys().cloned().collect();
        v.sort();
        v
    }

    // ---------------------------------------------------------------- recording

    pub fn record_start(&self) {
        lock(&self.recorder).start();
        if let Some(f) = lock(&self.record_hook).as_ref() {
            f(true);
        }
    }

    pub fn is_recording(&self) -> bool {
        lock(&self.recorder).is_active()
    }

    pub fn record_key(&self, key: &str, down: bool, t_ms: u64) {
        let step = lock(&self.recorder).key(key, down, t_ms);
        if let Some(s) = step {
            self.emit(json!({ "type": "macro.recordStep", "step": s }));
        }
    }

    pub fn record_button(&self, b: radem_core::macros::MacroMouseButton, down: bool, t_ms: u64) {
        let step = lock(&self.recorder).button(b, down, t_ms);
        if let Some(s) = step {
            self.emit(json!({ "type": "macro.recordStep", "step": s }));
        }
    }

    pub fn record_stop(&self) -> Vec<Step> {
        if let Some(f) = lock(&self.record_hook).as_ref() {
            f(false);
        }
        lock(&self.recorder).stop()
    }
}

const CLUTCH: &str = "\u{0}clutch";

/// Plays a macro until done or cancelled, then releases whatever it still holds.
fn play(m: &Macro, injector: &Arc<Mutex<Box<dyn Injector>>>, cancel: &AtomicBool) {
    let mut held: Vec<Out> = Vec::new();
    let send = |o: Out, held: &mut Vec<Out>| {
        if let Some(rel) = o.release() {
            held.push(rel);
        } else if matches!(
            o,
            Out::Key { down: false, .. } | Out::Button { down: false, .. }
        ) {
            if let Some(pos) = held.iter().position(|h| *h == o) {
                held.remove(pos);
            }
        }
        lock(injector).send(&o);
    };
    let wait = |ms: u32| -> bool {
        let mut left = ms as u64;
        while left > 0 {
            if cancel.load(Ordering::SeqCst) {
                return false;
            }
            let step = left.min(10);
            std::thread::sleep(Duration::from_millis(step));
            left -= step;
        }
        !cancel.load(Ordering::SeqCst)
    };
    let passes: Option<u32> = match m.playback {
        Playback::Once => Some(1),
        Playback::Repeat { count } => Some(count.max(1)),
        Playback::WhileHeld | Playback::Toggle => None,
    };
    let mut pass = 0u32;
    'outer: while passes.is_none_or(|n| pass < n) {
        for step in &m.steps {
            if cancel.load(Ordering::SeqCst) {
                break 'outer;
            }
            match step {
                Step::KeyDown(k) => send(actions::key(k, true), &mut held),
                Step::KeyUp(k) => send(actions::key(k, false), &mut held),
                Step::KeyTap(k) => {
                    send(actions::key(k, true), &mut held);
                    send(actions::key(k, false), &mut held);
                }
                Step::MouseDown(b) => send(
                    Out::Button {
                        button: *b,
                        down: true,
                    },
                    &mut held,
                ),
                Step::MouseUp(b) => send(
                    Out::Button {
                        button: *b,
                        down: false,
                    },
                    &mut held,
                ),
                Step::Click(b) => {
                    send(
                        Out::Button {
                            button: *b,
                            down: true,
                        },
                        &mut held,
                    );
                    send(
                        Out::Button {
                            button: *b,
                            down: false,
                        },
                        &mut held,
                    );
                }
                Step::Scroll(n) => send(
                    Out::Wheel {
                        notches: *n,
                        horizontal: false,
                    },
                    &mut held,
                ),
                Step::Delay(ms) => {
                    if !wait(m.delays.effective(*ms)) {
                        break 'outer;
                    }
                }
                Step::Text(t) => send(Out::Text(t.clone()), &mut held),
                Step::MoveBy { dx, dy } => send(Out::MoveBy { dx: *dx, dy: *dy }, &mut held),
                Step::MoveTo { x, y } => send(Out::MoveTo { x: *x, y: *y }, &mut held),
            }
        }
        pass += 1;
        // Looping macros without delays must not flood the input queue.
        if passes.is_none() && !wait(1) {
            break;
        }
    }
    let mut inj = lock(injector);
    for o in held.iter().rev() {
        inj.send(o);
    }
}
