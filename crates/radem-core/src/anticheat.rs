//! Anti-cheat guard list: games where input injection is paused.
use crate::error::{check_version, CoreError};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Entry {
    pub exe: String,
    pub name: String,
    pub system: String,
}

/// The built-in list shipped in the repo (`anticheat/list.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AntiCheatList {
    pub version: u32,
    pub entries: Vec<Entry>,
}

/// User changes (`anticheat.json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct AntiCheatOverrides {
    pub added: Vec<String>,
    pub removed: Vec<String>,
}

/// The effective, case-insensitive set of guarded executables.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AntiCheatSet(HashSet<String>);

impl AntiCheatSet {
    pub fn matches(&self, exe: &str) -> bool {
        self.0.contains(&exe.to_ascii_lowercase())
    }
}

impl AntiCheatList {
    pub fn from_json(text: &str) -> Result<Self, CoreError> {
        let v: serde_json::Value = serde_json::from_str(text)?;
        check_version(&v, 1)?;
        Ok(serde_json::from_value(v)?)
    }

    pub fn effective(&self, o: &AntiCheatOverrides) -> AntiCheatSet {
        let removed: HashSet<String> = o.removed.iter().map(|e| e.to_ascii_lowercase()).collect();
        AntiCheatSet(
            self.entries
                .iter()
                .map(|e| e.exe.to_ascii_lowercase())
                .chain(o.added.iter().map(|e| e.to_ascii_lowercase()))
                .filter(|e| !removed.contains(e))
                .collect(),
        )
    }
}

/// The list compiled into the binary.
pub fn builtin() -> AntiCheatList {
    AntiCheatList::from_json(include_str!("../../../anticheat/list.json"))
        .expect("built-in anti-cheat list is valid")
}
