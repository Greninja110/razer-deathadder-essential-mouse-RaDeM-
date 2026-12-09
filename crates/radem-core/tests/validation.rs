//! Seam S3: validating profiles against a device, resolving bindings, stepping DPI stages.
use radem_core::action::{Action, KeyMode, MouseAction, SensitivityOp};
use radem_core::keys::is_valid_key;
use radem_core::profile::{Button, Effect, Layer, Profile, Stage, ZoneLighting};
use radem_core::validate::validate_profile;
use radem_proto::device_def::{builtin_devices, DeviceDef};

fn essential() -> DeviceDef {
    builtin_devices()
        .into_iter()
        .find(|d| d.pid == 0x0098)
        .unwrap()
}

fn errors(p: &Profile) -> String {
    match validate_profile(p, &essential()) {
        Ok(()) => String::new(),
        Err(e) => e.to_string(),
    }
}

#[test]
fn default_profile_is_valid() {
    assert_eq!(errors(&Profile::new("p", "P")), "");
}

#[test]
fn rejects_dpi_and_polling_the_device_cannot_do() {
    let mut p = Profile::new("p", "P");
    p.performance.stages[4] = Stage::new(12000);
    p.performance.polling_rate = 2000;
    let e = errors(&p);
    assert!(e.contains("stage 5"), "{e}");
    assert!(e.contains("polling"), "{e}");
}

#[test]
fn requires_one_to_five_stages_and_a_valid_active_stage() {
    let mut p = Profile::new("p", "P");
    p.performance.stages.clear();
    assert!(errors(&p).contains("stages"));
    let mut p = Profile::new("p", "P");
    p.performance.stages = (1..=6).map(|i| Stage::new(i * 400)).collect();
    assert!(errors(&p).contains("stages"));
    let mut p = Profile::new("p", "P");
    p.performance.active_stage = 5;
    assert!(errors(&p).contains("active"));
}

#[test]
fn rejects_unknown_zones_and_brightness_over_100() {
    let mut p = Profile::new("p", "P");
    p.lighting
        .zones
        .insert("scroll".into(), ZoneLighting::default());
    p.lighting.zones.insert(
        "logo".into(),
        ZoneLighting {
            effect: Effect::Static,
            brightness: 150,
        },
    );
    let e = errors(&p);
    assert!(e.contains("scroll"), "{e}");
    assert!(e.contains("150"), "{e}");
}

#[test]
fn left_click_cannot_be_remapped_in_the_standard_layer() {
    let mut p = Profile::new("p", "P");
    p.bindings
        .set(Layer::Standard, Button::Left, Action::Disable);
    assert!(errors(&p).contains("left"));
    let mut p = Profile::new("p", "P");
    p.bindings
        .set(Layer::Hypershift, Button::Left, Action::Disable);
    assert_eq!(errors(&p), "", "allowed in Hypershift");
}

#[test]
fn rejects_unknown_key_names_and_bad_stage_targets() {
    let mut p = Profile::new("p", "P");
    p.bindings.set(
        Layer::Standard,
        Button::Back,
        Action::Keys {
            keys: vec!["Ctrl".into(), "Banana".into()],
            mode: KeyMode::Tap,
        },
    );
    p.bindings.set(
        Layer::Standard,
        Button::Forward,
        Action::Sensitivity(SensitivityOp::SetStage { index: 9 }),
    );
    let e = errors(&p);
    assert!(e.contains("Banana"), "{e}");
    assert!(e.contains("stage"), "{e}");
}

#[test]
fn rejects_bad_profile_ids() {
    assert!(errors(&Profile::new("has space", "P")).contains("id"));
    assert!(errors(&Profile::new("../evil", "P")).contains("id"));
    assert_eq!(errors(&Profile::new("gaming-2", "P")), "");
}

#[test]
fn key_names() {
    for k in [
        "Ctrl",
        "Shift",
        "Alt",
        "Win",
        "A",
        "Z",
        "0",
        "F1",
        "F24",
        "Num5",
        "Enter",
        "Left",
        "PageDown",
        "Semicolon",
    ] {
        assert!(is_valid_key(k), "{k}");
    }
    for k in ["Banana", "F25", "", "ctrl+v"] {
        assert!(!is_valid_key(k), "{k}");
    }
}

#[test]
fn hypershift_falls_back_to_standard_then_default() {
    let mut p = Profile::new("p", "P");
    let paste = Action::Keys {
        keys: vec!["Ctrl".into(), "V".into()],
        mode: KeyMode::Tap,
    };
    p.bindings.set(Layer::Standard, Button::Back, paste.clone());
    p.bindings.set(
        Layer::Hypershift,
        Button::Forward,
        Action::Mouse {
            button: MouseAction::DoubleClick,
        },
    );
    assert_eq!(p.resolve(Layer::Hypershift, Button::Back), paste);
    assert_eq!(
        p.resolve(Layer::Hypershift, Button::Forward),
        Action::Mouse {
            button: MouseAction::DoubleClick
        }
    );
    assert_eq!(p.resolve(Layer::Standard, Button::Forward), Action::Default);
    assert_eq!(
        p.resolve(Layer::Hypershift, Button::Middle),
        Action::Default
    );
}

#[test]
fn stage_stepping() {
    let p = Profile::new("p", "P"); // 5 stages, active = 1
    let perf = &p.performance;
    assert_eq!(perf.stage_after(&SensitivityOp::StageUp), Some(2));
    assert_eq!(perf.stage_after(&SensitivityOp::StageDown), Some(0));
    assert_eq!(
        perf.stage_after(&SensitivityOp::SetStage { index: 4 }),
        Some(4)
    );
    assert_eq!(
        perf.stage_after(&SensitivityOp::SetStage { index: 7 }),
        None
    );
    let mut top = perf.clone();
    top.active_stage = 4;
    assert_eq!(
        top.stage_after(&SensitivityOp::StageUp),
        Some(4),
        "stage up stops at the last stage"
    );
    assert_eq!(
        top.stage_after(&SensitivityOp::Cycle),
        Some(0),
        "cycle wraps"
    );
    let mut bottom = perf.clone();
    bottom.active_stage = 0;
    assert_eq!(bottom.stage_after(&SensitivityOp::StageDown), Some(0));
    assert_eq!(
        perf.stage_after(&SensitivityOp::Clutch { dpi: 400 }),
        None,
        "clutch is not a stage change"
    );
}
