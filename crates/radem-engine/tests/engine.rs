#![allow(clippy::field_reassign_with_default)]
//! Seam S4: the engine with fakes at its edges (MockMouse, in-memory persistence).
//! Windows watchers are replaced by feeding their inputs directly.
use radem_core::action::SensitivityOp;
use radem_core::anticheat::AntiCheatSet;
use radem_core::profile::{Effect, Profile, Stage, ZoneLighting};
use radem_core::settings::{AppLink, Settings};
use radem_engine::{Engine, Event, Input, MemPersist, Snapshot};
use radem_proto::device_def::{builtin_devices, DeviceDef};
use radem_proto::mock::MockMouse;

fn def() -> DeviceDef {
    builtin_devices()
        .into_iter()
        .find(|d| d.pid == 0x0098)
        .unwrap()
}

fn profile(id: &str, dpis: &[u16], active: usize, brightness: u8) -> Profile {
    let mut p = Profile::new(id, id);
    p.performance.stages = dpis.iter().map(|&d| Stage::new(d)).collect();
    p.performance.active_stage = active;
    p.lighting.zones.insert(
        "logo".into(),
        ZoneLighting {
            effect: Effect::Static,
            brightness,
        },
    );
    p
}

struct Rig {
    engine: Engine,
    persist: MemPersist,
}

fn rig_with(settings: Settings, profiles: Vec<Profile>, anticheat: AntiCheatSet) -> Rig {
    let persist = MemPersist::default();
    let snap = Snapshot {
        settings,
        profiles,
        macros: vec![],
    };
    Rig {
        engine: Engine::new(snap, Box::new(persist.clone()), anticheat),
        persist,
    }
}

fn rig() -> Rig {
    let mut s = Settings::default();
    s.active_profile = Some("work".into());
    s.fallback_profile = Some("work".into());
    rig_with(
        s,
        vec![
            profile("work", &[400, 800, 1600], 2, 40),
            profile("game", &[3200], 0, 0),
        ],
        AntiCheatSet::default(),
    )
}

fn plug(r: &mut Rig) -> MockMouse {
    let mouse = MockMouse::new(&def());
    r.engine
        .handle(Input::DeviceConnected {
            def: Box::new(def()),
            transport: Box::new(mouse.clone()),
        })
        .unwrap();
    mouse
}

#[test]
fn connecting_the_mouse_applies_the_active_profile() {
    let mut r = rig();
    let mouse = plug(&mut r);
    let s = mouse.state();
    assert_eq!(s.dpi, (1600, 1600));
    assert_eq!(s.poll_code, 0x01, "1000 Hz");
    assert_eq!(s.brightness(0x04), 102, "40% of 255");
    assert_eq!(s.effect(0x04), Some(0x01), "static");
    assert!(r.engine.drain_events().contains(&Event::DeviceConnected {
        name: "DeathAdder Essential (2021)".into()
    }));
}

#[test]
fn replugging_reapplies_everything() {
    let mut r = rig();
    let mouse = plug(&mut r);
    mouse.unplug();
    r.engine.handle(Input::DeviceDisconnected).unwrap();
    mouse.replug(); // memory-less: back to 800 DPI etc.
    r.engine
        .handle(Input::DeviceConnected {
            def: Box::new(def()),
            transport: Box::new(mouse.clone()),
        })
        .unwrap();
    assert_eq!(mouse.state().dpi, (1600, 1600));
    assert_eq!(mouse.state().brightness(0x04), 102);
}

#[test]
fn resume_from_sleep_reapplies_even_if_nothing_changed() {
    let mut r = rig();
    let mouse = plug(&mut r);
    mouse.replug(); // the mouse lost power during sleep but stayed enumerated
    r.engine.handle(Input::Resumed).unwrap();
    assert_eq!(mouse.state().dpi, (1600, 1600));
}

#[test]
fn unchanged_state_sends_nothing() {
    let mut r = rig();
    let mouse = plug(&mut r);
    mouse.clear_log();
    r.engine
        .handle(Input::ActivateProfile { id: "work".into() })
        .unwrap();
    assert_eq!(mouse.sent_count(), 0);
}

#[test]
fn stage_changes_apply_and_are_remembered() {
    let mut r = rig();
    let mouse = plug(&mut r);
    r.engine
        .handle(Input::Sensitivity(SensitivityOp::StageDown))
        .unwrap();
    assert_eq!(mouse.state().dpi, (800, 800));
    assert_eq!(
        r.persist.profile("work").unwrap().performance.active_stage,
        1
    );
    assert!(r.engine.drain_events().contains(&Event::StageChanged {
        profile: "work".into(),
        index: 1,
        dpi: (800, 800)
    }));
}

