//! Macros: one file per macro (`macros/<id>.json`).
use crate::error::{check_version, CoreError};
use crate::keys::is_valid_key;
use serde::{Deserialize, Serialize};

pub const MACRO_VERSION: u32 = 1;
pub const MAX_STEPS: usize = 10_000;
pub const MAX_DELAY_MS: u32 = 60_000;
pub const MAX_REPEAT: u32 = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum MacroMouseButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Step {
    KeyDown(String),
    KeyUp(String),
    KeyTap(String),
    MouseDown(MacroMouseButton),
    MouseUp(MacroMouseButton),
    Click(MacroMouseButton),
    /// Wheel notches; positive = up.
    Scroll(i32),
    /// Milliseconds.
    Delay(u32),
    Text(String),
    MoveBy {
        dx: i32,
        dy: i32,
    },
    MoveTo {
        x: i32,
        y: i32,
    },
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(tag = "mode", rename_all = "camelCase")]
pub enum Playback {
    #[default]
    Once,
    Repeat {
        count: u32,
    },
    /// Loops while the triggering button is held.
    WhileHeld,
    /// First press starts looping, second press stops.
    Toggle,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(tag = "mode", rename_all = "camelCase")]
pub enum DelayMode {
    #[default]
    Recorded,
    Fixed {
        ms: u32,
    },
    None,
}

impl DelayMode {
    /// The delay actually used for a recorded `Delay(ms)` step.
    pub fn effective(self, recorded_ms: u32) -> u32 {
        match self {
            DelayMode::Recorded => recorded_ms,
            DelayMode::Fixed { ms } => ms,
            DelayMode::None => 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Macro {
    #[serde(default = "current_version")]
    pub version: u32,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub steps: Vec<Step>,
    #[serde(default)]
    pub playback: Playback,
    #[serde(default)]
    pub delays: DelayMode,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Macro {
    pub fn new(id: &str, name: &str) -> Self {
        Self {
            version: MACRO_VERSION,
            id: id.into(),
            name: name.into(),
            steps: vec![],
            playback: Playback::Once,
            delays: DelayMode::Recorded,
            extra: Default::default(),
        }
    }

    pub fn from_json(text: &str) -> Result<Self, CoreError> {
        let v: serde_json::Value = serde_json::from_str(text)?;
        check_version(&v, MACRO_VERSION)?;
        Ok(serde_json::from_value(v)?)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("macro serialises")
    }

    pub fn validate(&self) -> Result<(), CoreError> {
        let mut errs = Vec::new();
        if !crate::validate::is_valid_id(&self.id) {
            errs.push(format!("macro id {:?} invalid", self.id));
        }
        if self.steps.len() > MAX_STEPS {
            errs.push(format!(
                "too many steps ({} > {MAX_STEPS})",
                self.steps.len()
            ));
        }
        for (i, s) in self.steps.iter().enumerate() {
            match s {
                Step::KeyDown(k) | Step::KeyUp(k) | Step::KeyTap(k) if !is_valid_key(k) => {
                    errs.push(format!("step {}: unknown key {k:?}", i + 1))
                }
                Step::Delay(ms) if *ms > MAX_DELAY_MS => {
                    errs.push(format!("step {}: delay {ms} ms over {MAX_DELAY_MS}", i + 1))
                }
                Step::Text(t) if t.is_empty() => errs.push(format!("step {}: empty text", i + 1)),
                _ => {}
            }
        }
        if let Playback::Repeat { count } = self.playback {
            if count == 0 || count > MAX_REPEAT {
                errs.push(format!("repeat count {count} outside 1..={MAX_REPEAT}"));
            }
        }
        if let DelayMode::Fixed { ms } = self.delays {
            if ms > MAX_DELAY_MS {
                errs.push(format!("fixed delay {ms} ms over {MAX_DELAY_MS}"));
            }
        }
        if errs.is_empty() {
            Ok(())
        } else {
            Err(CoreError::Invalid(errs))
        }
    }
}

fn current_version() -> u32 {
    MACRO_VERSION
}
