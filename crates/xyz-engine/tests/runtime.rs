//! Seam S4: the engine thread and its handle.
use std::sync::{Arc, Mutex};
use xyz_core::anticheat::AntiCheatSet;
use xyz_engine::runtime::spawn;
use xyz_engine::{Engine, Event, Input, MemPersist, Snapshot};
use xyz_proto::device_def::builtin_devices;
use xyz_proto::mock::MockMouse;

#[test]
fn handle_runs_inputs_and_broadcasts_events() {
    let engine = Engine::new(
        Snapshot::default(),
        Box::new(MemPersist::default()),
        AntiCheatSet::default(),
    );
    let (h, join) = spawn(engine);
    let seen = Arc::new(Mutex::new(Vec::new()));
    let s2 = seen.clone();
    h.subscribe(move |e| s2.lock().unwrap().push(e.clone()));

    let def = builtin_devices()
        .into_iter()
        .find(|d| d.pid == 0x0098)
        .unwrap();
    let mouse = MockMouse::new(&def);
    h.input(Input::DeviceConnected {
        def: Box::new(def),
        transport: Box::new(mouse.clone()),
    })
    .unwrap()
    .unwrap();
    assert!(h.call(|e| e.status().connected).unwrap());
    assert!(h
        .input(Input::ActivateProfile { id: "nope".into() })
        .unwrap()
        .is_err());

    h.stop();
    join.join().unwrap();
    assert!(seen
        .lock()
        .unwrap()
        .iter()
        .any(|e| matches!(e, Event::DeviceConnected { .. })));
    assert!(h.call(|_| ()).is_err(), "handle reports a stopped engine");
}

#[test]
fn remap_view_is_published_on_change() {
    use xyz_core::action::Action;
    use xyz_core::profile::{Button, Layer, Profile};
    let mut p = Profile::new("a", "A");
    p.bindings
        .set(Layer::Standard, Button::Back, Action::Disable);
    let snap = xyz_engine::Snapshot {
        profiles: vec![p, Profile::new("b", "B")],
        ..Default::default()
    };
    let e = xyz_engine::Engine::new(
        snap,
        Box::new(xyz_engine::MemPersist::default()),
        Default::default(),
    );
    let (h, _j) = xyz_engine::runtime::spawn(e);
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let s2 = seen.clone();
    h.set_remap_sink(move |v| s2.lock().unwrap().push(v.bindings.is_empty()));
    h.call(|_| ()).unwrap();
    h.input(xyz_engine::Input::ActivateProfile { id: "b".into() })
        .unwrap()
        .unwrap();
    h.input(xyz_engine::Input::Reapply).unwrap().unwrap(); // no change: not published again
    assert_eq!(*seen.lock().unwrap(), vec![false, true]);
}