#[test]
fn clutch_is_temporary() {
    let mut r = rig();
    let mouse = plug(&mut r);
    r.engine.handle(Input::ClutchDown { dpi: 400 }).unwrap();
    assert_eq!(mouse.state().dpi, (400, 400));
    r.engine.handle(Input::ClutchUp).unwrap();
    assert_eq!(mouse.state().dpi, (1600, 1600));
    assert_eq!(r.persist.saves(), 0, "nothing persisted");
}

#[test]
fn transient_dpi_is_not_saved_and_profile_switch_clears_it() {
    let mut r = rig();
    let mouse = plug(&mut r);
    r.engine
        .handle(Input::SetDpi {
            x: 1234,
            y: 1234,
            persist: false,
        })
        .unwrap();
    assert_eq!(mouse.state().dpi, (1234, 1234));
    assert_eq!(r.persist.saves(), 0);
    r.engine
        .handle(Input::ActivateProfile { id: "game".into() })
        .unwrap();
    assert_eq!(mouse.state().dpi, (3200, 3200));
    r.engine
        .handle(Input::ActivateProfile { id: "work".into() })
        .unwrap();
    assert_eq!(mouse.state().dpi, (1600, 1600), "override was cleared");
}

#[test]
fn persisted_dpi_updates_the_active_stage() {
    let mut r = rig();
    plug(&mut r);
    r.engine
        .handle(Input::SetDpi {
            x: 1500,
            y: 1500,
            persist: true,
        })
        .unwrap();
    let saved = r.persist.profile("work").unwrap();
    assert_eq!(saved.performance.stages[2].dpi(), (1500, 1500));
}

#[test]
fn invalid_requests_are_rejected_without_touching_the_mouse() {
    let mut r = rig();
    let mouse = plug(&mut r);
    mouse.clear_log();
    assert!(r
        .engine
        .handle(Input::SetDpi {
            x: 9000,
            y: 9000,
            persist: false
        })
        .is_err());
    assert!(r
        .engine
        .handle(Input::ActivateProfile { id: "nope".into() })
        .is_err());
    assert!(r
        .engine
        .handle(Input::SetPolling {
            hz: 250,
            persist: false
        })
        .is_err());
    assert_eq!(mouse.sent_count(), 0);
}

#[test]
fn activating_a_profile_is_remembered() {
    let mut r = rig();
    plug(&mut r);
    r.engine
        .handle(Input::ActivateProfile { id: "game".into() })
        .unwrap();
    assert_eq!(
        r.persist.settings().unwrap().active_profile.as_deref(),
        Some("game")
    );
}

#[test]
fn lighting_turns_off_with_the_display_and_comes_back() {
    let mut s = Settings::default();
    s.active_profile = Some("work".into());
    let mut p = profile("work", &[800], 0, 40);
    p.lighting.off_when_display_off = true;
    let mut r = rig_with(s, vec![p], AntiCheatSet::default());
    let mouse = plug(&mut r);
    r.engine.handle(Input::DisplayPower { on: false }).unwrap();
    assert_eq!(mouse.state().effect(0x04), Some(0x00), "off");
    r.engine.handle(Input::DisplayPower { on: true }).unwrap();
    assert_eq!(mouse.state().effect(0x04), Some(0x01), "static again");
    assert_eq!(mouse.state().brightness(0x04), 102);
}

#[test]
fn display_off_is_ignored_when_the_profile_does_not_ask_for_it() {
    let mut r = rig();
    let mouse = plug(&mut r);
    r.engine.handle(Input::DisplayPower { on: false }).unwrap();
    assert_eq!(mouse.state().effect(0x04), Some(0x01));
}

#[test]
fn lighting_turns_off_after_the_idle_timeout() {
    let mut s = Settings::default();
    s.active_profile = Some("work".into());
    let mut p = profile("work", &[800], 0, 40);
    p.lighting.off_when_idle_minutes = Some(5);
    let mut r = rig_with(s, vec![p], AntiCheatSet::default());
    let mouse = plug(&mut r);
    r.engine.handle(Input::IdleSeconds(299)).unwrap();
    assert_eq!(mouse.state().effect(0x04), Some(0x01));
    r.engine.handle(Input::IdleSeconds(300)).unwrap();
    assert_eq!(mouse.state().effect(0x04), Some(0x00));
    r.engine.handle(Input::IdleSeconds(1)).unwrap();
    assert_eq!(mouse.state().effect(0x04), Some(0x01));
}

