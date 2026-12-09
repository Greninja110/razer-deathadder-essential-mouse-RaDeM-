#![allow(clippy::field_reassign_with_default)]
//! Seam S4: editing profiles, bindings, macros and settings through the engine.
use radem_core::action::{Action, MouseAction};
use radem_core::anticheat::AntiCheatSet;
use radem_core::macros::Macro;
use radem_core::profile::{Button, Layer, Profile, Stage};
use radem_core::settings::Settings;
use radem_engine::{Engine, EngineError, Event, Input, MemPersist, Snapshot};
use radem_proto::device_def::builtin_devices;
use radem_proto::mock::MockMouse;

fn setup() -> (Engine, MemPersist, MockMouse) {
    let mut s = Settings::default();
    s.active_profile = Some("work".into());
    let mut work = Profile::new("work", "Work");
    work.performance.stages = vec![Stage::new(1600)];
    work.performance.active_stage = 0;
    let persist = MemPersist::default();
    let snap = Snapshot {
        settings: s,
        profiles: vec![work, Profile::new("game", "Game")],
        macros: vec![],
    };
    let mut e = Engine::new(snap, Box::new(persist.clone()), AntiCheatSet::default());
    let def = builtin_devices()
        .into_iter()
        .find(|d| d.pid == 0x0098)
        .unwrap();
    let mouse = MockMouse::new(&def);
    e.handle(Input::DeviceConnected {
        def: Box::new(def),
        transport: Box::new(mouse.clone()),
    })
    .unwrap();
    e.drain_events();
    (e, persist, mouse)
}

#[test]
fn create_profile_validates_and_rejects_duplicates() {
    let (mut e, persist, _) = setup();
    e.create_profile(Profile::new("movie", "Movie")).unwrap();
    assert!(persist.profile("movie").is_some());
    assert!(matches!(
        e.create_profile(Profile::new("movie", "Again")),
        Err(EngineError::Conflict(_))
    ));
    let mut bad = Profile::new("bad", "Bad");
    bad.performance.polling_rate = 7;
    assert!(matches!(
        e.create_profile(bad),
        Err(EngineError::Invalid(_))
    ));
}

#[test]
fn updating_the_active_profile_applies_it_immediately() {
    let (mut e, persist, mouse) = setup();
    let mut p = e.profile("work").unwrap().clone();
    p.performance.stages = vec![Stage::new(2400)];
    e.update_profile(p).unwrap();
    assert_eq!(mouse.state().dpi, (2400, 2400));
    assert_eq!(
        persist.profile("work").unwrap().performance.stages[0].x,
        2400
    );
    assert!(e
        .drain_events()
        .contains(&Event::ProfileUpdated { id: "work".into() }));
    assert!(matches!(
        e.update_profile(Profile::new("ghost", "G")),
        Err(EngineError::UnknownProfile(_))
    ));
}

#[test]
fn deleting_the_active_profile_switches_away_and_the_last_one_is_protected() {
    let (mut e, persist, _) = setup();
    e.delete_profile("work").unwrap();
    assert!(persist.profile("work").is_none());
    assert_eq!(e.status().active_profile, "game");
    assert!(
        matches!(e.delete_profile("game"), Err(EngineError::Conflict(_))),
        "last profile stays"
    );
}

#[test]
fn duplicate_copies_everything_under_a_new_id() {
    let (mut e, _, _) = setup();
    let copy = e.duplicate_profile("work", "work-2", "Work 2").unwrap();
    assert_eq!(copy.performance, e.profile("work").unwrap().performance);
    assert_eq!(copy.name, "Work 2");
    assert!(e.duplicate_profile("work", "work-2", "x").is_err());
}

#[test]
fn bindings_are_validated_and_saved() {
    let (mut e, persist, _) = setup();
    e.set_binding(
        "work",
        Layer::Standard,
        Button::Back,
        Action::Mouse {
            button: MouseAction::DoubleClick,
        },
    )
    .unwrap();
    assert_eq!(
        persist
            .profile("work")
            .unwrap()
            .bindings
            .get(Layer::Standard, Button::Back),
        Some(&Action::Mouse {
            button: MouseAction::DoubleClick
        })
    );
    assert!(e
        .set_binding("work", Layer::Standard, Button::Left, Action::Disable)
        .is_err());
    e.remove_binding("work", Layer::Standard, Button::Back)
        .unwrap();
    assert!(persist.profile("work").unwrap().bindings.is_empty());
}

#[test]
fn macros_crud() {
    let (mut e, persist, _) = setup();
    let mut m = Macro::new("hi", "Hi");
    m.steps.push(radem_core::macros::Step::Text("hello".into()));
    e.save_macro(m.clone()).unwrap();
    assert_eq!(persist.macro_("hi"), Some(m));
    let mut bad = Macro::new("bad", "Bad");
    bad.steps
        .push(radem_core::macros::Step::KeyTap("Banana".into()));
    assert!(e.save_macro(bad).is_err());
    e.delete_macro("hi").unwrap();
    assert!(persist.macro_("hi").is_none());
    assert!(matches!(
        e.delete_macro("hi"),
        Err(EngineError::NotFound(_))
    ));
}

#[test]
fn settings_updates_are_validated_and_port_changes_are_announced() {
    let (mut e, persist, _) = setup();
    let mut s = e.settings().clone();
    s.api.port = 50123;
    e.update_settings(s).unwrap();
    assert_eq!(persist.settings().unwrap().api.port, 50123);
    assert!(e.drain_events().contains(&Event::ApiSettingsChanged));
    let mut bad = e.settings().clone();
    bad.api.port = 10;
    assert!(e.update_settings(bad).is_err());
}

#[test]
fn reloading_from_disk_keeps_the_device_and_reapplies() {
    let (mut e, _, mouse) = setup();
    let mut work = Profile::new("work", "Work");
    work.performance.stages = vec![Stage::new(3000)];
    work.performance.active_stage = 0;
    let mut s = Settings::default();
    s.active_profile = Some("work".into());
    e.reload(Snapshot {
        settings: s,
        profiles: vec![work],
        macros: vec![],
    });
    assert!(e.status().connected);
    assert_eq!(mouse.state().dpi, (3000, 3000));
    assert!(e.drain_events().contains(&Event::ConfigReloaded));
}

#[test]
fn reload_if_changed_ignores_identical_files() {
    let (mut e, persist, mouse) = setup();
    e.handle(Input::SetDpi {
        x: 1234,
        y: 1234,
        persist: false,
    })
    .unwrap();
    e.drain_events();
    // What the engine itself just wrote is on disk unchanged: no reload, temporary DPI kept.
    let same = Snapshot {
        settings: e.settings().clone(),
        profiles: e.profiles().cloned().collect(),
        macros: e.macros().cloned().collect(),
    };
    assert!(!e.reload_if_changed(same.clone()));
    assert_eq!(mouse.state().dpi, (1234, 1234));
    assert!(e.drain_events().is_empty());

    let mut edited = same;
    edited
        .profiles
        .iter_mut()
        .find(|p| p.id == "work")
        .unwrap()
        .performance
        .stages = vec![Stage::new(2000)];
    assert!(e.reload_if_changed(edited));
    assert_eq!(mouse.state().dpi, (2000, 2000));
    assert!(e
        .drain_events()
        .iter()
        .any(|ev| matches!(ev, Event::ConfigReloaded)));
    let _ = persist;
}
