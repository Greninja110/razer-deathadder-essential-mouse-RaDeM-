//! The background engine.
pub mod autostart;
pub mod engine;
pub mod firewall;
pub mod hotplug;
pub mod input;
pub mod persist;
pub mod runtime;
pub mod store;
pub mod update;
#[cfg(windows)]
pub mod win;

pub use engine::{Engine, EngineError, Event, Input, Snapshot, Status};
pub use persist::{MemPersist, Persist};
pub use runtime::EngineHandle;