#[test]
fn transient_lighting_change_and_persisted_change() {
    let mut r = rig();
    let mouse = plug(&mut r);
    r.engine
        .handle(Input::SetZone {
            zone: "logo".into(),
            effect: Some(Effect::Breathing),
            brightness: Some(100),
            persist: false,
        })
        .unwrap();
    assert_eq!(
        (mouse.state().effect(0x04), mouse.state().brightness(0x04)),
        (Some(0x02), 255)
    );
    assert_eq!(r.persist.saves(), 0);
    r.engine
        .handle(Input::SetZone {
            zone: "logo".into(),
            effect: None,
            brightness: Some(10),
            persist: true,
        })
        .unwrap();
    let z = r.persist.profile("work").unwrap().lighting.zone("logo");
    assert_eq!(
        (z.effect, z.brightness),
        (Effect::Breathing, 10),
        "persisting saves the live state"
    );
}

#[test]
fn foreground_app_switches_profile_and_falls_back() {
    let mut s = Settings::default();
    s.active_profile = Some("work".into());
    s.app_links = vec![AppLink {
        exe: "game.exe".into(),
        profile: "game".into(),
        disable_remap: false,
    }];
    let mut r = rig_with(
        s,
        vec![
            profile("work", &[1600], 0, 40),
            profile("game", &[3200], 0, 0),
        ],
        AntiCheatSet::default(),
    );
    let mouse = plug(&mut r);
    r.engine
        .handle(Input::Foreground {
            exe: "Game.exe".into(),
        })
        .unwrap();
    assert_eq!(mouse.state().dpi, (3200, 3200));
    assert_eq!(r.engine.status().active_profile, "game");
    r.engine
        .handle(Input::Foreground {
            exe: "notepad.exe".into(),
        })
        .unwrap();
    assert_eq!(
        mouse.state().dpi,
        (1600, 1600),
        "back to the manually chosen profile"
    );
    assert_eq!(
        r.persist.settings().map(|s| s.active_profile),
        None,
        "automatic switches are not saved"
    );
}

#[test]
fn anticheat_games_engage_the_input_guard() {
    let list = radem_core::anticheat::AntiCheatList::from_json(
        r#"{"version":1,"entries":[{"exe":"cs2.exe","name":"CS2","system":"VAC"}]}"#,
    )
    .unwrap()
    .effective(&Default::default());
    let mut s = Settings::default();
    s.active_profile = Some("work".into());
    let mut r = rig_with(s, vec![profile("work", &[1600], 0, 40)], list);
    plug(&mut r);
    r.engine
        .handle(Input::Foreground {
            exe: "CS2.exe".into(),
        })
        .unwrap();
    assert!(r.engine.status().input_guard);
    assert!(r.engine.drain_events().contains(&Event::InputGuard {
        engaged: true,
        exe: Some("CS2.exe".into())
    }));
    r.engine
        .handle(Input::Foreground {
            exe: "explorer.exe".into(),
        })
        .unwrap();
    assert!(!r.engine.status().input_guard);
}

#[test]
fn app_link_can_disable_remapping() {
    let mut s = Settings::default();
    s.active_profile = Some("work".into());
    s.app_links = vec![AppLink {
        exe: "tool.exe".into(),
        profile: "work".into(),
        disable_remap: true,
    }];
    let mut r = rig_with(
        s,
        vec![profile("work", &[1600], 0, 40)],
        AntiCheatSet::default(),
    );
    r.engine
        .handle(Input::Foreground {
            exe: "tool.exe".into(),
        })
        .unwrap();
    assert!(r.engine.status().input_guard);
}

#[test]
fn unplugging_mid_command_is_handled() {
    let mut r = rig();
    let mouse = plug(&mut r);
    mouse.unplug();
    r.engine
        .handle(Input::Sensitivity(SensitivityOp::StageDown))
        .unwrap();
    assert!(!r.engine.status().connected);
    assert!(r.engine.drain_events().contains(&Event::DeviceDisconnected));
    assert_eq!(
        r.persist.profile("work").unwrap().performance.active_stage,
        1,
        "state still updated"
    );
}

#[test]
fn starts_with_a_default_profile_when_none_exist() {
    let mut r = rig_with(Settings::default(), vec![], AntiCheatSet::default());
    let mouse = plug(&mut r);
    assert_eq!(r.engine.status().active_profile, "default");
    assert_eq!(mouse.state().dpi, (800, 800), "default profile stage 2");
    assert!(
        r.persist.profile("default").is_some(),
        "default profile is written to disk"
    );
}
