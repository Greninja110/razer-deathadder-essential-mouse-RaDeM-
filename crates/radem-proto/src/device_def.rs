//! Device definitions (`devices/*.json`): what a mouse supports and how to talk to it.
use crate::command::{Led, Protocol};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Errors loading a device definition.
#[derive(Debug, thiserror::Error)]
pub enum DefError {
    #[error("invalid device definition JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid device definition: {0}")]
    Invalid(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Tested,
    Community,
    Experimental,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DpiRange {
    pub min: u16,
    pub max: u16,
    pub step: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum LightingColor {
    /// Single-colour LEDs: only brightness and effect.
    Fixed,
    Rgb,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Zone {
    pub id: String,
    #[schemars(with = "String")]
    #[serde(deserialize_with = "led", serialize_with = "ser_led")]
    pub led: Led,
    #[serde(default)]
    pub label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Lighting {
    pub zones: Vec<Zone>,
    pub effects: Vec<String>,
    pub color: LightingColor,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Txn {
    #[schemars(with = "String")]
    #[serde(deserialize_with = "hex_u8", serialize_with = "ser_u8")]
    pub default: u8,
    #[schemars(with = "String")]
    #[serde(deserialize_with = "hex_u8", serialize_with = "ser_u8")]
    pub firmware: u8,
}

impl Txn {
    pub fn to_protocol(&self) -> Protocol {
        Protocol {
            txn_default: self.default,
            txn_firmware: self.firmware,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProtocolDef {
    pub interface: i32,
    #[schemars(with = "String")]
    #[serde(deserialize_with = "hex_u16", serialize_with = "ser_u16")]
    pub usage_page: u16,
    #[schemars(with = "String")]
    #[serde(deserialize_with = "hex_u16", serialize_with = "ser_u16")]
    pub usage: u16,
    pub txn: Txn,
}

/// A supported (or experimental) device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeviceDef {
    pub id: String,
    pub name: String,
    #[schemars(with = "String")]
    #[serde(deserialize_with = "hex_u16", serialize_with = "ser_u16")]
    pub vid: u16,
    #[schemars(with = "String")]
    #[serde(deserialize_with = "hex_u16", serialize_with = "ser_u16")]
    pub pid: u16,
    pub status: Status,
    pub dpi: DpiRange,
    pub polling_rates: Vec<u16>,
    pub lighting: Lighting,
    pub buttons: Vec<String>,
    pub protocol: ProtocolDef,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

impl DeviceDef {
    /// Parses and validates a definition.
    pub fn from_json(text: &str) -> Result<Self, DefError> {
        let d: DeviceDef = serde_json::from_str(text)?;
        if d.dpi.step == 0 {
            return Err(DefError::Invalid("dpi.step must be > 0".into()));
        }
        if d.dpi.min == 0 || d.dpi.min > d.dpi.max {
            return Err(DefError::Invalid("dpi.min must be in 1..=dpi.max".into()));
        }
        Ok(d)
    }
}

const BUILTIN: &[&str] = &[
    include_str!("../../../devices/deathadder-essential-2021.json"),
    include_str!("../../../devices/deathadder-essential.json"),
    include_str!("../../../devices/deathadder-essential-white.json"),
];

/// Definitions compiled into the binary.
pub fn builtin_devices() -> Vec<DeviceDef> {
    BUILTIN
        .iter()
        .map(|t| DeviceDef::from_json(t).expect("built-in device definition is valid"))
        .collect()
}

fn parse_hex(s: &str) -> Option<u32> {
    let s = s.trim();
    let h = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X"))?;
    u32::from_str_radix(h, 16).ok()
}

fn hex_u16<'de, D: Deserializer<'de>>(d: D) -> Result<u16, D::Error> {
    let s = String::deserialize(d)?;
    parse_hex(&s)
        .and_then(|v| u16::try_from(v).ok())
        .ok_or_else(|| serde::de::Error::custom(format!("expected hex like \"0x1532\", got {s:?}")))
}

fn hex_u8<'de, D: Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
    let s = String::deserialize(d)?;
    parse_hex(&s)
        .and_then(|v| u8::try_from(v).ok())
        .ok_or_else(|| {
            serde::de::Error::custom(format!("expected hex byte like \"0x3F\", got {s:?}"))
        })
}

fn led<'de, D: Deserializer<'de>>(d: D) -> Result<Led, D::Error> {
    hex_u8(d).map(Led)
}

fn ser_u16<S: Serializer>(v: &u16, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&format!("0x{v:04X}"))
}

fn ser_u8<S: Serializer>(v: &u8, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&format!("0x{v:02X}"))
}

fn ser_led<S: Serializer>(v: &Led, s: S) -> Result<S::Ok, S::Error> {
    ser_u8(&v.0, s)
}
