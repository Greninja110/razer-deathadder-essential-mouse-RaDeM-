//! Seam S4 (input): router, executor, macro runner and recorder over a fake injector.
use radem_core::action::{Action, KeyMode, MouseAction, SensitivityOp, ShortcutId};
use radem_core::macros::{Macro, MacroMouseButton, Playback, Step};
use radem_core::profile::{Bindings, Button, Layer};
use radem_engine::input::{FakeInjector, InputSystem, Out, RemapView};
use radem_engine::Input;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

fn k(name: &str, down: bool) -> Out {
    Out::Key {
        key: name.into(),
        down,
    }
}

struct Rig {
    sys: Arc<InputSystem>,
    out: FakeInjector,
    engine_inputs: Arc<std::sync::Mutex<Vec<Input>>>,
}

fn rig(bindings: Bindings, macros: Vec<Macro>) -> Rig {
    let out = FakeInjector::default();
    let engine_inputs = Arc::new(std::sync::Mutex::new(Vec::new()));
    let ei = engine_inputs.clone();
    let sys = InputSystem::new(Box::new(out.clone()), move |i| ei.lock().unwrap().push(i));
    let macros: BTreeMap<String, Macro> = macros.into_iter().map(|m| (m.id.clone(), m)).collect();
    sys.set_view(RemapView {
        bindings,
        guard: false,
        macros: Arc::new(macros),
    });
    Rig {
        sys,
        out,
        engine_inputs,
    }
}

fn bind(pairs: &[(Layer, Button, Action)]) -> Bindings {
    let mut b = Bindings::default();
    for (l, btn, a) in pairs {
        b.set(*l, *btn, a.clone());
    }
    b
}

