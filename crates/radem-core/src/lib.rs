//! Domain model (pure, no I/O).
pub mod action;
pub mod anticheat;
pub mod error;
pub mod keys;
pub mod macros;
pub mod profile;
pub mod schema;
pub mod settings;
pub mod theme;
pub mod validate;

pub use error::CoreError;
