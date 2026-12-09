//! The engine core: owns state, decides the desired hardware state, and syncs the device.
//! It is synchronous and free of OS calls; watchers and the API feed it [`Input`]s.
use crate::persist::Persist;
use radem_core::action::{Action, SensitivityOp};
use radem_core::anticheat::AntiCheatSet;
use radem_core::macros::Macro;
use radem_core::profile::{Button, Layer};
use radem_core::profile::{Effect, Profile, ZoneLighting};
use radem_core::settings::Settings;
use radem_core::validate::{is_valid_id, validate_profile};
use radem_proto::device::{Device, DeviceError, EffectKind, Timing};
use radem_proto::device_def::{builtin_devices, DeviceDef, Status as DefStatus};
use radem_proto::report::ProtoError;
use radem_proto::transport::Transport;
use serde::Serialize;
use std::collections::BTreeMap;

/// Everything loaded from disk at start-up.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub settings: Settings,
    pub profiles: Vec<Profile>,
    pub macros: Vec<Macro>,
}

/// Something that happened (to the engine) or something asked of it.
pub enum Input {
    DeviceConnected {
        def: Box<DeviceDef>,
        transport: Box<dyn Transport>,
    },
    DeviceDisconnected,
    /// The PC woke from sleep.
    Resumed,
    /// Force a full re-send of the desired state.
    Reapply,
    DisplayPower {
        on: bool,
    },
    /// Seconds since the last user input (from the idle watcher).
    IdleSeconds(u64),
    /// The focused window's process name changed.
    Foreground {
        exe: String,
    },
    ActivateProfile {
        id: String,
    },
    /// Next (`forward`) or previous profile, in id order, wrapping.
    ProfileStep {
        forward: bool,
    },
    /// Drops temporary lighting changes (e.g. after `lighting/off`).
    ClearLightingOverrides,
    Sensitivity(SensitivityOp),
    ClutchDown {
        dpi: u16,
    },
    ClutchUp,
    SetDpi {
        x: u16,
        y: u16,
        persist: bool,
    },
    SetPolling {
        hz: u16,
        persist: bool,
    },
    SetZone {
        zone: String,
        effect: Option<Effect>,
        brightness: Option<u8>,
        persist: bool,
    },
}

/// Notifications for clients (API WebSocket, GUI).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Event {
    #[serde(rename = "device.connected")]
    DeviceConnected { name: String },
    #[serde(rename = "device.disconnected")]
    DeviceDisconnected,
    #[serde(rename = "profile.activated")]
    ProfileActivated { id: String, automatic: bool },
    #[serde(rename = "stage.changed")]
    StageChanged {
        profile: String,
        index: usize,
        dpi: (u16, u16),
    },
    #[serde(rename = "dpi.changed")]
    DpiChanged { x: u16, y: u16 },
    #[serde(rename = "lighting.changed")]
    LightingChanged,
    #[serde(rename = "lighting.autoOff")]
    LightingAutoOff { off: bool },
    #[serde(rename = "inputGuard.engaged")]
    InputGuard { engaged: bool, exe: Option<String> },
    #[serde(rename = "profile.created")]
    ProfileCreated { id: String },
    #[serde(rename = "profile.updated")]
    ProfileUpdated { id: String },
    #[serde(rename = "profile.deleted")]
    ProfileDeleted { id: String },
    #[serde(rename = "macro.changed")]
    MacroChanged { id: String },
    #[serde(rename = "settings.changed")]
    SettingsChanged,
    /// Port or LAN changed: the API server must restart.
    #[serde(rename = "settings.apiChanged")]
    ApiSettingsChanged,
    #[serde(rename = "config.reloaded")]
    ConfigReloaded,
    #[serde(rename = "error")]
    Error { message: String },
}

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("unknown profile {0:?}")]
    UnknownProfile(String),
    #[error("unknown lighting zone {0:?}")]
    UnknownZone(String),
    #[error("invalid request: {0}")]
    Invalid(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("could not save: {0}")]
    Io(#[from] std::io::Error),
}

/// Live engine status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub connected: bool,
    pub device: Option<String>,
    pub active_profile: String,
    pub manual_profile: String,
    pub dpi: (u16, u16),
    /// Active DPI stage (0-based) of the active profile.
    pub stage: usize,
    pub polling_rate: u16,
    pub foreground: Option<String>,
    pub input_guard: bool,
    pub lights_auto_off: bool,
}

