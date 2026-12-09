//! Application branding. Every user-visible name in the codebase must come from here,
//! so that renaming the app only requires editing `brand.toml`.
include!(concat!(env!("OUT_DIR"), "/brand.rs"));

/// Version of the workspace (all crates share it).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Executable file name for a component, e.g. `exe("engine")` → `radem-engine.exe`.
pub fn exe(component: &str) -> String {
    format!("{SLUG}-{component}.exe")
}
