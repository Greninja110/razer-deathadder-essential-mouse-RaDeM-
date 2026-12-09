//! Validation of user files against what a device supports.
use crate::action::{Action, SensitivityOp};
use crate::error::CoreError;
use crate::keys::is_valid_key;
use crate::profile::{Button, Layer, Profile};
use radem_proto::device_def::DeviceDef;

pub const MAX_STAGES: usize = 5;

/// True for ids that are safe as file names: 1–64 of `a-z 0-9 - _`.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// Checks one action in the context of a profile. Pushes messages into `errs`.
pub fn check_action(
    action: &Action,
    profile: &Profile,
    def: &DeviceDef,
    at: &str,
    errs: &mut Vec<String>,
) {
    match action {
        Action::Keys { keys, .. } => {
            if keys.is_empty() {
                errs.push(format!("{at}: no keys given"));
            }
            for k in keys.iter().filter(|k| !is_valid_key(k)) {
                errs.push(format!("{at}: unknown key {k:?}"));
            }
        }
        Action::Sensitivity(SensitivityOp::SetStage { index })
            if *index >= profile.performance.stages.len() =>
        {
            errs.push(format!("{at}: stage {} does not exist", index + 1));
        }
        Action::Sensitivity(SensitivityOp::Clutch { dpi })
            if *dpi < def.dpi.min || *dpi > def.dpi.max =>
        {
            errs.push(format!(
                "{at}: clutch DPI {dpi} outside {}..={}",
                def.dpi.min, def.dpi.max
            ));
        }
        Action::Launch { target, .. } if target.trim().is_empty() => {
            errs.push(format!("{at}: empty launch target"))
        }
        Action::Text { text } if text.is_empty() => errs.push(format!("{at}: empty text")),
        Action::Macro { id } if !is_valid_id(id) => {
            errs.push(format!("{at}: invalid macro id {id:?}"))
        }
        Action::Profile(crate::action::ProfileOp::Switch { id }) if !is_valid_id(id) => {
            errs.push(format!("{at}: invalid profile id {id:?}"))
        }
        _ => {}
    }
}

/// Validates a profile against a device definition.
pub fn validate_profile(p: &Profile, def: &DeviceDef) -> Result<(), CoreError> {
    let mut errs = Vec::new();
    if !is_valid_id(&p.id) {
        errs.push(format!(
            "id {:?} must be 1-64 chars of a-z, 0-9, '-', '_'",
            p.id
        ));
    }
    if p.name.trim().is_empty() {
        errs.push("name is empty".into());
    }

    let perf = &p.performance;
    if perf.stages.is_empty() || perf.stages.len() > MAX_STAGES {
        errs.push(format!(
            "stages: need 1 to {MAX_STAGES}, found {}",
            perf.stages.len()
        ));
    }
    if !perf.stages.is_empty() && perf.active_stage >= perf.stages.len() {
        errs.push(format!(
            "active stage {} does not exist",
            perf.active_stage + 1
        ));
    }
    for (i, s) in perf.stages.iter().enumerate() {
        let (x, y) = s.dpi();
        for v in [x, y] {
            if v < def.dpi.min || v > def.dpi.max {
                errs.push(format!(
                    "stage {}: DPI {v} outside {}..={}",
                    i + 1,
                    def.dpi.min,
                    def.dpi.max
                ));
            }
        }
    }
    if !def.polling_rates.contains(&perf.polling_rate) {
        errs.push(format!(
            "polling rate {} Hz not supported (supported: {:?})",
            perf.polling_rate, def.polling_rates
        ));
    }

    for (zone, z) in &p.lighting.zones {
        if !def.lighting.zones.iter().any(|d| &d.id == zone) {
            errs.push(format!(
                "lighting zone {zone:?} does not exist on this device"
            ));
        }
        if z.brightness > 100 {
            errs.push(format!(
                "lighting zone {zone:?}: brightness {} over 100",
                z.brightness
            ));
        }
    }
    if let Some(m) = p.lighting.off_when_idle_minutes {
        if !(1..=60).contains(&m) {
            errs.push(format!("idle minutes {m} outside 1..=60"));
        }
    }

    for layer in [Layer::Standard, Layer::Hypershift] {
        for b in Button::ALL {
            let Some(a) = p.bindings.get(layer, b) else {
                continue;
            };
            let at = format!("{layer:?} {}", b.name()).to_lowercase();
            if !def.buttons.iter().any(|d| d == b.name()) {
                errs.push(format!("{at}: button not on this device"));
            }
            if layer == Layer::Standard && b == Button::Left && *a != Action::Default {
                errs.push("standard left click cannot be remapped (use Hypershift)".into());
            }
            check_action(a, p, def, &at, &mut errs);
        }
    }

    if errs.is_empty() {
        Ok(())
    } else {
        Err(CoreError::Invalid(errs))
    }
}
