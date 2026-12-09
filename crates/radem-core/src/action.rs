//! Actions a button (or the API) can trigger.
use serde::{Deserialize, Serialize};

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum KeyMode {
    /// Press and release once when the button goes down.
    #[default]
    Tap,
    /// Held for as long as the button is held.
    Hold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum MouseAction {
    Left,
    Right,
    Middle,
    Back,
    Forward,
    DoubleClick,
    ScrollUp,
    ScrollDown,
    ScrollLeft,
    ScrollRight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum MediaKey {
    PlayPause,
    Stop,
    Next,
    Previous,
    VolumeUp,
    VolumeDown,
    Mute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum ShortcutId {
    #[serde(rename = "thisPC")]
    ThisPc,
    FileExplorer,
    TaskView,
    ShowDesktop,
    SwitchApps,
    Copy,
    Cut,
    Paste,
    Undo,
    Redo,
    SelectAll,
    Screenshot,
    Lock,
    Run,
    Settings,
    EmojiPanel,
    CloseWindow,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum SensitivityOp {
    /// Next stage, stopping at the last.
    StageUp,
    /// Previous stage, stopping at the first.
    StageDown,
    /// Next stage, wrapping to the first.
    Cycle,
    SetStage {
        index: usize,
    },
    /// Temporary DPI while held.
    Clutch {
        dpi: u16,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum ProfileOp {
    Next,
    Previous,
    Switch { id: String },
}

/// Something a button press (or the API) does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Action {
    /// The button's normal function.
    Default,
    Keys {
        keys: Vec<String>,
        #[serde(default)]
        mode: KeyMode,
    },
    Mouse {
        button: MouseAction,
    },
    Sensitivity(SensitivityOp),
    Profile(ProfileOp),
    Launch {
        target: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        args: Vec<String>,
    },
    Media {
        key: MediaKey,
    },
    Shortcut {
        id: ShortcutId,
    },
    Text {
        text: String,
    },
    Macro {
        id: String,
    },
    /// Hold to activate the Hypershift layer.
    Hypershift,
    Disable,
}

impl Action {
    /// True for actions that inject synthetic input (paused by the anti-cheat guard).
    pub fn injects_input(&self) -> bool {
        matches!(
            self,
            Action::Keys { .. }
                | Action::Mouse { .. }
                | Action::Media { .. }
                | Action::Shortcut { .. }
                | Action::Text { .. }
                | Action::Macro { .. }
        )
    }
}
