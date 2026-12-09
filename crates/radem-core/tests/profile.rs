//! Seam S3: profile files.
use radem_core::action::{Action, KeyMode, ShortcutId};
use radem_core::profile::{Button, Effect, Layer, Profile};

const PRODUCTIVE: &str = r#"{
  "version": 1, "id": "productive", "name": "Productive", "icon": "💼",
  "device": "deathadder-essential-2021",
  "performance": {
    "pollingRate": 1000,
    "stages": [ { "x": 400 }, { "x": 800 }, { "x": 1600, "y": 1200 }, { "x": 3200 }, { "x": 6400 } ],
    "activeStage": 2,
    "stagesEnabled": true
  },
  "lighting": {
    "zones": { "logo": { "effect": "breathing", "brightness": 40 } },
    "linkZones": true,
    "offWhenDisplayOff": true,
    "offWhenIdleMinutes": 5
  },
  "bindings": {
    "standard":   { "middle":  { "type": "shortcut", "id": "switchApps" },
                    "back":    { "type": "keys", "keys": ["Ctrl","V"], "mode": "tap" } },
    "hypershift": { "middle":  { "type": "shortcut", "id": "thisPC" } }
  }
}"#;

#[test]
fn loads_a_profile_file() {
    let p = Profile::from_json(PRODUCTIVE).unwrap();
    assert_eq!(p.id, "productive");
    assert_eq!(p.performance.polling_rate, 1000);
    assert_eq!(p.performance.active_stage, 2);
    assert_eq!(p.performance.stages[2].dpi(), (1600, 1200));
    assert_eq!(p.performance.stages[0].dpi(), (400, 400), "y defaults to x");
    let logo = &p.lighting.zones["logo"];
    assert_eq!((logo.effect, logo.brightness), (Effect::Breathing, 40));
    assert_eq!(p.lighting.off_when_idle_minutes, Some(5));
    assert_eq!(
        p.bindings.get(Layer::Standard, Button::Back),
        Some(&Action::Keys {
            keys: vec!["Ctrl".into(), "V".into()],
            mode: KeyMode::Tap
        })
    );
    assert_eq!(
        p.bindings.get(Layer::Hypershift, Button::Middle),
        Some(&Action::Shortcut {
            id: ShortcutId::ThisPc
        })
    );
}

#[test]
fn missing_sections_get_defaults() {
    let p = Profile::from_json(r#"{ "version": 1, "id": "bare", "name": "Bare" }"#).unwrap();
    assert_eq!(p.performance.polling_rate, 1000);
    assert_eq!(
        p.performance.stages.iter().map(|s| s.x).collect::<Vec<_>>(),
        vec![400, 800, 1600, 3200, 6400]
    );
    assert_eq!(p.performance.active_stage, 1);
    assert!(p.bindings.is_empty());
    assert!(p.lighting.zones.is_empty());
}

#[test]
fn round_trips_through_json_preserving_unknown_fields() {
    let with_extra = PRODUCTIVE.replacen(
        r#""icon": "💼","#,
        r#""icon": "💼", "futureField": {"a": 1},"#,
        1,
    );
    let p = Profile::from_json(&with_extra).unwrap();
    let again = Profile::from_json(&p.to_json()).unwrap();
    assert_eq!(p, again);
    assert!(
        p.to_json().contains("futureField"),
        "unknown keys are kept, not dropped"
    );
}

#[test]
fn rejects_files_from_a_newer_version() {
    let err = Profile::from_json(&PRODUCTIVE.replacen(r#""version": 1"#, r#""version": 99"#, 1))
        .unwrap_err();
    assert!(err.to_string().contains("newer"), "{err}");
}