/// The hardware state the engine wants the mouse to be in.
#[derive(Debug, Clone, PartialEq, Eq)]
struct HwState {
    dpi: (u16, u16),
    poll: u16,
    zones: BTreeMap<String, (EffectKind, u8)>,
}

fn effect_kind(e: Effect) -> EffectKind {
    match e {
        Effect::Static => EffectKind::Static,
        Effect::Breathing => EffectKind::Breathing,
        Effect::Off => EffectKind::Off,
    }
}

pub struct Engine {
    settings: Settings,
    profiles: BTreeMap<String, Profile>,
    macros: BTreeMap<String, Macro>,
    persist: Box<dyn Persist>,
    anticheat: AntiCheatSet,
    manual_profile: String,
    active_profile: String,
    foreground: Option<String>,
    input_guard: bool,
    dpi_override: Option<(u16, u16)>,
    poll_override: Option<u16>,
    zone_override: BTreeMap<String, ZoneLighting>,
    clutch: Option<(u16, u16)>,
    display_off: bool,
    idle_off: bool,
    device: Option<Device<Box<dyn Transport>>>,
    applied: Option<HwState>,
    timing: Timing,
    events: Vec<Event>,
}

impl Engine {
    pub fn new(snap: Snapshot, mut persist: Box<dyn Persist>, anticheat: AntiCheatSet) -> Self {
        let mut profiles: BTreeMap<String, Profile> = snap
            .profiles
            .into_iter()
            .map(|p| (p.id.clone(), p))
            .collect();
        if profiles.is_empty() {
            let p = Profile::new("default", "Default");
            if let Err(e) = persist.save_profile(&p) {
                tracing::error!("saving default profile: {e}");
            }
            profiles.insert(p.id.clone(), p);
        }
        let settings = snap.settings;
        let active = [&settings.active_profile, &settings.fallback_profile]
            .into_iter()
            .flatten()
            .find(|id| profiles.contains_key(*id))
            .cloned()
            .unwrap_or_else(|| {
                profiles
                    .keys()
                    .next()
                    .expect("at least one profile")
                    .clone()
            });
        Self {
            settings,
            profiles,
            macros: snap.macros.into_iter().map(|m| (m.id.clone(), m)).collect(),
            persist,
            anticheat,
            manual_profile: active.clone(),
            active_profile: active,
            foreground: None,
            input_guard: false,
            dpi_override: None,
            poll_override: None,
            zone_override: BTreeMap::new(),
            clutch: None,
            display_off: false,
            idle_off: false,
            device: None,
            applied: None,
            timing: Timing::hardware(),
            events: Vec::new(),
        }
    }

    /// Overrides HID timing (tests use `Timing::instant()`).
    pub fn set_timing(&mut self, timing: Timing) {
        self.timing = timing;
    }

