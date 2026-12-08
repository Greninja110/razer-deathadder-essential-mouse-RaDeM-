//! Profiles: one file per profile (`profiles/<id>.json`).
use crate::action::Action;
use crate::error::{check_version, CoreError};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const PROFILE_VERSION: u32 = 1;

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum Button {
    Left,
    Right,
    Middle,
    WheelUp,
    WheelDown,
    Back,
    Forward,
}

impl Button {
    pub const ALL: [Button; 7] = [
        Button::Left,
        Button::Right,
        Button::Middle,
        Button::WheelUp,
        Button::WheelDown,
        Button::Back,
        Button::Forward,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Button::Left => "left",
            Button::Right => "right",
            Button::Middle => "middle",
            Button::WheelUp => "wheelUp",
            Button::WheelDown => "wheelDown",
            Button::Back => "back",
            Button::Forward => "forward",
        }
    }
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum Layer {
    Standard,
    Hypershift,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Stage {
    pub x: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<u16>,
}

impl Stage {
    pub fn new(x: u16) -> Self {
        Self { x, y: None }
    }
    /// (x, y), where a missing y equals x.
    pub fn dpi(&self) -> (u16, u16) {
        (self.x, self.y.unwrap_or(self.x))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Performance {
    pub polling_rate: u16,
    pub stages: Vec<Stage>,
    pub active_stage: usize,
    pub stages_enabled: bool,
}

impl Default for Performance {
    fn default() -> Self {
        Self {
            polling_rate: 1000,
            stages: [400, 800, 1600, 3200, 6400]
                .into_iter()
                .map(Stage::new)
                .collect(),
            active_stage: 1,
            stages_enabled: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Effect {
    Static,
    Breathing,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ZoneLighting {
    pub effect: Effect,
    /// 0–100 %.
    pub brightness: u8,
}

impl Default for ZoneLighting {
    fn default() -> Self {
        Self {
            effect: Effect::Static,
            brightness: 100,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Lighting {
    pub zones: BTreeMap<String, ZoneLighting>,
    pub link_zones: bool,
    pub off_when_display_off: bool,
    pub off_when_idle_minutes: Option<u8>,
}

impl Default for Lighting {
    fn default() -> Self {
        Self {
            zones: BTreeMap::new(),
            link_zones: true,
            off_when_display_off: false,
            off_when_idle_minutes: None,
        }
    }
}

impl Performance {
    /// The stage index after applying `op`, or `None` if `op` doesn't change stage
    /// (clutch) or targets a stage that doesn't exist.
    pub fn stage_after(&self, op: &crate::action::SensitivityOp) -> Option<usize> {
        use crate::action::SensitivityOp::*;
        let n = self.stages.len();
        if n == 0 {
            return None;
        }
        let cur = self.active_stage.min(n - 1);
        match op {
            StageUp => Some((cur + 1).min(n - 1)),
            StageDown => Some(cur.saturating_sub(1)),
            Cycle => Some((cur + 1) % n),
            SetStage { index } => (*index < n).then_some(*index),
            Clutch { .. } => None,
        }
    }

    /// DPI of the active stage.
    pub fn active_dpi(&self) -> Option<(u16, u16)> {
        self.stages.get(self.active_stage).map(Stage::dpi)
    }
}

impl Lighting {
    /// Settings for a zone (defaults when the profile doesn't mention it).
    pub fn zone(&self, id: &str) -> ZoneLighting {
        self.zones.get(id).copied().unwrap_or_default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct Bindings {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub standard: BTreeMap<Button, Action>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub hypershift: BTreeMap<Button, Action>,
}

impl Bindings {
    fn layer(&self, layer: Layer) -> &BTreeMap<Button, Action> {
        match layer {
            Layer::Standard => &self.standard,
            Layer::Hypershift => &self.hypershift,
        }
    }
    fn layer_mut(&mut self, layer: Layer) -> &mut BTreeMap<Button, Action> {
        match layer {
            Layer::Standard => &mut self.standard,
            Layer::Hypershift => &mut self.hypershift,
        }
    }
    /// The binding stored for exactly this layer (no fallback).
    pub fn get(&self, layer: Layer, button: Button) -> Option<&Action> {
        self.layer(layer).get(&button)
    }
    pub fn set(&mut self, layer: Layer, button: Button, action: Action) {
        self.layer_mut(layer).insert(button, action);
    }
    pub fn remove(&mut self, layer: Layer, button: Button) -> Option<Action> {
        self.layer_mut(layer).remove(&button)
    }
    pub fn is_empty(&self) -> bool {
        self.standard.is_empty() && self.hypershift.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    #[serde(default = "current_version")]
    pub version: u32,
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    #[serde(default)]
    pub performance: Performance,
    #[serde(default)]
    pub lighting: Lighting,
    #[serde(default)]
    pub bindings: Bindings,
    /// Keys this build doesn't know about; preserved on save.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Profile {
    pub fn new(id: &str, name: &str) -> Self {
        Self {
            version: PROFILE_VERSION,
            id: id.into(),
            name: name.into(),
            icon: None,
            device: None,
            performance: Performance::default(),
            lighting: Lighting::default(),
            bindings: Bindings::default(),
            extra: Default::default(),
        }
    }

    pub fn from_json(text: &str) -> Result<Self, CoreError> {
        let value: serde_json::Value = serde_json::from_str(text)?;
        check_version(&value, PROFILE_VERSION)?;
        Ok(serde_json::from_value(value)?)
    }

    /// The effective action for a button: the layer's binding, else (in Hypershift) the
    /// Standard binding, else `Default`.
    pub fn resolve(&self, layer: Layer, button: Button) -> Action {
        self.bindings
            .get(layer, button)
            .or_else(|| {
                (layer == Layer::Hypershift)
                    .then(|| self.bindings.get(Layer::Standard, button))
                    .flatten()
            })
            .cloned()
            .unwrap_or(Action::Default)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("profile serialises")
    }
}

fn current_version() -> u32 {
    PROFILE_VERSION
}
