//! App settings (`settings.json`).
use crate::error::{check_version, CoreError};
use crate::validate::is_valid_id;
use serde::{Deserialize, Serialize};

pub const SETTINGS_VERSION: u32 = 1;
pub const DEFAULT_PORT: u16 = 47821;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Lan {
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Api {
    pub port: u16,
    pub lan: Lan,
}

impl Default for Api {
    fn default() -> Self {
        Self {
            port: DEFAULT_PORT,
            lan: Lan::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Stats {
    pub enabled: bool,
    pub per_app: bool,
}

impl Default for Stats {
    fn default() -> Self {
        Self {
            enabled: true,
            per_app: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Updates {
    pub check_daily: bool,
}

impl Default for Updates {
    fn default() -> Self {
        Self { check_daily: true }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AppLink {
    pub exe: String,
    pub profile: String,
    #[serde(default)]
    pub disable_remap: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub version: u32,
    pub active_profile: Option<String>,
    pub fallback_profile: Option<String>,
    pub start_with_windows: bool,
    pub active_theme: String,
    pub api: Api,
    pub stats: Stats,
    pub updates: Updates,
    pub app_links: Vec<AppLink>,
    pub language: String,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            active_profile: None,
            fallback_profile: None,
            start_with_windows: true,
            active_theme: "graphite-ice".into(),
            api: Api::default(),
            stats: Stats::default(),
            updates: Updates::default(),
            app_links: vec![],
            language: "en".into(),
            extra: Default::default(),
        }
    }
}

impl Settings {
    pub fn from_json(text: &str) -> Result<Self, CoreError> {
        let v: serde_json::Value = serde_json::from_str(text)?;
        check_version(&v, SETTINGS_VERSION)?;
        Ok(serde_json::from_value(v)?)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("settings serialise")
    }

    pub fn validate(&self) -> Result<(), CoreError> {
        let mut errs = Vec::new();
        if self.api.port < 1024 {
            errs.push(format!("api port {} must be 1024-65535", self.api.port));
        }
        for id in [&self.active_profile, &self.fallback_profile]
            .into_iter()
            .flatten()
        {
            if !is_valid_id(id) {
                errs.push(format!("profile id {id:?} invalid"));
            }
        }
        for l in &self.app_links {
            if !l.exe.to_ascii_lowercase().ends_with(".exe") || l.exe.contains(['\\', '/']) {
                errs.push(format!("app link {:?}: must be an .exe file name", l.exe));
            }
            if !is_valid_id(&l.profile) {
                errs.push(format!(
                    "app link {:?}: invalid profile id {:?}",
                    l.exe, l.profile
                ));
            }
        }
        if errs.is_empty() {
            Ok(())
        } else {
            Err(CoreError::Invalid(errs))
        }
    }

    /// The app link for a process name (case-insensitive).
    pub fn link_for_exe(&self, exe: &str) -> Option<&AppLink> {
        self.app_links
            .iter()
            .find(|l| l.exe.eq_ignore_ascii_case(exe))
    }
}