    pub fn drain_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }
    pub fn profiles(&self) -> impl Iterator<Item = &Profile> {
        self.profiles.values()
    }
    pub fn profile(&self, id: &str) -> Option<&Profile> {
        self.profiles.get(id)
    }
    pub fn macros(&self) -> impl Iterator<Item = &Macro> {
        self.macros.values()
    }
    pub fn active(&self) -> &Profile {
        &self.profiles[&self.active_profile]
    }
    pub fn device_def(&self) -> Option<&DeviceDef> {
        self.device.as_ref().map(|d| d.def())
    }

    /// The definition requests are validated against: the connected device, else the
    /// profile's device, else the first tested built-in.
    pub fn validation_def(&self) -> DeviceDef {
        if let Some(d) = self.device_def() {
            return d.clone();
        }
        let defs = builtin_devices();
        let wanted = self.active().device.clone();
        defs.iter()
            .find(|d| Some(&d.id) == wanted.as_ref())
            .or_else(|| defs.iter().find(|d| d.status == DefStatus::Tested))
            .cloned()
            .unwrap_or_else(|| defs[0].clone())
    }

    pub fn status(&self) -> Status {
        let def = self.validation_def();
        let want = self.desired(&def);
        Status {
            connected: self.device.is_some(),
            device: self.device_def().map(|d| d.name.clone()),
            active_profile: self.active_profile.clone(),
            manual_profile: self.manual_profile.clone(),
            dpi: want.dpi,
            stage: self.active().performance.active_stage,
            polling_rate: want.poll,
            foreground: self.foreground.clone(),
            input_guard: self.input_guard,
            lights_auto_off: self.lights_auto_off(),
        }
    }

    fn lights_auto_off(&self) -> bool {
        let l = &self.active().lighting;
        (self.display_off && l.off_when_display_off) || self.idle_off
    }

    fn desired(&self, def: &DeviceDef) -> HwState {
        let p = self.active();
        let dpi = self
            .clutch
            .or(self.dpi_override)
            .or_else(|| p.performance.active_dpi())
            .unwrap_or((800, 800));
        let poll = self.poll_override.unwrap_or(p.performance.polling_rate);
        let off = self.lights_auto_off();
        let zones = def
            .lighting
            .zones
            .iter()
            .map(|z| {
                let zl = self
                    .zone_override
                    .get(&z.id)
                    .copied()
                    .unwrap_or_else(|| p.lighting.zone(&z.id));
                let effect = if off {
                    EffectKind::Off
                } else {
                    effect_kind(zl.effect)
                };
                (z.id.clone(), (effect, zl.brightness))
            })
            .collect();
        HwState { dpi, poll, zones }
    }

    /// Sends whatever differs between the applied and desired state.
    fn sync(&mut self) {
        let Some(def) = self.device_def().cloned() else {
            return;
        };
        let want = self.desired(&def);
        let have = self.applied.take();
        let dev = self.device.as_mut().expect("device present");
        let result = (|| -> Result<(), DeviceError> {
            if have.as_ref().map(|h| h.dpi) != Some(want.dpi) {
                dev.set_dpi(want.dpi.0, want.dpi.1)?;
            }
            if have.as_ref().map(|h| h.poll) != Some(want.poll) {
                dev.set_poll_rate(want.poll)?;
            }
            for (zone, &(effect, brightness)) in &want.zones {
                let old = have.as_ref().and_then(|h| h.zones.get(zone)).copied();
                if old.map(|o| o.0) != Some(effect) {
                    dev.set_effect(zone, effect)?;
                }
                let came_back_on =
                    matches!(old, Some((EffectKind::Off, _))) && effect != EffectKind::Off;
                if effect != EffectKind::Off
                    && (old.map(|o| o.1) != Some(brightness) || came_back_on)
                {
                    dev.set_brightness(zone, brightness)?;
                }
            }
            Ok(())
        })();
        match result {
            Ok(()) => self.applied = Some(want),
            Err(DeviceError::Proto(ProtoError::Disconnected | ProtoError::Io(_))) => {
                self.device = None;
                self.applied = None;
                self.events.push(Event::DeviceDisconnected);
            }
            Err(e) => {
                // State on the device is now unknown: next sync re-sends everything.
                self.applied = None;
                self.events.push(Event::Error {
                    message: format!("device: {e}"),
                });
            }
        }
    }

    fn save_active(&mut self) -> Result<(), EngineError> {
        let p = self.profiles[&self.active_profile].clone();
        self.persist.save_profile(&p)?;
        Ok(())
    }

    fn clear_overrides(&mut self) {
        self.dpi_override = None;
        self.poll_override = None;
        self.zone_override.clear();
        self.clutch = None;
    }

    fn switch_to(&mut self, id: &str, automatic: bool) {
        if self.active_profile != id {
            self.active_profile = id.to_string();
            self.events.push(Event::ProfileActivated {
                id: id.to_string(),
                automatic,
            });
        }
        self.clear_overrides();
    }

    fn check_dpi(&self, x: u16, y: u16) -> Result<(), EngineError> {
        let d = self.validation_def().dpi;
        for v in [x, y] {
            if v < d.min || v > d.max {
                return Err(EngineError::Invalid(format!(
                    "DPI {v} outside {}..={}",
                    d.min, d.max
                )));
            }
        }
        Ok(())
    }

    pub fn handle(&mut self, input: Input) -> Result<(), EngineError> {
        match input {
            Input::DeviceConnected { def, transport } => {
                let name = def.name.clone();
                self.device = Some(Device::new(*def, transport, self.timing));
                self.applied = None;
                self.events.push(Event::DeviceConnected { name });
            }
            Input::DeviceDisconnected => {
                if self.device.take().is_some() {
                    self.events.push(Event::DeviceDisconnected);
                }
                self.applied = None;
            }
            Input::Resumed | Input::Reapply => self.applied = None,
            Input::DisplayPower { on } => {
                let before = self.lights_auto_off();
                self.display_off = !on;
                self.note_auto_off(before);
            }
            Input::IdleSeconds(secs) => {
                let before = self.lights_auto_off();
                self.idle_off = self
                    .active()
                    .lighting
                    .off_when_idle_minutes
                    .is_some_and(|m| secs >= u64::from(m) * 60);
                self.note_auto_off(before);
            }
            Input::Foreground { exe } => self.on_foreground(exe),
            Input::ActivateProfile { id } => {
                if !self.profiles.contains_key(&id) {
                    return Err(EngineError::UnknownProfile(id));
                }
                self.manual_profile = id.clone();
                self.switch_to(&id, false);
                self.settings.active_profile = Some(id);
                self.persist.save_settings(&self.settings)?;
            }
            Input::ProfileStep { forward } => {
                let ids: Vec<String> = self.profiles.keys().cloned().collect();
                let i = ids
                    .iter()
                    .position(|id| *id == self.manual_profile)
                    .unwrap_or(0);
                let n = ids.len();
                let next = ids[if forward {
                    (i + 1) % n
                } else {
                    (i + n - 1) % n
                }]
                .clone();
                return self.handle(Input::ActivateProfile { id: next });
            }
            Input::ClearLightingOverrides => {
                self.zone_override.clear();
                self.events.push(Event::LightingChanged);
            }
            Input::Sensitivity(op) => {
                if let SensitivityOp::Clutch { dpi } = op {
                    return self.handle(Input::ClutchDown { dpi });
                }
                let perf = &self.active().performance;
                let current = perf.active_stage;
                let Some(index) = perf.stage_after(&op) else {
                    return Err(EngineError::Invalid("no such stage".into()));
                };
                self.dpi_override = None;
                if index != current {
                    let id = self.active_profile.clone();
                    let p = self.profiles.get_mut(&id).expect("active exists");
                    p.performance.active_stage = index;
                    let dpi = p.performance.active_dpi().unwrap_or((800, 800));
                    self.save_active()?;
                    self.events.push(Event::StageChanged {
                        profile: id,
                        index,
                        dpi,
                    });
                }
            }
            Input::ClutchDown { dpi } => {
                self.check_dpi(dpi, dpi)?;
                self.clutch = Some((dpi, dpi));
            }
            Input::ClutchUp => self.clutch = None,
            Input::SetDpi { x, y, persist } => {
                self.check_dpi(x, y)?;
                if persist {
                    self.dpi_override = None;
                    let p = self
                        .profiles
                        .get_mut(&self.active_profile)
                        .expect("active exists");
                    let i = p.performance.active_stage;
                    if let Some(s) = p.performance.stages.get_mut(i) {
                        s.x = x;
                        s.y = (y != x).then_some(y);
                    }
                    self.save_active()?;
                } else {
                    self.dpi_override = Some((x, y));
                }
                self.events.push(Event::DpiChanged { x, y });
            }
            Input::SetPolling { hz, persist } => {
                if !self.validation_def().polling_rates.contains(&hz) {
                    return Err(EngineError::Invalid(format!(
                        "polling rate {hz} Hz not supported"
                    )));
                }
                if persist {
                    self.poll_override = None;
                    self.profiles
                        .get_mut(&self.active_profile)
                        .expect("active")
                        .performance
                        .polling_rate = hz;
                    self.save_active()?;
                } else {
                    self.poll_override = Some(hz);
                }
            }
            Input::SetZone {
                zone,
                effect,
                brightness,
                persist,
            } => {
                if !self
                    .validation_def()
                    .lighting
                    .zones
                    .iter()
                    .any(|z| z.id == zone)
                {
                    return Err(EngineError::UnknownZone(zone));
                }
                if brightness.is_some_and(|b| b > 100) {
                    return Err(EngineError::Invalid("brightness over 100".into()));
                }
                let current = self
                    .zone_override
                    .get(&zone)
                    .copied()
                    .unwrap_or_else(|| self.active().lighting.zone(&zone));
                let next = ZoneLighting {
                    effect: effect.unwrap_or(current.effect),
                    brightness: brightness.unwrap_or(current.brightness),
                };
                if persist {
                    self.zone_override.remove(&zone);
                    let p = self.profiles.get_mut(&self.active_profile).expect("active");
                    p.lighting.zones.insert(zone, next);
                    self.save_active()?;
                } else {
                    self.zone_override.insert(zone, next);
                }
                self.events.push(Event::LightingChanged);
            }
        }
        self.sync();
        Ok(())
    }

    /// The live lighting of a zone (temporary changes included, auto-off excluded).
    pub fn zone_state(&self, zone: &str) -> ZoneLighting {
        self.zone_override
            .get(zone)
            .copied()
            .unwrap_or_else(|| self.active().lighting.zone(zone))
    }

    fn validate(&self, p: &Profile) -> Result<(), EngineError> {
        validate_profile(p, &self.validation_def()).map_err(|e| EngineError::Invalid(e.to_string()))
    }

    /// Adds a new profile.
    pub fn create_profile(&mut self, p: Profile) -> Result<(), EngineError> {
        if self.profiles.contains_key(&p.id) {
            return Err(EngineError::Conflict(format!(
                "profile {:?} already exists",
                p.id
            )));
        }
        self.validate(&p)?;
        self.persist.save_profile(&p)?;
        self.events.push(Event::ProfileCreated { id: p.id.clone() });
        self.profiles.insert(p.id.clone(), p);
        Ok(())
    }

    /// Replaces an existing profile; applies it at once if it is active.
    pub fn update_profile(&mut self, p: Profile) -> Result<(), EngineError> {
        if !self.profiles.contains_key(&p.id) {
            return Err(EngineError::UnknownProfile(p.id));
        }
        self.validate(&p)?;
        self.persist.save_profile(&p)?;
        let id = p.id.clone();
        self.profiles.insert(id.clone(), p);
        if id == self.active_profile {
            self.clear_overrides();
            self.sync();
        }
        self.events.push(Event::ProfileUpdated { id });
        Ok(())
    }

    pub fn delete_profile(&mut self, id: &str) -> Result<(), EngineError> {
        if !self.profiles.contains_key(id) {
            return Err(EngineError::UnknownProfile(id.into()));
        }
        if self.profiles.len() == 1 {
            return Err(EngineError::Conflict(
                "cannot delete the last profile".into(),
            ));
        }
        self.persist.delete_profile(id)?;
        self.profiles.remove(id);
        if self.manual_profile == id || self.active_profile == id {
            let next = self
                .settings
                .fallback_profile
                .clone()
                .filter(|f| self.profiles.contains_key(f))
                .unwrap_or_else(|| self.profiles.keys().next().expect("one left").clone());
            if self.manual_profile == id {
                self.manual_profile = next.clone();
                self.settings.active_profile = Some(next.clone());
                self.persist.save_settings(&self.settings)?;
            }
            if self.active_profile == id {
                self.switch_to(&next, false);
                self.sync();
            }
        }
        self.events.push(Event::ProfileDeleted { id: id.into() });
        Ok(())
    }

    pub fn duplicate_profile(
        &mut self,
        id: &str,
        new_id: &str,
        new_name: &str,
    ) -> Result<Profile, EngineError> {
        let mut p = self
            .profiles
            .get(id)
            .cloned()
            .ok_or_else(|| EngineError::UnknownProfile(id.into()))?;
        if !is_valid_id(new_id) {
            return Err(EngineError::Invalid(format!("invalid id {new_id:?}")));
        }
        p.id = new_id.into();
        p.name = new_name.into();
        self.create_profile(p.clone())?;
        Ok(p)
    }

    pub fn set_binding(
        &mut self,
        id: &str,
        layer: Layer,
        button: Button,
        action: Action,
    ) -> Result<(), EngineError> {
        let mut p = self
            .profiles
            .get(id)
            .cloned()
            .ok_or_else(|| EngineError::UnknownProfile(id.into()))?;
        p.bindings.set(layer, button, action);
        self.update_profile(p)
    }

    pub fn remove_binding(
        &mut self,
        id: &str,
        layer: Layer,
        button: Button,
    ) -> Result<(), EngineError> {
        let mut p = self
            .profiles
            .get(id)
            .cloned()
            .ok_or_else(|| EngineError::UnknownProfile(id.into()))?;
        p.bindings.remove(layer, button);
        self.update_profile(p)
    }

    pub fn macro_(&self, id: &str) -> Option<&Macro> {
        self.macros.get(id)
    }

    /// Creates or replaces a macro.
    pub fn save_macro(&mut self, m: Macro) -> Result<(), EngineError> {
        m.validate()
            .map_err(|e| EngineError::Invalid(e.to_string()))?;
        self.persist.save_macro(&m)?;
        self.events.push(Event::MacroChanged { id: m.id.clone() });
        self.macros.insert(m.id.clone(), m);
        Ok(())
    }

    pub fn delete_macro(&mut self, id: &str) -> Result<(), EngineError> {
        if self.macros.remove(id).is_none() {
            return Err(EngineError::NotFound(format!("macro {id:?}")));
        }
        self.persist.delete_macro(id)?;
        self.events.push(Event::MacroChanged { id: id.into() });
        Ok(())
    }

    /// Replaces the settings (validated). Switches profile if `activeProfile` changed.
    pub fn update_settings(&mut self, new: Settings) -> Result<(), EngineError> {
        new.validate()
            .map_err(|e| EngineError::Invalid(e.to_string()))?;
        if let Some(id) = &new.active_profile {
            if !self.profiles.contains_key(id) {
                return Err(EngineError::UnknownProfile(id.clone()));
            }
        }
        let api_changed = new.api != self.settings.api;
        let switch = new
            .active_profile
            .clone()
            .filter(|id| *id != self.manual_profile);
        self.settings = new;
        self.persist.save_settings(&self.settings)?;
        if let Some(id) = switch {
            self.manual_profile = id.clone();
            self.switch_to(&id, false);
        }
        if let Some(exe) = self.foreground.clone() {
            self.on_foreground(exe); // app links may have changed
        }
        self.sync();
        self.events.push(Event::SettingsChanged);
        if api_changed {
            self.events.push(Event::ApiSettingsChanged);
        }
        Ok(())
    }

    /// What the input router needs: active bindings, guard state and all macros.
    pub fn remap_view(&self) -> crate::input::RemapView {
        crate::input::RemapView {
            bindings: self.active().bindings.clone(),
            guard: self.input_guard,
            macros: std::sync::Arc::new(self.macros.clone()),
        }
    }

    /// Replaces the anti-cheat guard set and re-checks the foreground app.
    pub fn set_anticheat(&mut self, set: AntiCheatSet) {
        self.anticheat = set;
        if let Some(exe) = self.foreground.clone() {
            self.on_foreground(exe);
        }
        self.sync();
    }

    /// Reloads only if the files differ from what the engine holds (so the engine's own
    /// saves don't wipe temporary changes). Returns whether it reloaded.
    pub fn reload_if_changed(&mut self, snap: Snapshot) -> bool {
        let profiles: BTreeMap<String, Profile> = snap
            .profiles
            .iter()
            .map(|p| (p.id.clone(), p.clone()))
            .collect();
        let macros: BTreeMap<String, Macro> = snap
            .macros
            .iter()
            .map(|m| (m.id.clone(), m.clone()))
            .collect();
        if snap.settings == self.settings && profiles == self.profiles && macros == self.macros {
            return false;
        }
        self.reload(snap);
        true
    }

    /// Replaces all state with a fresh load from disk (hand edits), keeping the device.
    pub fn reload(&mut self, snap: Snapshot) {
        let device = self.device.take();
        let timing = self.timing;
        let foreground = self.foreground.clone();
        let display_off = self.display_off;
        let persist = std::mem::replace(
            &mut self.persist,
            Box::new(crate::persist::MemPersist::default()),
        );
        let anticheat = std::mem::take(&mut self.anticheat);
        let old_api = self.settings.api.clone();
        *self = Engine::new(snap, persist, anticheat);
        if self.settings.api != old_api {
            self.events.push(Event::ApiSettingsChanged);
        }
        self.device = device;
        self.timing = timing;
        self.display_off = display_off;
        if let Some(exe) = foreground {
            self.on_foreground(exe);
        }
        self.sync();
        self.events.push(Event::ConfigReloaded);
    }

    fn note_auto_off(&mut self, before: bool) {
        let now = self.lights_auto_off();
        if now != before {
            self.events.push(Event::LightingAutoOff { off: now });
        }
    }

    fn on_foreground(&mut self, exe: String) {
        let link = self.settings.link_for_exe(&exe).cloned();
        let target = link
            .as_ref()
            .map(|l| l.profile.clone())
            .filter(|id| self.profiles.contains_key(id))
            .unwrap_or_else(|| self.manual_profile.clone());
        if target != self.active_profile {
            self.switch_to(&target, true);
        }
        let guard = self.anticheat.matches(&exe) || link.is_some_and(|l| l.disable_remap);
        if guard != self.input_guard {
            self.input_guard = guard;
            self.events.push(Event::InputGuard {
                engaged: guard,
                exe: guard.then(|| exe.clone()),
            });
        }
        self.foreground = Some(exe);
    }
}