fn wait_for(f: impl Fn() -> bool) -> bool {
    for _ in 0..200 {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

#[test]
fn unbound_buttons_pass_through() {
    let r = rig(Bindings::default(), vec![]);
    assert!(!r.sys.on_button(Button::Back, true), "not swallowed");
    assert!(!r.sys.on_button(Button::Back, false));
    r.sys.flush();
    assert!(r.out.take().is_empty());
}

#[test]
fn key_combo_tap_presses_and_releases_in_order() {
    let r = rig(
        bind(&[(
            Layer::Standard,
            Button::Back,
            Action::Keys {
                keys: vec!["Ctrl".into(), "C".into()],
                mode: KeyMode::Tap,
            },
        )]),
        vec![],
    );
    assert!(r.sys.on_button(Button::Back, true));
    assert!(r.sys.on_button(Button::Back, false));
    r.sys.flush();
    assert_eq!(
        r.out.take(),
        vec![
            k("Ctrl", true),
            k("C", true),
            k("C", false),
            k("Ctrl", false)
        ]
    );
}

#[test]
fn hold_mode_keeps_keys_down_until_release() {
    let r = rig(
        bind(&[(
            Layer::Standard,
            Button::Forward,
            Action::Keys {
                keys: vec!["Shift".into()],
                mode: KeyMode::Hold,
            },
        )]),
        vec![],
    );
    r.sys.on_button(Button::Forward, true);
    r.sys.flush();
    assert_eq!(r.out.take(), vec![k("Shift", true)]);
    r.sys.on_button(Button::Forward, false);
    r.sys.flush();
    assert_eq!(r.out.take(), vec![k("Shift", false)]);
}

#[test]
fn mouse_remap_follows_the_physical_button() {
    let r = rig(
        bind(&[(
            Layer::Standard,
            Button::Back,
            Action::Mouse {
                button: MouseAction::Middle,
            },
        )]),
        vec![],
    );
    r.sys.on_button(Button::Back, true);
    r.sys.on_button(Button::Back, false);
    r.sys.flush();
    assert_eq!(
        r.out.take(),
        vec![
            Out::Button {
                button: MacroMouseButton::Middle,
                down: true
            },
            Out::Button {
                button: MacroMouseButton::Middle,
                down: false
            }
        ]
    );
}

#[test]
fn hypershift_layer_with_fallback_and_release_pairing() {
    let r = rig(
        bind(&[
            (Layer::Standard, Button::Back, Action::Hypershift),
            (
                Layer::Standard,
                Button::Forward,
                Action::Keys {
                    keys: vec!["A".into()],
                    mode: KeyMode::Hold,
                },
            ),
            (
                Layer::Hypershift,
                Button::Forward,
                Action::Keys {
                    keys: vec!["B".into()],
                    mode: KeyMode::Hold,
                },
            ),
            (Layer::Hypershift, Button::Middle, Action::Disable),
        ]),
        vec![],
    );
    // Hold hypershift, press forward -> B
    assert!(r.sys.on_button(Button::Back, true));
    r.sys.on_button(Button::Forward, true);
    // Release hypershift while forward is still held: forward's release must still release B.
    r.sys.on_button(Button::Back, false);
    r.sys.on_button(Button::Forward, false);
    // Middle has no standard binding: passes through outside hypershift, disabled inside.
    assert!(!r.sys.on_button(Button::Middle, true));
    assert!(!r.sys.on_button(Button::Middle, false));
    r.sys.on_button(Button::Back, true);
    assert!(r.sys.on_button(Button::Middle, true));
    assert!(r.sys.on_button(Button::Middle, false));
    // Right has no binding in either layer: normal click even under hypershift.
    assert!(!r.sys.on_button(Button::Right, true));
    r.sys.on_button(Button::Back, false);
    r.sys.flush();
    assert_eq!(r.out.take(), vec![k("B", true), k("B", false)]);
}

#[test]
fn left_click_in_hypershift_falls_back_to_a_normal_click() {
    let r = rig(
        bind(&[(Layer::Standard, Button::Back, Action::Hypershift)]),
        vec![],
    );
    r.sys.on_button(Button::Back, true);
    assert!(!r.sys.on_button(Button::Left, true));
    assert!(!r.sys.on_button(Button::Left, false));
}

#[test]
fn sensitivity_and_profile_actions_go_to_the_engine() {
    let r = rig(
        bind(&[
            (
                Layer::Standard,
                Button::Forward,
                Action::Sensitivity(SensitivityOp::StageUp),
            ),
            (
                Layer::Standard,
                Button::Back,
                Action::Sensitivity(SensitivityOp::Clutch { dpi: 400 }),
            ),
        ]),
        vec![],
    );
    r.sys.on_button(Button::Forward, true);
    r.sys.on_button(Button::Forward, false);
    r.sys.on_button(Button::Back, true);
    r.sys.on_button(Button::Back, false);
    r.sys.flush();
    let got = r.engine_inputs.lock().unwrap();
    assert_eq!(got.len(), 3);
    assert!(matches!(got[0], Input::Sensitivity(SensitivityOp::StageUp)));
    assert!(matches!(got[1], Input::ClutchDown { dpi: 400 }));
    assert!(matches!(got[2], Input::ClutchUp));
}

#[test]
fn wheel_bindings_fire_per_notch() {
    let r = rig(
        bind(&[(
            Layer::Standard,
            Button::WheelUp,
            Action::Keys {
                keys: vec!["Up".into()],
                mode: KeyMode::Tap,
            },
        )]),
        vec![],
    );
    assert!(r.sys.on_wheel(Button::WheelUp));
    assert!(r.sys.on_wheel(Button::WheelUp));
    assert!(!r.sys.on_wheel(Button::WheelDown));
    r.sys.flush();
    assert_eq!(r.out.take().len(), 4);
}

#[test]
fn anti_cheat_guard_passes_injecting_actions_through() {
    let r = rig(
        bind(&[
            (
                Layer::Standard,
                Button::Back,
                Action::Keys {
                    keys: vec!["A".into()],
                    mode: KeyMode::Tap,
                },
            ),
            (
                Layer::Standard,
                Button::Forward,
                Action::Sensitivity(SensitivityOp::StageUp),
            ),
        ]),
        vec![],
    );
    r.sys.set_guard(true);
    assert!(
        !r.sys.on_button(Button::Back, true),
        "injecting remap paused"
    );
    assert!(!r.sys.on_button(Button::Back, false));
    assert!(
        r.sys.on_button(Button::Forward, true),
        "DPI change still works"
    );
    r.sys.on_button(Button::Forward, false);
    r.sys.flush();
    assert!(r.out.take().is_empty());
    assert_eq!(r.engine_inputs.lock().unwrap().len(), 1);
    assert!(
        r.sys
            .execute(Action::Keys {
                keys: vec!["A".into()],
                mode: KeyMode::Tap
            })
            .is_err(),
        "API injection refused"
    );
}

#[test]
fn panic_releases_everything_and_pauses() {
    let r = rig(
        bind(&[(
            Layer::Standard,
            Button::Back,
            Action::Keys {
                keys: vec!["Shift".into(), "Ctrl".into()],
                mode: KeyMode::Hold,
            },
        )]),
        vec![],
    );
    r.sys.on_button(Button::Back, true);
    r.sys.flush();
    r.out.take();
    r.sys.panic();
    assert!(r.sys.is_paused());
    let released = r.out.take();
    assert!(
        released.contains(&k("Shift", false)) && released.contains(&k("Ctrl", false)),
        "{released:?}"
    );
    // Physical release after panic must not double-release; button now passes through.
    r.sys.on_button(Button::Back, false);
    assert!(!r.sys.on_button(Button::Back, true));
    r.sys.flush();
    assert!(r.out.take().is_empty());
    r.sys.resume();
    assert!(r.sys.on_button(Button::Back, true));
}

#[test]
fn stress_ten_thousand_clicks_leave_nothing_stuck() {
    let r = rig(
        bind(&[
            (
                Layer::Standard,
                Button::Back,
                Action::Keys {
                    keys: vec!["Ctrl".into(), "Shift".into(), "X".into()],
                    mode: KeyMode::Hold,
                },
            ),
            (Layer::Standard, Button::Forward, Action::Hypershift),
            (
                Layer::Hypershift,
                Button::Back,
                Action::Mouse {
                    button: MouseAction::Right,
                },
            ),
        ]),
        vec![],
    );
    for i in 0..10_000u32 {
        // Interleave hypershift presses so layers change while buttons are held.
        if i % 3 == 0 {
            r.sys.on_button(Button::Forward, true);
        }
        r.sys.on_button(Button::Back, true);
        if i % 3 == 1 {
            r.sys.on_button(Button::Forward, false);
        }
        r.sys.on_button(Button::Back, false);
        if i % 3 == 2 {
            r.sys.on_button(Button::Forward, false);
        }
    }
    r.sys.flush();
    assert!(
        r.sys.held_outputs().is_empty(),
        "stuck: {:?}",
        r.sys.held_outputs()
    );
    let events = r.out.take();
    let downs = events
        .iter()
        .filter(|e| {
            matches!(
                e,
                Out::Key { down: true, .. } | Out::Button { down: true, .. }
            )
        })
        .count();
    let ups = events
        .iter()
        .filter(|e| {
            matches!(
                e,
                Out::Key { down: false, .. } | Out::Button { down: false, .. }
            )
        })
        .count();
    assert_eq!(downs, ups);
}

#[test]
fn shortcuts_and_media() {
    let r = rig(Bindings::default(), vec![]);
    r.sys
        .execute(Action::Shortcut {
            id: ShortcutId::Copy,
        })
        .unwrap();
    r.sys
        .execute(Action::Media {
            key: radem_core::action::MediaKey::VolumeUp,
        })
        .unwrap();
    r.sys
        .execute(Action::Shortcut {
            id: ShortcutId::Lock,
        })
        .unwrap();
    r.sys
        .execute(Action::Text {
            text: "héllo".into(),
        })
        .unwrap();
    r.sys
        .execute(Action::Launch {
            target: "notepad.exe".into(),
            args: vec![],
        })
        .unwrap();
    r.sys.flush();
    assert_eq!(
        r.out.take(),
        vec![
            k("Ctrl", true),
            k("C", true),
            k("C", false),
            k("Ctrl", false),
            k("VolumeUp", true),
            k("VolumeUp", false),
            Out::Lock,
            Out::Text("héllo".into()),
            Out::Launch {
                target: "notepad.exe".into(),
                args: vec![]
            },
        ]
    );
}

fn mac(id: &str, playback: Playback, steps: Vec<Step>) -> Macro {
    let mut m = Macro::new(id, id);
    m.playback = playback;
    m.steps = steps;
    m
}

#[test]
fn macro_once_runs_steps_with_delays() {
    let m = mac(
        "m",
        Playback::Once,
        vec![
            Step::KeyDown("A".into()),
            Step::Delay(30),
            Step::KeyUp("A".into()),
            Step::Click(MacroMouseButton::Left),
        ],
    );
    let r = rig(
        bind(&[(
            Layer::Standard,
            Button::Back,
            Action::Macro { id: "m".into() },
        )]),
        vec![m],
    );
    let t0 = std::time::Instant::now();
    r.sys.on_button(Button::Back, true);
    r.sys.on_button(Button::Back, false);
    assert!(wait_for(|| r.out.len() == 4));
    assert!(t0.elapsed() >= Duration::from_millis(30));
    assert!(wait_for(|| r.sys.running_macros().is_empty()));
    assert_eq!(
        r.out.take()[3],
        Out::Button {
            button: MacroMouseButton::Left,
            down: false
        }
    );
}

#[test]
fn macro_repeat_count() {
    let m = mac(
        "r",
        Playback::Repeat { count: 3 },
        vec![Step::KeyTap("X".into())],
    );
    let r = rig(Bindings::default(), vec![m]);
    r.sys.run_macro("r").unwrap();
    assert!(wait_for(|| r.sys.running_macros().is_empty()));
    assert_eq!(r.out.take().len(), 6);
}

#[test]
fn while_held_stops_on_release_and_releases_held_keys() {
    let m = mac(
        "w",
        Playback::WhileHeld,
        vec![
            Step::KeyDown("Shift".into()),
            Step::Delay(10),
            Step::KeyUp("Shift".into()),
        ],
    );
    let r = rig(
        bind(&[(
            Layer::Standard,
            Button::Back,
            Action::Macro { id: "w".into() },
        )]),
        vec![m],
    );
    r.sys.on_button(Button::Back, true);
    std::thread::sleep(Duration::from_millis(60));
    r.sys.on_button(Button::Back, false);
    assert!(wait_for(|| r.sys.running_macros().is_empty()));
    let ev = r.out.take();
    assert!(ev.len() >= 4, "looped: {ev:?}");
    let downs = ev.iter().filter(|e| **e == k("Shift", true)).count();
    let ups = ev.iter().filter(|e| **e == k("Shift", false)).count();
    assert_eq!(downs, ups, "nothing left held");
}

#[test]
fn toggle_starts_and_stops() {
    let m = mac(
        "t",
        Playback::Toggle,
        vec![Step::KeyTap("Z".into()), Step::Delay(5)],
    );
    let r = rig(
        bind(&[(
            Layer::Standard,
            Button::Back,
            Action::Macro { id: "t".into() },
        )]),
        vec![m],
    );
    r.sys.on_button(Button::Back, true);
    r.sys.on_button(Button::Back, false);
    assert!(wait_for(|| r.out.len() >= 6));
    assert_eq!(r.sys.running_macros(), vec!["t".to_string()]);
    r.sys.on_button(Button::Back, true);
    r.sys.on_button(Button::Back, false);
    assert!(wait_for(|| r.sys.running_macros().is_empty()));
}

#[test]
fn stopping_a_macro_releases_its_keys() {
    let m = mac(
        "s",
        Playback::Once,
        vec![
            Step::KeyDown("Ctrl".into()),
            Step::Delay(5_000),
            Step::KeyUp("Ctrl".into()),
        ],
    );
    let r = rig(Bindings::default(), vec![m]);
    r.sys.run_macro("s").unwrap();
    assert!(wait_for(|| r.out.len() == 1));
    r.sys.stop_macro("s");
    assert!(wait_for(|| r.sys.running_macros().is_empty()));
    assert_eq!(r.out.take(), vec![k("Ctrl", true), k("Ctrl", false)]);
    assert!(r.sys.run_macro("nope").is_err());
}

#[test]
fn recorder_builds_steps_with_delays() {
    let r = rig(Bindings::default(), vec![]);
    r.sys.record_start();
    r.sys.record_key("A", true, 1000);
    r.sys.record_key("A", false, 1080);
    r.sys.record_button(MacroMouseButton::Left, true, 1500);
    r.sys.record_button(MacroMouseButton::Left, false, 1500);
    let steps = r.sys.record_stop();
    assert_eq!(
        steps,
        vec![
            Step::KeyDown("A".into()),
            Step::Delay(80),
            Step::KeyUp("A".into()),
            Step::Delay(420),
            Step::MouseDown(MacroMouseButton::Left),
            Step::MouseUp(MacroMouseButton::Left),
        ]
    );
    assert!(!r.sys.is_recording());
}

#[test]
fn engine_publishes_the_remap_view() {
    use radem_core::profile::Profile;
    let mut p = Profile::new("a", "A");
    p.bindings
        .set(Layer::Standard, Button::Back, Action::Disable);
    let snap = radem_engine::Snapshot {
        profiles: vec![p, Profile::new("b", "B")],
        ..Default::default()
    };
    let mut e = radem_engine::Engine::new(
        snap,
        Box::new(radem_engine::MemPersist::default()),
        Default::default(),
    );
    let v = e.remap_view();
    assert_eq!(
        v.bindings.get(Layer::Standard, Button::Back),
        Some(&Action::Disable)
    );
    e.handle(Input::ActivateProfile { id: "b".into() }).unwrap();
    assert!(e.remap_view().bindings.is_empty());
}

#[test]
fn button_presses_are_reported_only_while_someone_listens() {
    let r = rig(Bindings::default(), vec![]);
    let seen = Arc::new(std::sync::Mutex::new(Vec::<serde_json::Value>::new()));
    let s2 = seen.clone();
    r.sys.set_event_sink(move |v| s2.lock().unwrap().push(v));
    let presses = |seen: &std::sync::Mutex<Vec<serde_json::Value>>| {
        seen.lock()
            .unwrap()
            .iter()
            .filter(|v| v["type"] == "button.pressed")
            .cloned()
            .collect::<Vec<_>>()
    };

    r.sys.on_button(Button::Back, true);
    r.sys.on_button(Button::Back, false);
    assert!(presses(&seen).is_empty(), "nobody listening: nothing sent");

    r.sys.add_press_listener();
    r.sys.on_button(Button::Back, true);
    r.sys.on_button(Button::Back, false);
    r.sys.on_wheel(Button::WheelUp);
    r.sys.pause(); // still reported while remapping is paused
    r.sys.on_button(Button::Middle, true);
    let p = presses(&seen);
    assert_eq!(p.len(), 5);
    assert_eq!(p[0]["button"], "back");
    assert_eq!(p[0]["down"], true);
    assert_eq!(p[1]["down"], false);
    assert_eq!(p[2]["button"], "wheelUp");
    assert_eq!(p[4]["button"], "middle");

    r.sys.remove_press_listener();
    r.sys.on_button(Button::Middle, false);
    assert_eq!(presses(&seen).len(), 5, "listener gone: nothing more sent");
}
