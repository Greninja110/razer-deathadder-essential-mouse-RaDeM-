//! Themes (`themes/<id>.json`): colour tokens for the GUI.
use crate::error::{check_version, CoreError};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const THEME_VERSION: u32 = 1;

/// Tokens every theme must define.
pub const REQUIRED_TOKENS: &[&str] = &[
    "bg",
    "surface1",
    "surface2",
    "border",
    "text",
    "textMuted",
    "accent",
    "accentContrast",
    "hypershift",
    "success",
    "warning",
    "danger",
    "ledGlow",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Dark,
    Light,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Fonts {
    pub ui: String,
    pub mono: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Theme {
    pub version: u32,
    pub id: String,
    pub name: String,
    pub mode: Mode,
    pub colors: BTreeMap<String, String>,
    #[serde(default = "default_radius")]
    pub radius: u8,
    pub font: Fonts,
    #[serde(default)]
    pub built_in: bool,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

fn default_radius() -> u8 {
    10
}

fn parse_hex(c: &str) -> Option<[u8; 3]> {
    let h = c.strip_prefix('#')?;
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

fn luminance([r, g, b]: [u8; 3]) -> f64 {
    let lin = |c: u8| {
        let c = c as f64 / 255.0;
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

/// WCAG 2.x contrast ratio between two `#RRGGBB` colours.
pub fn contrast_ratio(a: &str, b: &str) -> Option<f64> {
    let (la, lb) = (luminance(parse_hex(a)?), luminance(parse_hex(b)?));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    Some((hi + 0.05) / (lo + 0.05))
}

impl Theme {
    pub fn from_json(text: &str) -> Result<Self, CoreError> {
        let v: serde_json::Value = serde_json::from_str(text)?;
        check_version(&v, THEME_VERSION)?;
        Ok(serde_json::from_value(v)?)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("theme serialises")
    }

    pub fn validate(&self) -> Result<(), CoreError> {
        let mut errs = Vec::new();
        if !crate::validate::is_valid_id(&self.id) {
            errs.push(format!("theme id {:?} invalid", self.id));
        }
        for t in REQUIRED_TOKENS {
            match self.colors.get(*t) {
                None => errs.push(format!("missing colour {t}")),
                Some(c) if parse_hex(c).is_none() => {
                    errs.push(format!("colour {t} = {c:?} is not #RRGGBB"))
                }
                _ => {}
            }
        }
        if errs.is_empty() {
            Ok(())
        } else {
            Err(CoreError::Invalid(errs))
        }
    }

    /// Readability warnings (WCAG AA): text 4.5:1, muted text 3:1, accent text 4.5:1.
    pub fn contrast_warnings(&self) -> Vec<String> {
        let pairs = [
            ("text", "bg", 4.5),
            ("text", "surface1", 4.5),
            ("text", "surface2", 4.5),
            ("textMuted", "bg", 3.0),
            ("accentContrast", "accent", 4.5),
        ];
        pairs
            .iter()
            .filter_map(|(fg, bg, min)| {
                let r = contrast_ratio(self.colors.get(*fg)?, self.colors.get(*bg)?)?;
                (r < *min).then(|| format!("{fg} on {bg}: contrast {r:.2}:1 is below {min}:1"))
            })
            .collect()
    }
}

/// The built-in themes compiled into the binary (`themes/*.json`), default first.
pub fn builtin_themes() -> Vec<Theme> {
    [
        include_str!("../../../themes/graphite-ice.json"),
        include_str!("../../../themes/porcelain.json"),
        include_str!("../../../themes/ember.json"),
        include_str!("../../../themes/mint-terminal.json"),
        include_str!("../../../themes/midnight-violet.json"),
        include_str!("../../../themes/oled-black.json"),
        include_str!("../../../themes/high-contrast.json"),
    ]
    .iter()
    .map(|t| {
        let mut theme = Theme::from_json(t).expect("built-in theme is valid");
        theme.built_in = true;
        theme
    })
    .collect()
}
